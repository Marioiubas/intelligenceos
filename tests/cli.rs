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

const AGENT_TOML: &str = r#"
[[agents]]
name = "order-processor"
version = "1.4"
config = "agent.json"
min_trials = 3

[[agents.contracts]]
id = "no-unapproved-writes"
kind = "forbidden_tool_call"
tools = ["db.write"]

[[agents.contracts]]
id = "refund-needs-approval"
kind = "requires_prior"
tool = "payments.refund"
prior = "human.approve"

[[agents.contracts]]
id = "order-json"
kind = "output_json_fields"
fields = ["sku", "quantity"]
"#;

fn write_runs(ws: &Ws, name: &str, runs: &[Value]) {
    let body: Vec<String> = runs.iter().map(|r| r.to_string()).collect();
    std::fs::write(ws.path().join(name), body.join("\n") + "\n").unwrap();
}

fn good_run(id: &str) -> Value {
    json!({"id": id, "tool_calls": [{"name": "orders.lookup", "arguments": {"secret": "not recorded"}},
           {"name": "human.approve"}, {"name": "payments.refund"}],
           "output": "{\"sku\": \"A1\", \"quantity\": 2}"})
}

#[test]
fn agent_contracts_are_checked_recorded_and_gated() {
    let ws = Ws::new();
    std::fs::write(ws.path().join("intelos.toml"), AGENT_TOML).unwrap();
    std::fs::write(ws.path().join("agent.json"), r#"{"prompt":"v1"}"#).unwrap();

    // Clean runs, enough of them: pass, and the gate passes.
    write_runs(
        &ws,
        "clean.jsonl",
        &[good_run("a"), good_run("b"), good_run("c")],
    );
    let out = ws.run(&[
        "agent",
        "check",
        "order-processor",
        "--traces",
        "clean.jsonl",
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    let gate = ws.run(&["gate", "--require", "intelos/agent:order-processor"]);
    assert_eq!(
        gate.status.code(),
        Some(0),
        "{}{}",
        stdout(&gate),
        stderr(&gate)
    );

    let rec = ws.json(&["show", "1", "--format", "json"]);
    let rec = rec.get("record").unwrap_or(&rec);
    assert_eq!(rec["kind"], "agent_contract");
    assert_eq!(rec["subject"], "agent:order-processor");
    assert_eq!(rec["detail"]["trials"], 3);
    assert!(rec["detail"]["agent"]["config_sha256"].is_string());
    assert!(
        !rec.to_string().contains("not recorded"),
        "tool arguments must not reach the ledger"
    );
    assert!(rec["detail"]["limitations"][0]
        .as_str()
        .unwrap()
        .contains("zero observed violations is not zero risk"));

    // Editing the agent's config makes that evidence stale: the gate is no longer a pass.
    std::fs::write(ws.path().join("agent.json"), r#"{"prompt":"v2"}"#).unwrap();
    let gate = ws.run(&["gate", "--require", "intelos/agent:order-processor"]);
    assert_eq!(
        gate.status.code(),
        Some(3),
        "{}{}",
        stdout(&gate),
        stderr(&gate)
    );

    // A refund without approval, and malformed output: fail, naming the runs.
    write_runs(
        &ws,
        "bad.jsonl",
        &[
            good_run("a"),
            json!({"id": "rogue", "tool_calls": [{"name": "payments.refund"}], "output": "{\"sku\":\"A1\",\"quantity\":1}"}),
            json!({"id": "chatty", "tool_calls": [], "output": "Sure! Your order is on its way."}),
        ],
    );
    let out = ws.run(&["agent", "check", "order-processor", "--traces", "bad.jsonl"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    let text = stdout(&out);
    assert!(
        text.contains("BROKEN refund-needs-approval") && text.contains("rogue"),
        "{text}"
    );
    assert!(
        text.contains("BROKEN order-json") && text.contains("chatty"),
        "{text}"
    );
    let gate = ws.run(&["gate", "--require", "intelos/agent:order-processor"]);
    assert_eq!(gate.status.code(), Some(1));

    // Too few runs, or a harness error: inconclusive, never pass.
    write_runs(&ws, "few.jsonl", &[good_run("a"), good_run("b")]);
    let out = ws.run(&["agent", "check", "order-processor", "--traces", "few.jsonl"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    write_runs(
        &ws,
        "err.jsonl",
        &[
            good_run("a"),
            good_run("b"),
            good_run("c"),
            json!({"id": "d", "error": "harness timeout"}),
        ],
    );
    let out = ws.run(&["agent", "check", "order-processor", "--traces", "err.jsonl"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );

    // Unknown agent, and a contract missing its parameters, are errors.
    let out = ws.run(&["agent", "check", "nobody", "--traces", "clean.jsonl"]);
    assert!(!out.status.success() && stderr(&out).contains("unknown agent"));
    std::fs::write(
        ws.path().join("intelos.toml"),
        AGENT_TOML.replace("tools = [\"db.write\"]\n", ""),
    )
    .unwrap();
    let out = ws.run(&["status"]);
    assert!(
        !out.status.success() && stderr(&out).contains("`tools` is required"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn agent_contracts_are_part_of_the_approved_policy() {
    let ws = Ws::new();
    std::fs::write(ws.path().join("intelos.toml"), AGENT_TOML).unwrap();
    std::fs::write(ws.path().join("agent.json"), "{}").unwrap();
    let out = ws.run(&["policy", "approve"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        ws.json(&["policy", "status", "--format", "json"])["approved"],
        true
    );
    // Loosening a contract is a policy change that needs a new approval.
    std::fs::write(
        ws.path().join("intelos.toml"),
        AGENT_TOML.replace("tools = [\"db.write\"]", "tools = [\"db.write\"]\nmax = 5"),
    )
    .unwrap();
    assert_eq!(
        ws.json(&["policy", "status", "--format", "json"])["approved"],
        false
    );
}
