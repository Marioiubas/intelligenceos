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

/// Chronos EXP-0047 end to end with the real binary: the shared contract's
/// fixtures (real `chronos envelope` output) ingested into a fresh workspace.
fn chronos_fixture(kind: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("contracts/chronos/simulation-evidence/1/fixtures")
        .join(kind)
        .join(format!("{name}.json"))
}

const CHRONOS_EXP_0047: [&str; 9] = [
    "computemesh-partition-scenario-envelope",
    "computemesh-power-normal-scenario-envelope",
    "computemesh-worker-crash-scenario-envelope",
    "power-later-torn-scenario-envelope",
    "prevote-lossy-scenario-envelope",
    "computemesh-worker-crash-r11-min-scenario-envelope",
    "computemesh-worker-crash-r11-min-minimize-envelope",
    "raft-power-loss-explore-envelope",
    "computemesh-worker-crash-explore-envelope",
];

fn ingest(ws: &Ws, file: &Path) -> Output {
    ws.run(&["ingest", "envelope", file.to_str().unwrap()])
}

#[test]
fn chronos_simulations_have_their_own_verdict_and_never_decide_operational_posture() {
    let ws = Ws::new();
    for name in CHRONOS_EXP_0047 {
        let out = ingest(&ws, &chronos_fixture("valid", name));
        assert!(out.status.success(), "{name}: {}", stderr(&out));
    }
    // Re-ingesting the same bytes appends nothing.
    let again = ingest(
        &ws,
        &chronos_fixture("valid", "power-later-torn-scenario-envelope"),
    );
    let said = stdout(&again) + &stderr(&again);
    assert!(said.contains("already recorded"), "{said}");

    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(p["verdict"], "inconclusive");
    assert_eq!(p["verdict_scope"], "operational");
    assert_eq!(p["groups"]["operational"]["subjects"], 0);
    assert_eq!(p["groups"]["simulation"]["verdict"], "fail");
    assert_eq!(p["groups"]["simulation"]["pass"], 5);
    assert_eq!(p["groups"]["simulation"]["fail"], 1);
    let torn = p["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["subject"] == "simulation:raft/power-later-torn")
        .unwrap();
    assert_eq!(torn["status"], "fail");
    assert_eq!(torn["effective"], "fail");
    assert_eq!(torn["counted_status"], "fail");
    assert_eq!(torn["group"], "simulation");
    assert_eq!(torn["contract"], "chronos.simulation-evidence/1");

    let text = stdout(&ws.run(&["status"]));
    assert!(
        text.starts_with("Intelligence OS posture: INCONCLUSIVE"),
        "{text}"
    );
    assert!(text.contains("Simulation evidence:     FAIL"), "{text}");
    assert!(
        text.contains("simulations never establish operational correctness"),
        "{text}"
    );

    // Default gate: operational only. Explicit gates as in EXP-0047.
    let code = |args: &[&str]| ws.run(args).status.code();
    assert_eq!(code(&["gate"]), Some(3));
    assert_eq!(code(&["gate", "-r", "chronos"]), Some(1));
    assert_eq!(
        code(&[
            "gate",
            "-r",
            "chronos/simulation:computemesh-1.2.1/computemesh-partition"
        ]),
        Some(0)
    );
    assert_eq!(
        code(&["gate", "-r", "chronos/simulation:raft/power-later-torn"]),
        Some(1)
    );
    assert_eq!(code(&["gate", "-r", "computemesh"]), Some(3));
    assert_eq!(code(&["gate", "-r", "codeproof"]), Some(3));

    // Add an operational pass: the workspace passes, the simulation still fails.
    let op = ws.path().join("op.json");
    std::fs::write(
        &op,
        json!({"source": "aegisq", "subject": "api-gateway", "kind": "pq_readiness",
               "status": "pass", "title": "hybrid key exchange on every endpoint"})
        .to_string(),
    )
    .unwrap();
    assert!(ingest(&ws, &op).status.success());
    assert_eq!(code(&["gate"]), Some(0));
    assert_eq!(code(&["gate", "-r", "aegisq", "-r", "chronos"]), Some(1));
    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(
        (
            p["verdict"].as_str(),
            p["groups"]["simulation"]["verdict"].as_str()
        ),
        (Some("pass"), Some("fail"))
    );

    // The ledger keeps every record and its chain.
    let v = ws.json(&["verify", "--format", "json"]);
    assert_eq!(
        (v["ok"].as_bool(), v["records"].as_u64()),
        (Some(true), Some(10))
    );
}

#[test]
fn status_source_filter_is_display_only() {
    let ws = Ws::new();
    for name in CHRONOS_EXP_0047 {
        assert!(ingest(&ws, &chronos_fixture("valid", name))
            .status
            .success());
    }
    let p = ws.json(&["status", "--source", "chronos", "--format", "json"]);
    assert_eq!(p["entries"].as_array().unwrap().len(), 6);
    assert_eq!(p["shown"]["source"], "chronos");
    assert_eq!(p["verdict"], "inconclusive", "verdicts are not filtered");
    let p = ws.json(&["status", "--source", "codeproof", "--format", "json"]);
    assert_eq!(p["entries"].as_array().unwrap().len(), 0);
    assert_eq!(p["groups"]["simulation"]["verdict"], "fail");
    assert!(
        stdout(&ws.run(&["status", "--source", "codeproof"])).contains("Showing 0 of 6 subjects")
    );
    // Not a gate option, and not a way around a bad name.
    assert_eq!(
        ws.run(&["gate", "--source", "codeproof"]).status.code(),
        Some(2)
    );
    assert_ne!(
        ws.run(&["status", "--source", "Code Proof"]).status.code(),
        Some(0)
    );
}

#[test]
fn contract_violations_stay_operational_and_never_pass() {
    let ws = Ws::new();
    assert!(ingest(
        &ws,
        &chronos_fixture("invalid", "pass-with-failed-invariant")
    )
    .status
    .success());
    let p = ws.json(&["status", "--format", "json"]);
    let e = &p["entries"][0];
    assert_eq!(
        (e["group"].as_str(), e["status"].as_str()),
        (Some("operational"), Some("pass"))
    );
    assert!(e["contract_error"]
        .as_str()
        .unwrap()
        .contains("1 invariant(s) failed"));
    assert_eq!(p["verdict"], "inconclusive");
    assert_eq!(ws.run(&["gate"]).status.code(), Some(3));
    assert_eq!(ws.run(&["gate", "-r", "chronos"]).status.code(), Some(3));
    // A foreign source cannot borrow the contract to set a failure aside.
    let mut v: Value = serde_json::from_slice(
        &std::fs::read(chronos_fixture("invalid", "foreign-source")).unwrap(),
    )
    .unwrap();
    v["status"] = "fail".into();
    let f = ws.path().join("hidden.json");
    std::fs::write(&f, v.to_string()).unwrap();
    assert!(ingest(&ws, &f).status.success());
    assert_eq!(ws.run(&["gate"]).status.code(), Some(1));
    // Unknown top-level fields are refused before any contract is consulted.
    let out = ingest(&ws, &chronos_fixture("invalid", "unknown-top-level-field"));
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
}

#[test]
fn a_malformed_passing_simulation_is_counted_inconclusive_by_the_binary() {
    let ws = Ws::new();
    assert!(
        ingest(&ws, &chronos_fixture("invalid", "pass-without-replay"))
            .status
            .success()
    );
    let p = ws.json(&["status", "--format", "json"]);
    let e = &p["entries"][0];
    assert_eq!(
        (
            &e["status"],
            &e["effective"],
            &e["counted_status"],
            &e["group"]
        ),
        (
            &json!("pass"),
            &json!("pass"),
            &json!("inconclusive"),
            &json!("operational")
        )
    );
    assert_eq!(p["groups"]["operational"]["pass"], 0);
    assert_eq!(p["groups"]["operational"]["inconclusive"], 1);
    assert_eq!(p["verdict"], "inconclusive");
    assert_eq!(ws.run(&["gate"]).status.code(), Some(3));
    assert_eq!(ws.run(&["gate", "-r", "chronos"]).status.code(), Some(3));
    let text = stdout(&ws.run(&["status"]));
    assert!(
        text.contains("(0 pass, 0 fail, 1 inconclusive operational)"),
        "{text}"
    );
}
