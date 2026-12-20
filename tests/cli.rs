//! End-to-end tests of the `intelos` binary.
//!
//! Fixtures under tests/fixtures are genuine artifacts:
//! * the CodeProof report was produced by `codeproof verify --sign-key` on
//!   CodeProof's demo-auth fixture (machine paths were rewritten);
//! * the NeuralSurgeon runs by `neuralsurgeon check` on its buggy_train.py
//!   example (run-2, older) and on the same script with the bug fixed (run-10,
//!   newer). Their `created` times were spread out by a few seconds so that
//!   name order and time order disagree on purpose.
//!
//! External tools (`cmesh`, `codeproof check-proof`) are replaced by small
//! scripts so the suite runs anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

struct Ws {
    dir: tempfile::TempDir,
}

impl Ws {
    fn new() -> Self {
        let ws = Ws {
            dir: tempfile::tempdir().unwrap(),
        };
        let out = ws.run(&["init", "."]);
        assert!(out.status.success(), "{}", stderr(&out));
        ws
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_intelos"));
        c.current_dir(self.path())
            .env_remove("INTELOS_WORKSPACE")
            .env_remove("INTELOS_CMESH")
            .env_remove("INTELOS_CODEPROOF");
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", stdout(&out), stderr(&out)))
    }

    /// Write an executable shell script into the workspace.
    #[cfg(unix)]
    fn script(&self, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = self.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn empty_workspace_is_inconclusive_not_pass() {
    let ws = Ws::new();
    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(p["verdict"], "inconclusive");
    assert_eq!(ws.run(&["gate"]).status.code(), Some(3));
}

#[test]
fn commands_outside_a_workspace_explain_how_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_intelos"))
        .current_dir(dir.path())
        .env_remove("INTELOS_WORKSPACE")
        .arg("status")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("intelos init"), "{}", stderr(&out));
}

#[test]
fn real_codeproof_report_fails_the_gate() {
    let ws = Ws::new();
    let report = fixtures().join("codeproof/report-fail.json");
    let out = ws.run(&[
        "ingest",
        "codeproof",
        report.to_str().unwrap(),
        "--no-check-proof",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("CodeProof FAIL · demo-auth"),
        "{}",
        stdout(&out)
    );
    assert!(stdout(&out).contains("integrity not checked"));

    let rec = ws.json(&["show", "1", "--format", "json"]);
    assert_eq!(rec["status"], "fail");
    assert_eq!(rec["detail"]["signed"], true);
    assert_eq!(rec["detail"]["findings_by_rule"]["placeholder_impl"], 1);
    assert_eq!(rec["detail"]["requirements"].as_array().unwrap().len(), 5);

    let gate = ws.run(&["gate", "-r", "codeproof/demo-auth"]);
    assert_eq!(gate.status.code(), Some(1));
    assert!(stdout(&gate).contains("demo-auth is fail"));

    // Same report again: no new record.
    let again = ws.run(&[
        "ingest",
        "codeproof",
        report.to_str().unwrap(),
        "--no-check-proof",
    ]);
    assert!(stdout(&again).contains("already recorded as #1"));
    assert_eq!(
        ws.json(&["log", "--format", "json"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[cfg(unix)]
#[test]
fn failed_check_proof_turns_a_claimed_pass_into_inconclusive() {
    let ws = Ws::new();
    // A report that claims PASS ...
    let mut report: Value = serde_json::from_slice(
        &std::fs::read(fixtures().join("codeproof/report-fail.json")).unwrap(),
    )
    .unwrap();
    report["verdict"] = json!("pass");
    std::fs::create_dir_all(ws.path().join("proj/.codeproof")).unwrap();
    std::fs::write(
        ws.path().join("proj/.codeproof/report.json"),
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
    // ... whose digest no longer matches, as `codeproof check-proof` reports.
    let fake = ws.script(
        "fake-codeproof",
        "echo 'Artifact Digest Valid : NO'; exit 1",
    );

    let out = ws
        .cmd()
        .env("INTELOS_CODEPROOF", &fake)
        .args(["ingest", "codeproof", "proj"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let rec = ws.json(&["show", "1", "--format", "json"]);
    assert_eq!(
        rec["status"], "inconclusive",
        "an edited report must never pass"
    );
    assert_eq!(rec["detail"]["check_proof"]["exit_code"], 1);
    assert!(rec["detail"]["check_proof"]["stdout_tail"]
        .as_str()
        .unwrap()
        .contains("Digest Valid : NO"));
}

/// Write a report that claims PASS into `<ws>/proj/.codeproof/report.json`.
fn claimed_pass_project(ws: &Ws) {
    let mut report: Value = serde_json::from_slice(
        &std::fs::read(fixtures().join("codeproof/report-fail.json")).unwrap(),
    )
    .unwrap();
    report["verdict"] = json!("pass");
    std::fs::create_dir_all(ws.path().join("proj/.codeproof")).unwrap();
    std::fs::write(
        ws.path().join("proj/.codeproof/report.json"),
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
}

#[cfg(unix)]
#[test]
fn approved_config_from_intelos_toml_is_passed_to_check_proof() {
    // The attack this defends against (reproduced against CodeProof 0.8.0): an
    // agent sets the project's test_command to print fake "PASSED" lines, so
    // `codeproof verify` says PASS and `check-proof` alone still exits 0. With
    // --config <approved>, check-proof reports "Config Fresh: NO" and exits 1.
    let ws = Ws::new();
    claimed_pass_project(&ws);
    std::fs::create_dir_all(ws.path().join("policies")).unwrap();
    std::fs::write(ws.path().join("policies/codeproof.toml"), "[project]\n").unwrap();
    std::fs::write(
        ws.path().join("intelos.toml"),
        "[codeproof]\napproved_config = \"policies/codeproof.toml\"\n",
    )
    .unwrap();
    let args_file = ws.path().join("args.txt");
    let fake = ws.script(
        "fake-codeproof",
        &format!(
            "echo \"$@\" > {}; case \"$*\" in *--config*) echo 'Config Fresh : NO'; exit 1;; esac; exit 0",
            args_file.display()
        ),
    );
    let out = ws
        .cmd()
        .env("INTELOS_CODEPROOF", &fake)
        .args(["ingest", "codeproof", "proj"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let args = std::fs::read_to_string(&args_file).unwrap();
    assert!(
        args.contains("--config") && args.contains("policies/codeproof.toml"),
        "{args}"
    );
    let rec = ws.json(&["show", "1", "--format", "json"]);
    assert_eq!(rec["status"], "inconclusive");
    assert!(rec["detail"]["check_proof"]["approved_config_sha256"].is_string());
}

#[cfg(unix)]
#[test]
fn verify_key_also_requires_a_signature() {
    let ws = Ws::new();
    claimed_pass_project(&ws);
    let args_file = ws.path().join("args.txt");
    let fake = ws.script(
        "fake-codeproof",
        &format!("echo \"$@\" > {}; exit 0", args_file.display()),
    );
    let out = ws
        .cmd()
        .env("INTELOS_CODEPROOF", &fake)
        .args(["ingest", "codeproof", "proj", "--verify-key", "k.pem"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let args = std::fs::read_to_string(&args_file).unwrap();
    assert!(
        args.contains("--verify-key k.pem --require-signature"),
        "{args}"
    );
    assert_eq!(
        ws.json(&["show", "1", "--format", "json"])["status"],
        "pass"
    );
}

#[test]
fn skipping_check_proof_cannot_pass() {
    let ws = Ws::new();
    claimed_pass_project(&ws);
    let out = ws.run(&["ingest", "codeproof", "proj", "--no-check-proof"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let rec = ws.json(&["show", "1", "--format", "json"]);
    assert_eq!(rec["status"], "inconclusive");
    assert!(rec["title"]
        .as_str()
        .unwrap()
        .ends_with("integrity not checked"));
}

#[test]
fn check_proof_is_on_by_default_and_needs_codeproof() {
    let ws = Ws::new();
    let report = fixtures().join("codeproof/report-fail.json");
    let out = ws
        .cmd()
        .env("INTELOS_CODEPROOF", "/nonexistent/codeproof")
        .args(["ingest", "codeproof", report.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("is CodeProof installed"),
        "{}",
        stderr(&out)
    );
    assert_eq!(
        ws.json(&["log", "--format", "json"])
            .as_array()
            .unwrap()
            .len(),
        0,
        "nothing recorded on error"
    );
}

#[test]
fn real_neuralsurgeon_runs_newest_wins_by_creation_time() {
    let ws = Ws::new();
    let runs = fixtures().join("neuralsurgeon/runs");
    let out = ws.run(&["ingest", "neuralsurgeon", runs.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    // run-2 (older, buggy) must be appended before run-10 (newer, fixed),
    // although run-10 sorts first by name.
    let buggy = text
        .find("Optimizer steps run while the model is in eval mode")
        .expect(&text);
    let fixed = text.find("NeuralSurgeon PASS").expect(&text);
    assert!(buggy < fixed, "{text}");

    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(p["verdict"], "pass");
    assert_eq!(p["entries"][0]["subject"], "mlp-classifier");
    let history = ws.json(&["log", "--subject", "mlp-classifier", "--format", "json"]);
    assert_eq!(history[0]["status"], "pass");
    assert_eq!(history[1]["status"], "fail");
    assert_eq!(
        history[1]["detail"]["findings"][0]["detector"],
        "eval_mode_during_training"
    );
}

#[cfg(unix)]
#[test]
fn mesh_records_outcomes_and_passes_exit_codes_through() {
    let ws = Ws::new();
    // Stand-in for cmesh: prints what `cmesh submit --wait` prints and exits with $CODE.
    let fake = ws.script(
        "fake-cmesh",
        "[ \"$1\" = submit ] && echo \"submitted job 42 (3 tasks)\"; exit ${CODE:-0}",
    );
    let mesh = |code: &str, args: &[&str]| {
        ws.cmd()
            .env("INTELOS_CMESH", &fake)
            .env("CODE", code)
            .arg("mesh")
            .args(args)
            .output()
            .unwrap()
    };

    let ok = mesh(
        "0",
        &[
            "--subject",
            "render",
            "--",
            "submit",
            "-r",
            "1:3",
            "--wait",
            "--",
            "echo",
            "{i}",
        ],
    );
    assert_eq!(ok.status.code(), Some(0));
    assert!(
        stdout(&ok).contains("submitted job 42"),
        "cmesh output is passed through"
    );
    assert!(
        stderr(&ok).contains("ComputeMesh PASS · render (job 42, 3 tasks)"),
        "{}",
        stderr(&ok)
    );

    let failed = mesh(
        "2",
        &["--subject", "render", "--", "submit", "-w", "--", "false"],
    );
    assert_eq!(failed.status.code(), Some(2), "cmesh's exit code is kept");
    let unreachable = mesh("1", &["--", "wait", "7"]);
    assert_eq!(unreachable.status.code(), Some(1));
    let submitted = mesh("0", &["--", "submit", "--", "true"]);
    assert_eq!(submitted.status.code(), Some(0));
    let passthrough = mesh("0", &["--", "status"]);
    assert_eq!(passthrough.status.code(), Some(0));

    let log = ws.json(&["log", "--source", "computemesh", "--format", "json"]);
    let statuses: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        statuses,
        ["info", "inconclusive", "fail", "pass"],
        "status is not recorded"
    );
    assert_eq!(log[2]["detail"]["job_id"], 42);
    assert_eq!(log[1]["subject"], "job-7");

    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(p["verdict"], "fail");
    assert_eq!(
        ws.run(&["gate", "-r", "computemesh/render"]).status.code(),
        Some(1)
    );
}

/// `intelos mesh` with ComputeMesh 1.3's `--json`: the `computemesh.cli/v1`
/// document decides the job id and, with the exit code, the verdict. A
/// cancelled job (before it ran, or partly) is a failure; an unknown state,
/// an unknown kind or an error document is never a pass. Every record is
/// read back by a new `intelos` process from the workspace ledger.
#[cfg(unix)]
#[test]
fn mesh_json_cancelled_unknown_and_error_documents_never_pass() {
    let ws = Ws::new();
    // Prints $OUT on stdout, noise on stderr, and exits with $CODE.
    let fake = ws.script(
        "fake-cmesh",
        "echo 'warning: upload progress 50%' >&2; printf '%s\\n' \"$OUT\"; exit ${CODE:-0}",
    );
    let mesh = |out: &str, code: &str, args: &[&str]| {
        ws.cmd()
            .env("INTELOS_CMESH", &fake)
            .env("OUT", out)
            .env("CODE", code)
            .args(["mesh", "--"])
            .args(args)
            .output()
            .unwrap()
    };
    let submit_wait: &[&str] = &["submit", "--json", "--wait", "-r", "0:2", "--", "true"];
    let doc = |job: serde_json::Value| {
        serde_json::json!({"schema": "computemesh.cli/v1", "kind": "submitted",
                           "job_id": 9, "tasks": 3, "job": job})
        .to_string()
    };
    let job = |state: &str, succeeded: u64, cancelled: u64, failed: u64| {
        serde_json::json!({"id": 9, "name": "t", "state": state, "finished": true,
            "durable": true, "service": false, "total": 3, "pending": 0, "running": 0,
            "succeeded": succeeded, "failed": failed, "cancelled": cancelled,
            "elapsed_ms": 5, "blocked_reasons": [], "depends_on": [],
            "cancel_reason": null, "endpoints": [], "restarts": 0})
    };
    let last = || {
        // Newest first.
        ws.json(&[
            "log",
            "--source",
            "computemesh",
            "--format",
            "json",
            "-n",
            "1",
        ])[0]
            .clone()
    };

    // Cancelled before any task ran (from submit --wait), and partly cancelled.
    let o = mesh(&doc(job("cancelled", 0, 3, 0)), "2", submit_wait);
    assert_eq!(o.status.code(), Some(2));
    let r = last();
    assert_eq!(r["status"], "fail", "{r}");
    assert_eq!(r["detail"]["job_id"], 9);
    assert_eq!(r["detail"]["job_state"], "cancelled");
    assert_eq!(r["detail"]["job_durable"], true);
    mesh(&doc(job("cancelled", 2, 1, 0)), "2", submit_wait);
    assert_eq!(last()["status"], "fail");
    // `cmesh wait --json` prints a `job` document.
    let wait_doc = serde_json::json!({"schema": "computemesh.cli/v1", "kind": "job",
        "job": job("cancelled", 1, 2, 0), "tasks": [], "tasks_truncated": false})
    .to_string();
    mesh(&wait_doc, "2", &["wait", "--json", "9"]);
    let r = last();
    assert_eq!(
        (r["status"].clone(), r["detail"]["job_id"].clone()),
        ("fail".into(), 9.into()),
        "{r}"
    );
    // A cmesh that exits 0 for a cancelled job (ComputeMesh 1.2.0 did) is
    // still recorded as a failure when its JSON says cancelled.
    mesh(&doc(job("cancelled", 2, 1, 0)), "0", submit_wait);
    assert_eq!(last()["status"], "fail");

    // A state this intelos does not know: never a pass, and it says why.
    let o = mesh(&doc(job("paused", 3, 0, 0)), "0", submit_wait);
    assert_eq!(o.status.code(), Some(0), "cmesh's exit code is kept");
    let r = last();
    assert_eq!(r["status"], "inconclusive", "{r}");
    assert!(r["title"].as_str().unwrap().contains("not known"), "{r}");
    // An unknown kind, another schema and an error document: never a pass.
    let odd = serde_json::json!({"schema": "computemesh.cli/v1", "kind": "progress", "job_id": 9});
    mesh(&odd.to_string(), "0", submit_wait);
    assert_eq!(last()["status"], "inconclusive");
    let v2 = serde_json::json!({"schema": "computemesh.cli/v2", "kind": "submitted",
                                "job_id": 9, "tasks": 3, "job": job("succeeded", 3, 0, 0)});
    let o = mesh(&v2.to_string(), "0", submit_wait);
    assert!(stderr(&o).contains("computemesh.cli/v2"), "{}", stderr(&o));
    let r = last();
    assert_eq!(r["status"], "inconclusive", "{r}");
    assert!(r["detail"]["json_problem"]
        .as_str()
        .unwrap()
        .contains("schema"));
    let err = serde_json::json!({"schema": "computemesh.cli/v1", "kind": "error",
                                 "error": "connecting to 10.0.0.5:7878: refused"});
    let o = mesh(&err.to_string(), "1", submit_wait);
    assert_eq!(o.status.code(), Some(1));
    let r = last();
    assert_eq!(r["status"], "inconclusive");
    assert!(r["title"].as_str().unwrap().contains("refused"), "{r}");
    // Truncated JSON and a non-zero exit with nothing on stdout.
    mesh(
        r#"{"schema":"computemesh.cli/v1","kind":"subm"#,
        "1",
        submit_wait,
    );
    assert_eq!(last()["status"], "inconclusive");
    mesh("", "2", submit_wait);
    assert_eq!(
        last()["status"],
        "fail",
        "exit 2 with no JSON keeps the 1.2 meaning"
    );

    // The success path still passes, with the state recorded.
    mesh(&doc(job("succeeded", 3, 0, 0)), "0", submit_wait);
    let r = last();
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(r["detail"]["job_state"], "succeeded");
    // Durable: a fresh process reads the same records back.
    let all = ws.json(&["log", "--source", "computemesh", "--format", "json"]);
    assert_eq!(all.as_array().unwrap().len(), 11, "{all}");
    assert!(ws.cmd().args(["verify"]).output().unwrap().status.success());
}

#[test]
fn envelope_from_stdin_for_other_tools() {
    let ws = Ws::new();
    let envelope = json!({
        "source": "aegisq", "subject": "api-gateway", "kind": "pq_readiness",
        "status": "pass", "title": "All TLS endpoints offer a hybrid post-quantum key exchange",
        "detail": {"endpoints": 4}
    });
    let mut child = ws
        .cmd()
        .args(["ingest", "envelope", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(envelope.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        ws.run(&["gate", "-r", "aegisq/api-gateway"]).status.code(),
        Some(0)
    );

    let mut child = ws
        .cmd()
        .args(["ingest", "envelope", "-"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"source":"AegisQ!","subject":"x","kind":"k","status":"pass","title":"t"}"#)
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "invalid source names are refused"
    );
}

#[test]
fn gate_reads_requirements_and_max_age_from_config() {
    let ws = Ws::new();
    std::fs::write(
        ws.path().join("intelos.toml"),
        "[posture]\nmax_age = \"1h\"\n[gate]\nrequire = [\"manual/release-notes\"]\n",
    )
    .unwrap();
    assert_eq!(
        ws.run(&["gate"]).status.code(),
        Some(3),
        "required evidence missing"
    );
    let rec = ws.run(&[
        "record",
        "--source",
        "manual",
        "--subject",
        "release-notes",
        "--kind",
        "review",
        "--status",
        "pass",
        "--title",
        "Reviewed",
    ]);
    assert!(rec.status.success(), "{}", stderr(&rec));
    assert_eq!(ws.run(&["gate"]).status.code(), Some(0));
    // The same evidence, judged against a much shorter max age, is stale.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let stale = ws.run(&["gate", "--max-age", "1s"]);
    assert_eq!(stale.status.code(), Some(3), "{}", stdout(&stale));
    assert!(stdout(&stale).contains("stale"));
}

#[test]
fn verify_detects_tampering() {
    let ws = Ws::new();
    for status in ["fail", "fail"] {
        ws.run(&[
            "record",
            "--source",
            "manual",
            "--subject",
            "s",
            "--kind",
            "k",
            "--status",
            status,
            "--title",
            "t",
        ]);
    }
    assert_eq!(ws.run(&["verify"]).status.code(), Some(0));

    // Someone with file access flips the first verdict to pass.
    let db = rusqlite::Connection::open(ws.path().join(".intelos/ledger.db")).unwrap();
    db.execute_batch(
        "DROP TRIGGER records_no_update; UPDATE records SET status = 'pass' WHERE seq = 1;",
    )
    .unwrap();
    drop(db);
    let out = ws.run(&["verify"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("TAMPERED"), "{}", stdout(&out));
}

/// Drive the MCP server over stdio like an agent would.
fn mcp(ws: &Ws, flags: &[&str], requests: &[Value]) -> Vec<Value> {
    let mut child = ws
        .cmd()
        .arg("mcp")
        .args(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for r in requests {
            writeln!(stdin, "{r}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    stdout(&out)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn call(id: i64, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

#[test]
fn mcp_read_only_by_default() {
    let ws = Ws::new();
    let runs = fixtures().join("neuralsurgeon/runs");
    ws.run(&["ingest", "neuralsurgeon", runs.to_str().unwrap()]);
    let resp = mcp(
        &ws,
        &[],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "posture", json!({})),
            call(
                4,
                "record_evidence",
                json!({"source": "x", "subject": "y", "kind": "k", "status": "pass", "title": "t"}),
            ),
            call(5, "get_record", json!({"seq": 1})),
            call(6, "verify_ledger", json!({})),
            json!({"jsonrpc": "2.0", "id": 7, "method": "nope"}),
        ],
    );
    assert_eq!(resp.len(), 7, "the notification gets no response");
    assert_eq!(resp[0]["result"]["protocolVersion"], "2025-03-26");
    let names: Vec<&str> = resp[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"posture") && !names.contains(&"record_evidence"),
        "{names:?}"
    );
    assert_eq!(resp[2]["result"]["structuredContent"]["verdict"], "pass");
    assert_eq!(resp[3]["result"]["isError"], true);
    assert!(resp[3]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("--allow-write"));
    assert_eq!(
        resp[4]["result"]["structuredContent"]["detail"]["findings"][0]["detector"],
        "eval_mode_during_training"
    );
    assert_eq!(resp[5]["result"]["structuredContent"]["ok"], true);
    assert_eq!(resp[6]["error"]["code"], -32601);
}

#[test]
fn mcp_write_tools_are_confined_to_the_workspace() {
    let ws = Ws::new();
    std::fs::copy(
        fixtures().join("codeproof/report-fail.json"),
        ws.path().join("report.json"),
    )
    .unwrap();
    let resp = mcp(
        &ws,
        &["--allow-write"],
        &[
            call(
                1,
                "ingest_codeproof",
                json!({"path": "report.json", "check_proof": false}),
            ),
            call(
                2,
                "ingest_neuralsurgeon",
                json!({"path": fixtures().join("neuralsurgeon/runs").to_str().unwrap()}),
            ),
            call(
                3,
                "record_evidence",
                json!({"source": "aegisq", "subject": "gw", "kind": "scan", "status": "fail", "title": "RSA-2048 only"}),
            ),
            call(
                4,
                "gate",
                json!({"require": ["codeproof/demo-auth", "aegisq"]}),
            ),
        ],
    );
    assert_eq!(resp[0]["result"]["isError"], false, "{}", resp[0]);
    assert_eq!(resp[0]["result"]["structuredContent"]["status"], "fail");
    assert_eq!(resp[1]["result"]["isError"], true);
    assert!(resp[1]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("outside the workspace"));
    assert_eq!(resp[2]["result"]["isError"], false);
    let gate = &resp[3]["result"]["structuredContent"];
    assert_eq!(gate["verdict"], "fail");
    assert_eq!(gate["checks"].as_array().unwrap().len(), 2);
}
