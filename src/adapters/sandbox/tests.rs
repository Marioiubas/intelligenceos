use super::*;

fn exec_session(state: Option<&str>) -> Value {
    let mut execution = json!({
        "workspace_id": "ws", "workload_id": "job-1", "attempt_id": "a1",
        "policy_digest": "sha256:00", "isolation": "broker", "network": [],
        "credentials": ["api-key"],
    });
    if let Some(st) = state {
        execution["state"] = json!(st);
    }
    json!({
        "session_id": "s-1", "kind": "exec", "task": "t", "profile": "",
        "execution": execution,
        "credentials": ["api-key"],
        "decisions": {"allowed": 3, "denied": 1, "denied_by_reason": {"host_not_allowed": 1}},
        "hosts": {"api.example.com": {"allowed": 3, "denied": 0}},
        "approvals": {"requested": 0, "granted": 0},
        // Fields the broker might add later are not imported.
        "future_field": "Bearer SECRET-VALUE",
    })
}

fn export(sessions: Vec<Value>, verified: bool) -> Value {
    json!({"version": EVIDENCE_VERSION, "audit": {"verified": verified}, "sessions": sessions})
}

#[test]
fn exec_states_map_to_verdicts() {
    let cases = [
        (Some("succeeded"), Status::Pass),
        (Some("failed"), Status::Fail),
        (Some("timed_out"), Status::Fail),
        (Some("cancelled"), Status::Fail),
        (Some("refused"), Status::Inconclusive),
        (Some("error"), Status::Inconclusive),
        (None, Status::Info),
    ];
    for (state, want) in cases {
        let r = session_records(&export(vec![exec_session(state)], true)).unwrap();
        assert_eq!(r[0].status, want, "{state:?}");
        assert_eq!(r[0].subject, "exec:ws/job-1/a1");
        assert_eq!(r[0].source, "sandbox");
    }
}

#[test]
fn an_unverified_chain_makes_everything_inconclusive() {
    let r = session_records(&export(vec![exec_session(Some("succeeded"))], false)).unwrap();
    assert_eq!(r[0].status, Status::Inconclusive);
    assert!(r[0].title.contains("NOT verified"));
    assert_eq!(r[0].detail["audit_verified"], false);
}

#[test]
fn only_listed_fields_are_imported() {
    let r = session_records(&export(vec![exec_session(Some("succeeded"))], true)).unwrap();
    let text = serde_json::to_string(&r[0].detail).unwrap();
    assert!(!text.contains("SECRET"), "{text}");
    assert!(r[0].detail.get("future_field").is_none());
    assert_eq!(r[0].detail["credentials"], json!(["api-key"]));
}

#[test]
fn agent_sessions_and_refusals() {
    let agent = json!({"session_id": "s-2", "kind": "agent", "task": "fix-bug",
        "decisions": {"allowed": 0, "denied": 4}});
    let refused = json!({"session_id": "s-3", "kind": "refused",
        "refused": {"reason": "layer_missing"}});
    let r = session_records(&export(vec![agent, refused], true)).unwrap();
    assert_eq!(
        (r[0].status, r[0].subject.as_str()),
        (Status::Info, "fix-bug")
    );
    assert_eq!(r[1].status, Status::Inconclusive);
    assert!(r[1].title.contains("layer_missing"));
}

/// A launch the broker refuses after it logged the start: not running, and
/// never a pass.
#[test]
fn an_exec_refused_at_launch_is_not_running() {
    for (state, want) in [
        (None, Status::Inconclusive),
        (Some("succeeded"), Status::Inconclusive),
        (Some("failed"), Status::Fail),
    ] {
        let mut s = exec_session(state);
        s["refused"] = json!({"ts": "2026-12-25T19:25:07.375Z", "reason": "launch_refused"});
        let r = session_records(&export(vec![s], true)).unwrap();
        assert_eq!(r[0].status, want, "{state:?}");
        assert!(
            r[0].title.contains("launch refused (launch_refused)"),
            "{}",
            r[0].title
        );
    }
}

#[test]
fn the_same_evidence_hashes_the_same() {
    let a = session_records(&export(vec![exec_session(Some("failed"))], true)).unwrap();
    let b = session_records(&export(vec![exec_session(Some("failed"))], true)).unwrap();
    assert_eq!(a[0].payload_sha256, b[0].payload_sha256);
}

#[test]
fn wrong_versions_are_refused() {
    assert!(session_records(&json!({"version": "broker.evidence/v2", "sessions": []})).is_err());
    assert!(host_record(&json!({"version": "broker.exec/v2"})).is_err());
}

#[test]
fn the_host_record_lists_unsupported_limits() {
    let caps = json!({
        "version": EXEC_VERSION, "broker_version": "0.1.0", "backend": "macos-seatbelt",
        "os": "macos", "arch": "aarch64", "isolation": ["broker"],
        "layers": [{"name": "seatbelt", "ok": true, "required": true}],
        "limits": {"wall_secs": "session", "memory_bytes": "unsupported", "gpus": "unsupported"},
        "policy_digest": "sha256:00",
    });
    let r = host_record(&caps).unwrap();
    assert_eq!(r.status, Status::Info);
    assert_eq!(r.subject, "broker:macos-aarch64");
    assert_eq!(r.detail["limits_enforced"], json!(["wall_secs"]));
    assert_eq!(
        r.detail["limits_unsupported"],
        json!(["gpus", "memory_bytes"])
    );
    let mut down = caps.clone();
    down["layers"] = json!([{"name": "seatbelt", "ok": false, "required": true}]);
    assert_eq!(host_record(&down).unwrap().status, Status::Inconclusive);
}
