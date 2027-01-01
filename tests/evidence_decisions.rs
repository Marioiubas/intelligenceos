//! Decisions made from the ledger when the evidence changes, crosses another
//! program or cannot be read or written. Reported by Chronos (T1 to T10).

#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use axum::routing::post;
use axum::{Json, Router};
use intelligenceos::evidence::{sha256_hex, Envelope};
use intelligenceos::ledger::Ledger;
use serde_json::{json, Value};

const DAY: u64 = 86_400;

/// Answers "number <n>" with <n>. `sloppy` is wrong on every third number.
async fn completions(Json(b): Json<Value>) -> Json<Value> {
    let last = b["messages"].as_array().and_then(|m| m.last()).cloned();
    let text = last
        .and_then(|m| m["content"].as_str().map(String::from))
        .unwrap_or_default();
    let n: u64 = text
        .split_whitespace()
        .last()
        .and_then(|w| w.parse().ok())
        .unwrap_or(0);
    let wrong = b["model"] == "sloppy" && n % 3 == 0;
    let content = if wrong { "no".into() } else { n.to_string() };
    Json(json!({
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    }))
}

struct Ws {
    dir: tempfile::TempDir,
    port: u16,
    rt: tokio::runtime::Runtime,
}

struct Gateway(Child, u16);

impl Drop for Gateway {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn model(name: &str, upstream: &str, more: &str) -> String {
    format!(
        "[[models]]\nname = \"{name}\"\nprovider = \"gpu\"\nupstream = \"{upstream}\"\n{more}\n"
    )
}

fn evaluation(model: &str, status: &str, n: u32, detail: Value) -> Vec<u8> {
    let mut d = detail;
    d["n"] = json!(n);
    serde_json::to_vec(&json!({"source": "bench", "subject": format!("t/{model}"),
        "kind": "model_evaluation", "status": status, "title": "a report", "detail": d}))
    .unwrap()
}

impl Ws {
    fn new(models: &str, posture: &str) -> Ws {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        rt.spawn(async move {
            let app = Router::new().route("/v1/chat/completions", post(completions));
            axum::serve(tokio::net::TcpListener::from_std(l).unwrap(), app)
                .await
                .unwrap();
        });
        let ws = Ws {
            dir: tempfile::tempdir().unwrap(),
            port,
            rt,
        };
        assert_eq!(ws.run(&["init"]).0, 0);
        let items: String = (1..=200)
            .map(|i| format!("{{\"id\":\"{i}\",\"input\":\"number {i}\",\"expected\":\"{i}\"}}\n"))
            .collect();
        fs::write(ws.path("d.jsonl"), items).unwrap();
        ws.configure(models, posture);
        ws
    }

    fn path(&self, p: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(p)
    }

    /// Writes intelos.toml and approves it.
    fn configure(&self, models: &str, posture: &str) {
        let port = self.port;
        let text = format!(
            "{posture}\n[[providers]]\nname = \"gpu\"\nbase_url = \"http://127.0.0.1:{port}/v1\"\nlocation = \"owned\"\n\n\
             {models}\n[[tasks]]\nname = \"t\"\ndataset = \"d.jsonl\"\nmetric = \"exact_match\"\nmin_score = 0.5\nmin_samples = 50\n"
        );
        fs::write(self.path("intelos.toml"), text).unwrap();
        self.ok(&["policy", "approve", "--by", "test"]);
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_intelos"));
        c.args(args).current_dir(self.dir.path());
        c.env("INTELOS_CODEPROOF", self.path("codeproof.sh"));
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        finish(self.command(args).spawn().unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, text) = self.run(args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }

    fn eval(&self, model: &str) {
        self.ok(&["eval", "--task", "t", "--model", model]);
    }

    fn deploy(&self, model: &str) -> (i32, String) {
        self.run(&["deploy", "x", "--model", model, "--task", "t"])
    }

    fn ledger(&self) -> Ledger {
        Ledger::open(&self.path(".intelos/ledger.db")).unwrap()
    }

    /// Records an envelope as `intelos ingest envelope` does, at a chosen time.
    fn record(&self, raw: &[u8], at: SystemTime) -> i64 {
        let e: Envelope = serde_json::from_slice(raw).unwrap();
        let at = humantime::format_rfc3339_seconds(at).to_string();
        let a = self.ledger().append_at(e.into_record(raw).unwrap(), &at);
        a.unwrap().record.seq
    }

    fn current(&self) -> Value {
        let all: Value =
            serde_json::from_str(&self.ok(&["deployments", "--format", "json"])).unwrap();
        all["current"]["x"].clone()
    }

    fn serve(&self) -> Gateway {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let mut c = self.command(&["serve", "--listen", &format!("127.0.0.1:{port}")]);
        let child = c
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let g = Gateway(child, port);
        for _ in 0..200 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return g;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the gateway did not start");
    }

    fn ask(&self, g: &Gateway) -> u16 {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", g.1);
        let body = json!({"model": "x", "messages": [{"role": "user", "content": "number 7"}]});
        self.rt.block_on(async {
            let c = reqwest::Client::builder().no_proxy().build().unwrap();
            let r = c.post(url).json(&body).send().await.unwrap();
            r.status().as_u16()
        })
    }

    /// Status and body of /healthz.
    fn health(&self, g: &Gateway) -> (u16, String) {
        let url = format!("http://127.0.0.1:{}/healthz", g.1);
        self.rt.block_on(async {
            let c = reqwest::Client::builder().no_proxy().build().unwrap();
            let r = c.get(url).send().await.unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        })
    }

    fn inferences(&self) -> i64 {
        let sql = "SELECT count(*) FROM records WHERE kind = 'inference'";
        let l = self.ledger();
        let n = l.raw_connection().query_row(sql, [], |r| r.get(0));
        n.unwrap()
    }
}

fn finish(c: Child) -> (i32, String) {
    let o = c.wait_with_output().unwrap();
    let text =
        String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (o.status.code().unwrap_or(-1), text)
}

fn weights(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

fn in_future(seconds: u64) -> SystemTime {
    SystemTime::now() + Duration::from_secs(seconds)
}

/// A pipe in the place of a bound file. Whoever checks that file waits until the
/// content is written, so a test can act between a check and what follows it.
struct Paused {
    pipe: PathBuf,
    done: Arc<AtomicBool>,
}

impl Paused {
    const CONTENT: &'static str = "bound";

    fn new(ws: &Ws) -> Paused {
        let pipe = ws.path("bound");
        assert!(Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success());
        Paused {
            pipe,
            done: Arc::default(),
        }
    }

    fn binds(&self) -> Value {
        json!({"binds": {"files": {self.pipe.to_str().unwrap(): weights(Self::CONTENT)}}})
    }

    /// Opens the pipe if somebody is waiting to read it.
    fn reader(pipe: &Path) -> Option<fs::File> {
        let nonblock = if cfg!(target_os = "linux") {
            0o4000
        } else {
            0x4
        };
        fs::OpenOptions::new()
            .write(true)
            .custom_flags(nonblock)
            .open(pipe)
            .ok()
    }

    /// Runs `c`; calls `between` while it waits for the bound file; lets it go on.
    fn run(&self, mut c: Command, between: impl FnOnce()) -> (i32, String) {
        let child = c.spawn().unwrap();
        let start = Instant::now();
        let mut first = loop {
            if let Some(f) = Self::reader(&self.pipe) {
                break f;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the bound file is never read"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        between();
        first.write_all(Self::CONTENT.as_bytes()).unwrap();
        drop(first);
        // A repaired program may check again: serve every later read.
        let (pipe, done) = (self.pipe.clone(), self.done.clone());
        let feeder = std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
                if let Some(mut f) = Self::reader(&pipe) {
                    let _ = f.write_all(Self::CONTENT.as_bytes());
                }
            }
        });
        let out = finish(child);
        self.done.store(true, Ordering::SeqCst);
        feeder.join().unwrap();
        out
    }
}

const WARNING: &str =
    r#"[{"severity":"warning","title":"loss spike","detector":"spike","id":"1"}]"#;

/// A workspace where x served `ft`, made by a training run, and now serves `base`.
fn fine_tuned() -> Ws {
    fine_tuned_with("[]", &[])
}

fn fine_tuned_with(findings: &str, waive: &[&str]) -> Ws {
    let ws = Ws::new(&ft(&weights("v1")), "");
    let item = "{\"id\":\"a1\",\"input\":\"other 900\",\"expected\":\"900\"}\n";
    fs::write(ws.path("train.jsonl"), item).unwrap();
    let script = r#"mkdir -p $INTELOS_OUT/ns/r; printf v1 > $INTELOS_OUT/w
echo '{"format_version":1,"name":"l","created":"2026-12-08T10:00:00","steps":1,"status":"ok","error":null}' > $INTELOS_OUT/ns/r/meta.json
cat findings.json > $INTELOS_OUT/ns/r/findings.json
echo "{\"weights\":\"$INTELOS_OUT/w\",\"neuralsurgeon_run\":\"$INTELOS_OUT/ns/r\"}" > $INTELOS_OUT/manifest.json
exit $(cat code)
"#;
    fs::write(ws.path("train.sh"), script).unwrap();
    fs::write(ws.path("findings.json"), findings).unwrap();
    assert_eq!(train(&ws, 0) == 0, waive.is_empty());
    ws.eval("base");
    ws.eval("ft");
    ws.ok(&[&["deploy", "x", "--model", "ft", "--task", "t"], waive].concat());
    assert_eq!(ws.deploy("base").0, 0);
    ws
}

fn ft(sha: &str) -> String {
    let more = format!("base = \"base\"\nsha256 = \"{sha}\"");
    model("base", "good", "") + &model("ft", "good", &more)
}

fn train(ws: &Ws, exit: i32) -> i32 {
    fs::write(ws.path("code"), exit.to_string()).unwrap();
    let args = "train --task t --base base --as ft --data train.jsonl -- sh train.sh";
    ws.run(&args.split(' ').collect::<Vec<_>>()).0
}

#[test]
fn t1_rollback_refuses_weights_that_no_training_run_made() {
    let ws = fine_tuned();
    ws.configure(&ft(&weights("v2")), "");
    ws.eval("ft");
    assert_eq!(ws.deploy("ft").0, 1, "deploy refuses these weights");
    let (code, text) = ws.run(&["rollback", "x"]);
    assert_eq!(code, 1, "rollback must refuse them too: {text}");
    assert_eq!(ws.current()["model"], "base");
}

#[test]
fn t1_rollback_refuses_after_a_failed_training_run() {
    let ws = fine_tuned();
    std::thread::sleep(Duration::from_millis(1100)); // run names have seconds
    assert_ne!(train(&ws, 1), 0);
    assert_eq!(ws.deploy("ft").0, 1, "deploy refuses after a failed run");
    let (code, text) = ws.run(&["rollback", "x"]);
    assert_eq!(code, 1, "rollback must refuse too: {text}");
    assert_eq!(ws.current()["model"], "base");
}

#[test]
fn t2_a_gateway_that_cannot_read_its_ledger_stops_serving() {
    let ws = Ws::new(&model("a", "good", ""), "[posture]\nmax_age = \"8s\"\n");
    ws.eval("a");
    assert_eq!(ws.deploy("a").0, 0);
    let g = ws.serve();
    assert_eq!(ws.ask(&g), 200);
    ws.record(&evaluation("a", "fail", 1, json!({})), SystemTime::now());
    // From here every read of the records is an error.
    let hide = "ALTER TABLE records RENAME TO hidden";
    ws.ledger().raw_connection().execute_batch(hide).unwrap();
    let start = Instant::now();
    while ws.ask(&g) == 200 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "still serving after 30 s, with max_age 8s and a newer evaluation that failed"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[test]
fn t3_a_request_without_an_audit_record_does_not_go_unnoticed() {
    let ws = Ws::new(&model("a", "good", ""), "");
    ws.eval("a");
    assert_eq!(ws.deploy("a").0, 0);
    let g = ws.serve();
    assert_eq!(ws.ask(&g), 200);
    let healthy = ws.health(&g);
    let (before, l) = (ws.inferences(), ws.ledger());
    let full =
        "CREATE TRIGGER full BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'no space'); END";
    l.raw_connection().execute_batch(full).unwrap();
    let served = (0..3).filter(|_| ws.ask(&g) == 200).count() as i64;
    let sick = ws.health(&g);
    l.raw_connection()
        .execute_batch("DROP TRIGGER full")
        .unwrap();
    let later = i64::from(ws.ask(&g) == 200);
    // Any of these will do: refuse, record it later, or say so in /healthz.
    let recorded = ws.inferences() - before;
    assert!(
        served == 0 || recorded >= served + later || sick != healthy,
        "{served} requests were answered without a record, and /healthz says {sick:?}"
    );
}

fn codeproof_project(ws: &Ws, check: i32) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(ws.path("p/.codeproof")).unwrap();
    let report = json!({"schema_version": "0.8.0", "verdict": "pass", "proof_hash": "x",
        "project_name": "p", "requirements": []});
    fs::write(ws.path("p/.codeproof/report.json"), report.to_string()).unwrap();
    // Stands in for `codeproof check-proof`.
    let tool = ws.path("codeproof.sh");
    fs::write(&tool, format!("#!/bin/sh\nexit {check}\n")).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn t4_a_report_whose_proof_no_longer_checks_is_not_a_pass() {
    let ws = Ws::new(&model("a", "good", ""), "");
    codeproof_project(&ws, 0);
    ws.ok(&["ingest", "codeproof", "p"]);
    assert_eq!(ws.run(&["gate"]).0, 0);
    codeproof_project(&ws, 1);
    let (_, text) = ws.run(&["ingest", "codeproof", "p"]);
    assert_ne!(ws.run(&["gate"]).0, 0, "the gate still passes: {text}");
}

fn neuralsurgeon_run(ws: &Ws) {
    fs::create_dir_all(ws.path("r")).unwrap();
    let meta = json!({"format_version": 1, "name": "l", "created": "2026-12-08T10:00:00",
        "steps": 1, "status": "ok", "error": null});
    fs::write(ws.path("r/meta.json"), meta.to_string()).unwrap();
    let found = json!([{"severity": "warning", "title": "loss spike", "detector": "s", "id": "1"}]);
    fs::write(ws.path("r/findings.json"), found.to_string()).unwrap();
}

#[test]
fn t4_a_stricter_threshold_counts() {
    let ws = Ws::new(&model("a", "good", ""), "");
    neuralsurgeon_run(&ws);
    ws.ok(&["ingest", "neuralsurgeon", "r", "--fail-on", "error"]);
    let gate = ["gate", "-r", "neuralsurgeon"];
    assert_eq!(ws.run(&gate).0, 0);
    let (_, text) = ws.run(&["ingest", "neuralsurgeon", "r", "--fail-on", "warning"]);
    assert_ne!(ws.run(&gate).0, 0, "the gate still passes: {text}");
}

#[test]
fn t5_a_deployment_is_not_recorded_after_a_failing_evaluation() {
    let ws = Ws::new(&model("a", "good", ""), "");
    let paused = Paused::new(&ws);
    ws.record(
        &evaluation("a", "pass", 1, paused.binds()),
        SystemTime::now(),
    );
    let deploy = ws.command(&["deploy", "x", "--model", "a", "--task", "t"]);
    let (code, text) = paused.run(deploy, || {
        ws.record(&evaluation("a", "fail", 2, json!({})), SystemTime::now());
    });
    assert_eq!(
        code, 1,
        "recorded although the newest evaluation failed: {text}"
    );
    assert!(ws.current().is_null());
}

#[test]
fn t6_a_rollback_knows_which_deployment_it_replaces() {
    let models = model("a", "good", "") + &model("b", "good", "") + &model("c", "good", "");
    let ws = Ws::new(&models, "");
    for m in ["a", "b", "c"] {
        ws.eval(m);
        assert_eq!(ws.deploy(m).0, 0);
    }
    // x: a, b, c. The rollback goes to b, whose evidence is now a paused file.
    let paused = Paused::new(&ws);
    ws.record(
        &evaluation("b", "pass", 1, paused.binds()),
        SystemTime::now(),
    );
    let (code, text) = paused.run(ws.command(&["rollback", "x"]), || {
        // Meanwhile another program deploys a.
        let r = intelligenceos::control::deployment_record("x", "a", Some("t"), json!({}));
        ws.ledger().append(r).unwrap();
    });
    let log: Value = serde_json::from_str(&ws.ok(&["log", "--format", "json"])).unwrap();
    let mut d: Vec<&Value> = log
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "deployment")
        .collect();
    d.sort_by_key(|r| -r["seq"].as_i64().unwrap());
    // Refusing is right, and so is a record that names the deployment it replaced.
    assert!(
        code == 1 || d[0]["detail"]["previous"]["seq"] == d[1]["seq"],
        "undid deployment #{} without a word: {text} {}",
        d[1]["seq"],
        d[0]["detail"]["previous"]
    );
}

#[test]
fn t7_evidence_from_the_future_is_not_fresh() {
    let ws = Ws::new(&model("a", "good", ""), "[posture]\nmax_age = \"1h\"\n");
    ws.record(&evaluation("a", "pass", 1, json!({})), in_future(30 * DAY));
    assert_eq!(
        ws.run(&["gate"]).0,
        3,
        "recorded 30 days from now, max_age 1h"
    );
    assert_eq!(ws.deploy("a").0, 1);
}

#[test]
fn t8_an_evaluation_of_a_part_of_the_data_does_not_deploy() {
    let ws = Ws::new(&model("a", "good", ""), "");
    ws.run(&["eval", "--task", "t", "--model", "a", "--limit", "60"]);
    let (code, text) = ws.deploy("a");
    assert_eq!(code, 1, "60 of 200 items: {text}");
}

#[test]
fn t9_promote_needs_an_evaluation_of_the_weights_in_use() {
    let set = |upstream: &str, sha: &str| {
        let pin = format!("sha256 = \"{}\"", weights(sha));
        model("a", upstream, &pin) + &model("b", "good", "")
    };
    let ws = Ws::new(&set("sloppy", "old"), "");
    ws.eval("a");
    assert_eq!(ws.deploy("a").0, 0);
    // New weights, as good as the candidate; nobody evaluated them.
    ws.configure(&set("good", "new"), "");
    ws.eval("b");
    let (code, text) = ws.run(&["promote", "x", "--candidate", "b", "--task", "t"]);
    assert_eq!(
        code, 1,
        "compared with an evaluation of other weights: {text}"
    );
    assert_eq!(ws.current()["model"], "a");
}

/// A repository with one commit, and evidence bound to it.
fn bound_to_a_commit(ws: &Ws) -> PathBuf {
    let repo = ws.path("repo");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        let mut c = Command::new("git");
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]);
        let o = c.arg("-C").arg(&repo).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}");
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let binds = json!({"binds": {"git": {"repo": repo, "commit": commit}}});
    ws.record(&evaluation("a", "pass", 1, binds), SystemTime::now());
    repo
}

#[test]
fn t10_a_commit_that_cannot_be_read_is_not_unchanged() {
    let ws = Ws::new(&model("a", "good", ""), "");
    let repo = bound_to_a_commit(&ws);
    assert_eq!(ws.run(&["gate"]).0, 0);
    fs::remove_dir_all(repo.join(".git")).unwrap();
    assert_eq!(
        ws.run(&["gate"]).0,
        3,
        "the folder is there, its commit is not"
    );
}

#[test]
fn t10_binds_of_a_wrong_shape_are_not_passed_over() {
    let ws = Ws::new(&model("a", "good", ""), "");
    let binds = json!({"binds": {"files": ["/some/file"]}});
    ws.record(&evaluation("a", "pass", 1, binds), SystemTime::now());
    assert_eq!(
        ws.run(&["gate"]).0,
        3,
        "`files` must be an object of path and digest"
    );
}

// What must stay as it is. These pass before the repair too.

#[test]
fn guard_a_rollback_to_a_trained_model_still_works() {
    let ws = fine_tuned();
    ws.ok(&["rollback", "x"]);
    assert_eq!(ws.current()["model"], "ft");
}

#[test]
fn guard_a_rollback_keeps_a_waiver_for_the_same_training_run() {
    let waive = "--waive spike --reason known --waived-by test";
    let ws = fine_tuned_with(WARNING, &waive.split(' ').collect::<Vec<_>>());
    ws.ok(&["rollback", "x"]);
    assert_eq!(ws.current()["model"], "ft");
}

#[test]
fn guard_the_same_report_with_the_same_result_is_recorded_once() {
    let ws = Ws::new(&model("a", "good", ""), "");
    codeproof_project(&ws, 0);
    neuralsurgeon_run(&ws);
    for _ in 0..2 {
        ws.ok(&["ingest", "codeproof", "p"]);
        ws.ok(&["ingest", "neuralsurgeon", "r", "--fail-on", "error"]);
    }
    // The approval of the policy, and one of each.
    assert_eq!(ws.ledger().count().unwrap(), 3);
}

#[test]
fn guard_a_clock_that_is_a_little_ahead_does_no_harm() {
    let ws = Ws::new(&model("a", "good", ""), "[posture]\nmax_age = \"1h\"\n");
    ws.record(&evaluation("a", "pass", 1, json!({})), in_future(2));
    assert_eq!(ws.run(&["gate"]).0, 0);
}

#[test]
fn guard_a_repository_that_is_not_on_this_machine_is_ignored() {
    let ws = Ws::new(&model("a", "good", ""), "");
    let repo = bound_to_a_commit(&ws);
    fs::remove_dir_all(repo).unwrap();
    assert_eq!(ws.run(&["gate"]).0, 0);
}
