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

/// The process exit code for a recorded verdict, as `Status::exit_code`.
fn verdict_exit(status: &str) -> i32 {
    match status {
        "pass" | "info" => 0,
        "fail" => 1,
        "inconclusive" => 3,
        other => panic!("unknown status {other:?}"),
    }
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

/// ComputeMesh 1.2.3's text interface still works, within bounds
/// (IOS-CM-06): the job summary line, not the exit code, decides; failed or
/// cancelled tasks are a failure, but text cannot show that a success is
/// durable, so it is never a pass; exit 2 without a summary is a usage
/// error, not a failed job.
#[cfg(unix)]
#[test]
fn mesh_text_mode_reads_the_summary_and_never_passes_on_exit_codes() {
    let ws = Ws::new();
    // Stand-in for cmesh 1.2.3: `submit --wait` prints the submitted line,
    // a progress line and the summary for $FAILED failed tasks, then exits $CODE.
    let fake = ws.script(
        "fake-cmesh",
        r#"if [ "$1" = submit ]; then
  echo "submitted job 42 (3 tasks)"
  case " $* " in *" --wait "*|*" -w "*)
    printf '\r[#####] 3/3 done, 0 running, %s failed, 1.0s   \n' "${FAILED:-0}"
    echo "job 42 \"render\": $((3 - ${FAILED:-0})) succeeded, ${FAILED:-0} failed, 0 running, 0 pending of 3 (finished in 1.0s)";;
  esac
fi
exit ${CODE:-0}"#,
    );
    let mesh = |code: &str, failed: &str, args: &[&str]| {
        ws.cmd()
            .env("INTELOS_CMESH", &fake)
            .env("CODE", code)
            .env("FAILED", failed)
            .arg("mesh")
            .args(args)
            .output()
            .unwrap()
    };
    let wait: &[&str] = &[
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
    ];
    let ok = mesh("0", "0", wait);
    // The exit code is the verdict (A-2): text success is inconclusive.
    assert_eq!(ok.status.code(), Some(3), "the verdict's exit code");
    assert!(
        stdout(&ok).contains("submitted job 42"),
        "output is passed through"
    );
    assert!(
        stderr(&ok).contains("ComputeMesh INCONCLUSIVE · render (job 42, 3 tasks)"),
        "{}",
        stderr(&ok)
    );
    let failed = mesh("2", "1", wait);
    assert_eq!(failed.status.code(), Some(1), "a FAIL exits 1");
    // A usage error: exit 2, no summary.
    let usage = mesh("2", "0", &["--", "wait"]);
    assert_eq!(
        usage.status.code(),
        Some(3),
        "cmesh's usage error is recorded"
    );
    let unreachable = mesh("1", "0", &["--", "wait", "7"]);
    assert_eq!(unreachable.status.code(), Some(3));
    let submitted = mesh("0", "0", &["--", "submit", "--", "true"]);
    assert_eq!(submitted.status.code(), Some(0));
    // Not recorded: cmesh's own exit code.
    let passthrough = mesh("0", "0", &["--", "status"]);
    assert_eq!(passthrough.status.code(), Some(0));
    let passthrough = mesh("4", "0", &["--", "status"]);
    assert_eq!(passthrough.status.code(), Some(4));

    let log = ws.json(&["log", "--source", "computemesh", "--format", "json"]);
    let statuses: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        statuses,
        [
            "info",
            "inconclusive",
            "inconclusive",
            "fail",
            "inconclusive"
        ],
        "status is not recorded"
    );
    assert_eq!(log[4]["detail"]["interface"], "text");
    assert!(
        log[4]["title"].as_str().unwrap().contains("durable"),
        "{}",
        log[4]
    );
    assert!(
        log[2]["title"].as_str().unwrap().contains("usage error"),
        "{}",
        log[2]
    );
    assert_eq!(log[3]["detail"]["job_id"], 42);
    assert_eq!(log[3]["detail"]["job_state"], "failed");
    assert_eq!(log[1]["subject"], "job-7");

    let p = ws.json(&["status", "--format", "json"]);
    assert_eq!(p["verdict"], "fail");
    assert_eq!(
        ws.run(&["gate", "-r", "computemesh/render"]).status.code(),
        Some(1)
    );
}

/// `intelos mesh` with ComputeMesh 1.3's `--json` (`computemesh.cli/v1`):
/// the adapter rows of the independent review's regression matrix
/// (IOS-CM-01..04, 06), end to end through the `intelos` binary. Every
/// record is read back by a new `intelos` process from the workspace ledger.
#[cfg(unix)]
#[test]
fn mesh_json_regression_matrix() {
    let ws = Ws::new();
    // Prints $OUT on stdout, noise on stderr, and exits with $CODE; with
    // $KILL it kills itself instead (interrupted while waiting).
    let fake = ws.script(
        "fake-cmesh",
        "echo 'warning: upload progress 50%' >&2; [ -n \"$OUT\" ] && printf '%s\\n' \"$OUT\"; \
         [ -n \"$KILL\" ] && kill -9 $$; exit ${CODE:-0}",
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
    let doc = |job: Value| {
        json!({"schema": "computemesh.cli/v1", "kind": "submitted",
               "job_id": 9, "tasks": 3, "job": job})
        .to_string()
    };
    let job = |state: &str| {
        let (s, f, c) = match state {
            "succeeded" => (3, 0, 0),
            "failed" => (2, 1, 0),
            "cancelled" => (1, 0, 2),
            _ => (0, 0, 0),
        };
        json!({"id": 9, "name": "t", "state": state, "finished": true,
            "durable": true, "service": false, "total": 3, "pending": 0, "running": 0,
            "succeeded": s, "failed": f, "cancelled": c,
            "elapsed_ms": 5, "blocked_reasons": [], "depends_on": [],
            "cancel_reason": null, "endpoints": [], "restarts": 0})
    };
    let set = |mut j: Value, k: &str, v: Value| {
        j[k] = v;
        j
    };
    let unset = |mut j: Value, k: &str| {
        j.as_object_mut().unwrap().remove(k);
        j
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
    let wait_doc = |j: Value| {
        json!({"schema": "computemesh.cli/v1", "kind": "job", "job": j,
               "tasks": [], "tasks_truncated": false})
        .to_string()
    };

    // (matrix row, stdout, exit code, command, expected status)
    let rows: Vec<(&str, String, &str, &[&str], &str)> = vec![
        ("valid succeeded durable job, exit 0", doc(job("succeeded")), "0", submit_wait, "pass"),
        ("wait: valid succeeded durable job, exit 0", wait_doc(job("succeeded")), "0", &["wait", "--json", "9"], "pass"),
        ("cancelled job, exit 0", doc(job("cancelled")), "0", submit_wait, "fail"),
        ("cancelled job, exit 2", doc(job("cancelled")), "2", submit_wait, "fail"),
        ("wait: cancelled job, exit 2", wait_doc(job("cancelled")), "2", &["wait", "--json", "9"], "fail"),
        ("failed job, exit 2", doc(job("failed")), "2", submit_wait, "fail"),
        ("succeeded job, exit 2", doc(job("succeeded")), "2", submit_wait, "inconclusive"),
        ("succeeded job, exit 1", doc(job("succeeded")), "1", submit_wait, "inconclusive"),
        ("succeeded job, durable false", doc(set(job("succeeded"), "durable", json!(false))), "0", submit_wait, "inconclusive"),
        ("succeeded job, durability missing", doc(unset(job("succeeded"), "durable")), "0", submit_wait, "inconclusive"),
        ("empty stdout, exit 0", String::new(), "0", submit_wait, "inconclusive"),
        ("truncated JSON, exit 0", r#"{"schema":"computemesh.cli/v1","kind":"subm"#.into(), "0", submit_wait, "inconclusive"),
        ("missing schema, exit 0", json!({"kind": "submitted", "job_id": 9, "tasks": 3, "job": job("succeeded")}).to_string(), "0", submit_wait, "inconclusive"),
        ("missing job state, exit 0", doc(unset(job("succeeded"), "state")), "0", submit_wait, "inconclusive"),
        ("missing job id, exit 0", json!({"schema": "computemesh.cli/v1", "kind": "submitted", "tasks": 3, "job": job("succeeded")}).to_string(), "0", submit_wait, "inconclusive"),
        ("multiple conflicting documents", format!("{}\n{}", doc(job("cancelled")), doc(job("succeeded"))), "0", submit_wait, "inconclusive"),
        ("incorrect document kind", wait_doc(job("succeeded")), "0", submit_wait, "inconclusive"),
        ("mismatched job identities (submit)", doc(set(job("succeeded"), "id", json!(10))), "0", submit_wait, "inconclusive"),
        ("mismatched job identities (wait)", wait_doc(job("succeeded")), "0", &["wait", "--json", "8"], "inconclusive"),
        ("unknown terminal state", doc(job("paused")), "0", submit_wait, "inconclusive"),
        ("unknown terminal state, exit 2", doc(job("paused")), "2", submit_wait, "inconclusive"),
        ("another schema", json!({"schema": "computemesh.cli/v2", "kind": "submitted", "job_id": 9, "tasks": 3, "job": job("succeeded")}).to_string(), "0", submit_wait, "inconclusive"),
        ("error document", json!({"schema": "computemesh.cli/v1", "kind": "error", "error": "connecting to 10.0.0.5:7878: refused"}).to_string(), "1", submit_wait, "inconclusive"),
        ("usage error: exit 2, no document", String::new(), "2", submit_wait, "inconclusive"),
    ];
    for (row, out, code, args, want) in &rows {
        let o = mesh(out, code, args);
        // The exit code is the verdict, not cmesh's (A-2).
        assert_eq!(
            o.status.code(),
            Some(verdict_exit(want)),
            "{row}: exits with its verdict (cmesh exited {code})"
        );
        let r = last();
        assert_eq!(
            r["detail"]["exit_code"],
            code.parse::<i64>().unwrap(),
            "{row}: cmesh's code is recorded"
        );
        assert_eq!(r["status"], *want, "{row}: {r}");
        assert_eq!(r["detail"]["interface"], "json", "{row}");
        if *want != "pass" {
            assert!(
                !r["detail"]["reasons"].as_array().unwrap().is_empty(),
                "{row}: says why"
            );
        }
    }

    // Details of particular rows, read back from the ledger.
    mesh(&doc(job("cancelled")), "0", submit_wait);
    let r = last();
    assert!(
        r["detail"]["protocol_inconsistency"]
            .as_str()
            .unwrap()
            .contains("exited 0"),
        "{r}"
    );
    assert!(
        r["title"]
            .as_str()
            .unwrap()
            .contains("protocol inconsistency"),
        "{r}"
    );
    mesh(
        &doc(set(job("succeeded"), "durable", json!(false))),
        "0",
        submit_wait,
    );
    let r = last();
    assert_eq!(r["detail"]["job_durable"], false);
    assert!(r["title"].as_str().unwrap().contains("not durable"), "{r}");
    let o = mesh(
        &json!({"schema": "computemesh.cli/v2", "kind": "submitted"}).to_string(),
        "0",
        submit_wait,
    );
    assert!(stderr(&o).contains("computemesh.cli/v2"), "{}", stderr(&o));
    assert!(last()["detail"]["json_problem"]
        .as_str()
        .unwrap()
        .contains("schema"));
    mesh("", "2", submit_wait);
    assert!(last()["title"]
        .as_str()
        .unwrap()
        .contains("nothing on stdout"));
    assert!(last()["detail"]["reasons"]
        .to_string()
        .contains("usage error"));
    mesh(&doc(job("succeeded")), "0", submit_wait);
    let r = last();
    assert_eq!(
        (
            r["detail"]["job_state"].clone(),
            r["detail"]["job_finished"].clone(),
            r["detail"]["job_durable"].clone()
        ),
        ("succeeded".into(), true.into(), true.into())
    );

    // Interrupted during wait: no successful evidence.
    for args in [submit_wait, &["wait", "--json", "9"][..]] {
        let o = ws
            .cmd()
            .env("INTELOS_CMESH", &fake)
            .env("KILL", "1")
            .args(["mesh", "--"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
        let r = last();
        assert_eq!(r["status"], "inconclusive", "{r}");
        assert_eq!(r["detail"]["exit_code"], Value::Null);
        assert!(
            r["detail"]["reasons"].to_string().contains("interrupted"),
            "{r}"
        );
    }
    // Even if a success document got out before the kill.
    let o = ws
        .cmd()
        .env("INTELOS_CMESH", &fake)
        .env("OUT", doc(job("succeeded")))
        .env("KILL", "1")
        .args(["mesh", "--"])
        .args(submit_wait)
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    assert_eq!(last()["status"], "inconclusive");

    let all = ws.json(&[
        "log",
        "--source",
        "computemesh",
        "--format",
        "json",
        "-n",
        "1000",
    ]);
    assert_eq!(all.as_array().unwrap().len(), rows.len() + 5 + 3, "{all}");
    assert!(ws.cmd().args(["verify"]).output().unwrap().status.success());
}

/// IOS-CM-07 through `intelos mesh`: a pass needs every task count,
/// present and a non-negative integer, `succeeded == total`, no failed,
/// cancelled, pending or running task, and (for `submit`) the document's
/// `tasks` equal to the job's `total`. Otherwise: inconclusive.
#[cfg(unix)]
#[test]
fn mesh_json_task_counts_regression() {
    let ws = Ws::new();
    let fake = ws.script("fake-cmesh", "printf '%s\\n' \"$OUT\"; exit ${CODE:-0}");
    let mesh = |out: &str, args: &[&str]| {
        let o = ws
            .cmd()
            .env("INTELOS_CMESH", &fake)
            .env("OUT", out)
            .env("CODE", "0")
            .args(["mesh", "--"])
            .args(args)
            .output()
            .unwrap();
        let r = ws.json(&[
            "log",
            "--source",
            "computemesh",
            "--format",
            "json",
            "-n",
            "1",
        ])[0]
            .clone();
        let want = verdict_exit(r["status"].as_str().unwrap());
        assert_eq!(o.status.code(), Some(want), "{}", stderr(&o));
        r
    };
    let submit: &[&str] = &["submit", "--json", "--wait", "-r", "0:2", "--", "true"];
    let wait: &[&str] = &["wait", "--json", "9"];
    let ok = json!({"id": 9, "name": "t", "state": "succeeded", "finished": true,
        "durable": true, "service": false, "total": 3, "pending": 0, "running": 0,
        "succeeded": 3, "failed": 0, "cancelled": 0, "elapsed_ms": 5,
        "blocked_reasons": [], "depends_on": [], "cancel_reason": null,
        "endpoints": [], "restarts": 0});
    let submitted = |job: &Value, tasks: Option<Value>| {
        let mut d = json!({"schema": "computemesh.cli/v1", "kind": "submitted",
                           "job_id": 9, "job": job});
        if let Some(t) = tasks {
            d["tasks"] = t;
        }
        d.to_string()
    };
    let job_doc = |job: &Value| {
        json!({"schema": "computemesh.cli/v1", "kind": "job", "job": job,
               "tasks": [], "tasks_truncated": false})
        .to_string()
    };
    let set = |k: &str, v: Value| {
        let mut j = ok.clone();
        j[k] = v;
        j
    };
    let unset = |k: &str| {
        let mut j = ok.clone();
        j.as_object_mut().unwrap().remove(k);
        j
    };

    // The control: complete counts pass, through submit and wait.
    assert_eq!(
        mesh(&submitted(&ok, Some(json!(3))), submit)["status"],
        "pass"
    );
    assert_eq!(mesh(&job_doc(&ok), wait)["status"], "pass");

    let counts = [
        "total",
        "succeeded",
        "failed",
        "cancelled",
        "pending",
        "running",
    ];
    let mut cases: Vec<(String, Value, &str)> = Vec::new();
    for (i, c) in counts.iter().enumerate() {
        cases.push((format!("{c} missing"), unset(c), c));
        cases.push((format!("{c} null"), set(c, Value::Null), c));
        // One malformed value per count, rotating through the kinds.
        let (what, v) = [
            ("a string", json!("3")),
            ("negative", json!(-1)),
            ("a fraction", json!(1.5)),
            ("a float", json!(3.0)),
            ("a bool", json!(false)),
            ("an object", json!({"n": 3})),
        ][i]
            .clone();
        cases.push((format!("{c} {what}"), set(c, v), c));
    }
    let mut all_missing = ok.clone();
    for c in counts {
        all_missing.as_object_mut().unwrap().remove(c);
    }
    cases.push(("every count missing".into(), all_missing, "total"));
    for (what, j) in [
        ("succeeded short of total", set("succeeded", json!(2))),
        ("succeeded above total", set("succeeded", json!(4))),
        ("a failed task", set("failed", json!(1))),
        ("a cancelled task", set("cancelled", json!(1))),
        ("a pending task", set("pending", json!(1))),
        ("a running task", set("running", json!(1))),
    ] {
        cases.push((what.into(), j, "conflicting"));
    }
    for (row, job, why) in &cases {
        for (path, out, args) in [
            ("submit", submitted(job, Some(json!(3))), submit),
            ("wait", job_doc(job), wait),
        ] {
            let r = mesh(&out, args);
            assert_eq!(r["status"], "inconclusive", "{path}, {row}: {r}");
            assert!(
                r["detail"]["reasons"].to_string().contains(why),
                "{path}, {row}: {r}"
            );
        }
    }
    // The submitted document's own task count.
    for (row, tasks, why) in [
        ("tasks missing", None, "no \\\"tasks\\\" count"),
        ("tasks null", Some(Value::Null), "is null"),
        (
            "tasks a string",
            Some(json!("3")),
            "not a non-negative integer",
        ),
        (
            "tasks negative",
            Some(json!(-3)),
            "not a non-negative integer",
        ),
        (
            "tasks a fraction",
            Some(json!(2.5)),
            "not a non-negative integer",
        ),
        ("tasks below total", Some(json!(2)), "reports 2 tasks"),
        ("tasks above total", Some(json!(4)), "reports 4 tasks"),
    ] {
        let r = mesh(&submitted(&ok, tasks), submit);
        assert_eq!(r["status"], "inconclusive", "{row}: {r}");
        assert!(
            r["detail"]["reasons"].to_string().contains(why),
            "{row}: {r}"
        );
    }
    assert!(ws.cmd().args(["verify"]).output().unwrap().status.success());
}

/// The independent acceptance run's findings on a081229 (A-1..A-4),
/// end to end through the `intelos` binary.
#[cfg(unix)]
#[test]
fn mesh_acceptance_findings_regression() {
    let ws = Ws::new();
    let done = ws.path().join("cmesh-finished");
    // $OUT is printed with printf's %b, so "\377" is a raw 0xff byte. With
    // $SLOW the fake sleeps after printing and marks that it finished, to
    // show intelos waited for it.
    let fake = ws.script(
        "fake-cmesh",
        &format!(
            "[ -n \"$OUT\" ] && printf '%b\\n' \"$OUT\"; [ -n \"$KILL\" ] && kill -9 $$; \
             [ -n \"$SLOW\" ] && sleep 1 && touch '{}'; exit ${{CODE:-0}}",
            done.display()
        ),
    );
    let run = |out: &str, code: &str, extra: &[(&str, &str)], args: &[&str]| {
        let mut c = ws.cmd();
        c.env("INTELOS_CMESH", &fake)
            .env("OUT", out)
            .env("CODE", code);
        for (k, v) in extra {
            c.env(k, v);
        }
        let o = c.args(["mesh", "--"]).args(args).output().unwrap();
        let r = ws.json(&[
            "log",
            "--source",
            "computemesh",
            "--format",
            "json",
            "-n",
            "1",
        ])[0]
            .clone();
        (o, r)
    };
    let submit: &[&str] = &["submit", "--json", "--wait", "-r", "0:2", "--", "true"];
    let job = r#"{"id":9,"state":"succeeded","finished":true,"durable":true,"total":3,"succeeded":3,"failed":0,"cancelled":0,"pending":0,"running":0,"cancel_reason":null,"endpoints":[{"id":1},{"id":2}]}"#;
    let doc = |job: &str| {
        format!(
            r#"{{"schema":"computemesh.cli/v1","kind":"submitted","job_id":9,"tasks":3,"job":{job}}}"#
        )
    };

    // The control: a valid document passes and exits 0. The same key in
    // different objects ("id" in job and in each endpoint) is not a repeat.
    let (o, r) = run(&doc(job), "0", &[], submit);
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(o.status.code(), Some(0));

    // A-1: a repeated key, at any level, is not used.
    let failed_then_ok = job.replace(
        r#""state":"succeeded""#,
        r#""state":"failed","state":"succeeded""#,
    );
    let durable_twice = job.replace(r#""durable":true"#, r#""durable":false,"durable":true"#);
    let nested = job.replace(r#"{"id":2}"#, r#"{"id":2,"id":3}"#);
    let top = doc(job).replace(r#""job_id":9"#, r#""job_id":8,"job_id":9"#);
    for (row, out) in [
        ("state failed then succeeded", doc(&failed_then_ok)),
        ("durable false then true", doc(&durable_twice)),
        ("nested in an array", doc(&nested)),
        ("top level", top),
    ] {
        let (o, r) = run(&out, "0", &[], submit);
        assert_eq!(r["status"], "inconclusive", "A-1 {row}: {r}");
        assert_eq!(o.status.code(), Some(3), "A-1 {row}");
        assert!(
            r["detail"]["json_problem"]
                .as_str()
                .unwrap()
                .contains("repeats a key"),
            "A-1 {row}: {r}"
        );
    }

    // A-2: the exit code is the verdict; cmesh's stays in the record.
    let cancelled = job
        .replace(r#""state":"succeeded""#, r#""state":"cancelled""#)
        .replace(r#""succeeded":3"#, r#""succeeded":1"#)
        .replace(r#""cancelled":0"#, r#""cancelled":2"#);
    let not_durable = job.replace(r#""durable":true"#, r#""durable":false"#);
    for (row, out, code, status, exit) in [
        (
            "M2: cancelled, cmesh exit 0",
            doc(&cancelled),
            "0",
            "fail",
            1,
        ),
        ("cancelled, cmesh exit 2", doc(&cancelled), "2", "fail", 1),
        (
            "M6: durable false, cmesh exit 0",
            doc(&not_durable),
            "0",
            "inconclusive",
            3,
        ),
        (
            "error document, cmesh exit 1",
            r#"{"schema":"computemesh.cli/v1","kind":"error","error":"refused"}"#.into(),
            "1",
            "inconclusive",
            3,
        ),
    ] {
        let (o, r) = run(&out, code, &[], submit);
        assert_eq!(r["status"], status, "A-2 {row}: {r}");
        assert_eq!(o.status.code(), Some(exit), "A-2 {row}");
        assert_eq!(r["detail"]["exit_code"], code.parse::<i64>().unwrap());
    }

    // A-3: stdout that is not UTF-8. intelos records an inconclusive,
    // passes the bytes through, and waits for cmesh to exit.
    let bad = doc(job).replace(r#""t"#, "\\377\"t");
    let _ = std::fs::remove_file(&done);
    let (o, r) = run(&bad, "0", &[("SLOW", "1")], submit);
    assert!(done.exists(), "intelos returned before cmesh exited");
    assert_eq!(r["status"], "inconclusive", "A-3: {r}");
    assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
    assert!(!stderr(&o).contains("error:"), "{}", stderr(&o));
    assert!(
        r["detail"]["json_problem"]
            .as_str()
            .unwrap()
            .contains("not valid UTF-8"),
        "A-3: {r}"
    );
    assert!(o.stdout.contains(&0xff), "cmesh's bytes are passed through");
    // Text mode reads it lossily and still finds the summary.
    let (o, r) = run(
        "submitted job 5 (3 tasks) \\377\njob 5 \"t\": 2 succeeded, 1 failed, 0 running, 0 pending of 3 (finished in 1s)",
        "2",
        &[],
        &["submit", "--wait", "--", "true"],
    );
    assert_eq!(r["status"], "fail", "A-3 text: {r}");
    assert_eq!(o.status.code(), Some(1));

    // A-4 (1): killed before it printed anything: "interrupted" only.
    let (o, r) = run("", "0", &[("KILL", "1")], submit);
    assert_eq!(r["status"], "inconclusive", "{r}");
    assert_eq!(o.status.code(), Some(3));
    for text in [r.to_string(), stderr(&o)] {
        assert!(text.contains("interrupted"), "A-4: {text}");
        assert!(!text.contains("1.3 or later"), "A-4: {text}");
    }
    // A-4 (2): text mode, exit 2, a submitted job but no summary for it.
    let (_, r) = run(
        "submitted job 5 (3 tasks)\njob 6 \"t\": 2 succeeded, 1 failed, 0 running, 0 pending of 3 (finished in 1s)",
        "2",
        &[],
        &["submit", "--wait", "--", "true"],
    );
    assert_eq!(r["status"], "inconclusive", "{r}");
    let reasons = r["detail"]["reasons"].to_string();
    assert!(reasons.contains("after submitting job 5"), "A-4: {r}");
    assert!(!reasons.contains("usage error"), "A-4: {r}");
    // Without a submitted line it is still a usage error.
    let (_, r) = run("", "2", &[], &["submit", "--wait", "--", "true"]);
    assert!(
        r["detail"]["reasons"].to_string().contains("usage error"),
        "{r}"
    );

    assert!(ws.cmd().args(["verify"]).output().unwrap().status.success());
}

/// Failed persistence is an explicit error: nothing is reported as
/// recorded, and intelos exits 2 instead of passing cmesh's 0 through. A
/// corrupt ledger stops `intelos mesh` before cmesh runs.
#[cfg(unix)]
#[test]
fn mesh_ledger_failures_are_explicit_errors() {
    let ws = Ws::new();
    let ran = ws.path().join("ran");
    let fake = ws.script(
        "fake-cmesh",
        &format!("touch '{}'; printf '%s\\n' \"$OUT\"; exit 0", ran.display()),
    );
    let ok = json!({"schema": "computemesh.cli/v1", "kind": "submitted", "job_id": 9,
        "tasks": 1, "job": {"id": 9, "state": "succeeded", "finished": true, "durable": true,
        "total": 1, "succeeded": 1, "failed": 0, "cancelled": 0, "pending": 0, "running": 0}})
    .to_string();
    let mesh = || {
        ws.cmd()
            .env("INTELOS_CMESH", &fake)
            .env("OUT", &ok)
            .args(["mesh", "--", "submit", "--json", "--wait", "--", "true"])
            .output()
            .unwrap()
    };
    assert_eq!(mesh().status.code(), Some(0));
    let db = ws.path().join(".intelos/ledger.db");
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON records \
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    }
    let o = mesh();
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    assert!(stderr(&o).contains("error:"), "{}", stderr(&o));
    assert!(stderr(&o).contains("disk full"), "{}", stderr(&o));
    assert!(!stderr(&o).contains("recorded #"), "{}", stderr(&o));
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("DROP TRIGGER refuse;").unwrap();
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM records WHERE source = 'computemesh'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "the failed run left no record");
    }
    // A corrupt ledger: an error before anything runs.
    std::fs::remove_file(&ran).unwrap();
    for f in ["ledger.db-wal", "ledger.db-shm"] {
        let _ = std::fs::remove_file(ws.path().join(".intelos").join(f));
    }
    std::fs::write(&db, b"this is not a SQLite database, it was overwritten").unwrap();
    let o = mesh();
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    assert!(stderr(&o).contains("error:"), "{}", stderr(&o));
    assert!(!ran.exists(), "cmesh did not run");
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

/// `verify` alone cannot see a chain that was rewritten from the change on, or
/// one that lost its newest records. With a head kept elsewhere it can.
#[test]
fn verify_against_a_kept_head_detects_a_rewritten_or_truncated_chain() {
    let ws = Ws::new();
    let add = |title: &str| {
        let o = ws.run(&[
            "record",
            "--source",
            "manual",
            "--subject",
            "s",
            "--kind",
            "k",
            "--status",
            "fail",
            "--title",
            title,
        ]);
        assert!(o.status.success());
    };
    let head = || {
        let o = ws.run(&["verify"]);
        assert_eq!(o.status.code(), Some(0), "{}", stdout(&o));
        let out = stdout(&o);
        out.lines()
            .find_map(|l| l.strip_prefix("head: "))
            .unwrap()
            .to_string()
    };
    add("one");
    let middle = head();
    add("two");
    let kept = head();
    // A head from before is still there after the ledger grew.
    add("three");
    for h in [&middle, &kept, &kept.to_uppercase()] {
        assert_eq!(
            ws.run(&["verify", "--expect-head", h]).status.code(),
            Some(0)
        );
    }
    let bad = |h: &str| {
        let o = ws.run(&["verify", "--expect-head", h]);
        assert_eq!(o.status.code(), Some(1), "{}", stdout(&o));
        assert!(
            stdout(&o).contains("no record has the expected head"),
            "{}",
            stdout(&o)
        );
    };
    // Dropping the newest records leaves a valid chain.
    let db = rusqlite::Connection::open(ws.path().join(".intelos/ledger.db")).unwrap();
    db.execute_batch("DROP TRIGGER records_no_delete; DELETE FROM records WHERE seq > 1;")
        .unwrap();
    drop(db);
    assert_eq!(head(), middle);
    bad(&kept);
    assert_eq!(
        ws.run(&["verify", "--expect-head", &middle]).status.code(),
        Some(0)
    );
    // So does writing other records in their place.
    add("two, rewritten");
    head();
    bad(&kept);
    for h in ["abc", &"0".repeat(64)] {
        assert_eq!(
            ws.run(&["verify", "--expect-head", h]).status.code(),
            Some(2)
        );
    }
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
fn mcp_a_result_that_an_agent_reports_again_counts_again() {
    let ws = Ws::new();
    let report = |id, status: &str| {
        let args = json!({"source": "agent", "subject": "s", "kind": "check",
            "status": status, "title": format!("check: {status}")});
        call(id, "record_evidence", args)
    };
    let gate = |id| call(id, "gate", json!({}));
    let resp = mcp(
        &ws,
        &["--allow-write"],
        &[
            report(1, "fail"),
            report(2, "pass"),
            gate(3),
            report(4, "fail"),
            gate(5),
            // The same result twice in a row is one record.
            report(6, "fail"),
            report(7, "pass"),
            gate(8),
        ],
    );
    let of = |i: usize| &resp[i - 1]["result"]["structuredContent"];
    let recorded = [1, 2, 4, 6, 7].map(|i| {
        let r = of(i);
        (r["seq"].as_i64().unwrap(), r["duplicate"] == true)
    });
    assert_eq!(
        recorded,
        [(1, false), (2, false), (3, false), (3, true), (4, false)]
    );
    assert_eq!(
        [3, 5, 8].map(|i| of(i)["verdict"].as_str().unwrap()),
        ["pass", "fail", "pass"]
    );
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
