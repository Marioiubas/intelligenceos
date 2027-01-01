//! More on decisions from the ledger, beside `evidence_decisions.rs`: what the
//! gateway writes before it sends a request, what it says while it refuses,
//! naming the deployment to undo, waivers after a new training run, and
//! evaluations of a part of the data that were recorded as a pass.

#![cfg(unix)]

use std::fs;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::routing::post;
use axum::{Json, Router};
use intelligenceos::evidence::{sha256_hex, Envelope, Record};
use intelligenceos::ledger::{Ledger, Query};
use serde_json::{json, Value};

struct Ws {
    dir: tempfile::TempDir,
    rt: tokio::runtime::Runtime,
    /// Requests that reached the model server.
    sent: Arc<AtomicUsize>,
}

struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const TOKEN: &str = "0123456789abcdef0123";

impl Ws {
    fn new(models: &[&str]) -> Ws {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let sent = Arc::new(AtomicUsize::new(0));
        let n = sent.clone();
        rt.spawn(async move {
            let answer = move || {
                n.fetch_add(1, Ordering::SeqCst);
                async { Json(json!({"choices": [{"message": {"content": "7"}}], "usage": {}})) }
            };
            let app = Router::new().route("/v1/chat/completions", post(answer));
            let l = tokio::net::TcpListener::from_std(l).unwrap();
            axum::serve(l, app).await.unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let ws = Ws { dir, rt, sent };
        ws.ok(&["init"]);
        let mut cfg = format!(
            "[[providers]]\nname = \"gpu\"\nbase_url = \"http://127.0.0.1:{port}/v1\"\nlocation = \"owned\"\n\
             [[tasks]]\nname = \"t\"\ndataset = \"d.jsonl\"\nmetric = \"exact_match\"\nmin_score = 0.5\nmin_samples = 1\n"
        );
        for m in models {
            cfg += &format!("[[models]]\nname = \"{m}\"\nprovider = \"gpu\"\nupstream = \"{m}\"\n");
            if *m == "ft" {
                cfg += &format!("base = \"a\"\nsha256 = \"{}\"\n", sha256_hex(b"v1"));
            }
        }
        fs::write(ws.dir.path().join("intelos.toml"), cfg).unwrap();
        let item = "{\"id\":\"1\",\"input\":\"number 7\",\"expected\":\"7\"}\n";
        fs::write(ws.dir.path().join("d.jsonl"), item).unwrap();
        ws.ok(&["policy", "approve", "--by", "test"]);
        ws
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_intelos"));
        c.args(args).current_dir(self.dir.path());
        c.env_remove("INTELOS_WORKSPACE").stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let o = self.command(args).output().unwrap();
        let text =
            String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        (o.status.code().unwrap_or(-1), text)
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, text) = self.run(args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }

    fn ledger(&self) -> Ledger {
        Ledger::open(&self.dir.path().join(".intelos/ledger.db")).unwrap()
    }

    /// Records an envelope; `n` makes it differ from others.
    fn record(&self, subject: &str, kind: &str, status: &str, n: u32, mut detail: Value) -> i64 {
        detail["run"] = json!(n);
        let raw = json!({"source": "intelos", "subject": subject, "kind": kind,
            "status": status, "title": "a record", "detail": detail})
        .to_string();
        let e: Envelope = serde_json::from_str(&raw).unwrap();
        let r = e.into_record(raw.as_bytes()).unwrap();
        self.ledger().append(r).unwrap().record.seq
    }

    fn pass(&self, model: &str) {
        let detail = json!({"model": {"sha256": sha256_hex(b"v1")}});
        self.record(&format!("t/{model}"), "model_evaluation", "pass", 1, detail);
    }

    fn deploy(&self, model: &str) {
        self.ok(&["deploy", "x", "--model", model, "--task", "t"]);
    }

    fn of_kind(&self, kind: &str) -> Vec<Record> {
        let q = Query {
            kind: Some(kind.into()),
            ..Default::default()
        };
        self.ledger().query(&q).unwrap()
    }

    fn sql(&self, sql: &str) {
        // Not through `Ledger::open`, which would create a missing table.
        let db = self.dir.path().join(".intelos/ledger.db");
        let c = rusqlite::Connection::open(db).unwrap();
        c.busy_timeout(Duration::from_secs(5)).unwrap();
        c.execute_batch(sql).unwrap();
    }

    fn start(&self, command: &str) -> Server {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let mut c = self.command(&[command, "--listen", &format!("127.0.0.1:{port}")]);
        c.env("INTELOS_API_TOKEN", TOKEN);
        c.stdout(Stdio::null()).stderr(Stdio::null());
        let s = Server(c.spawn().unwrap(), port);
        for _ in 0..200 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return s;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("intelos {command} did not start");
    }

    fn http(&self, s: &Server, path: &str, body: Option<Value>) -> (u16, Value) {
        let url = format!("http://127.0.0.1:{}{path}", s.1);
        self.rt.block_on(async {
            let c = reqwest::Client::builder().no_proxy().build().unwrap();
            let r = match body {
                Some(b) => c.post(url).bearer_auth(TOKEN).json(&b),
                None => c.get(url),
            };
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.json().await.unwrap())
        })
    }

    fn ask(&self, s: &Server) -> (u16, Value) {
        let body = json!({"model": "x", "messages": [{"role": "user", "content": "number 7"}]});
        self.http(s, "/v1/chat/completions", Some(body))
    }
}

#[test]
fn the_decision_is_recorded_before_the_request_is_sent() {
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    ws.deploy("a");
    let g = ws.start("serve");
    assert_eq!(ws.ask(&g).0, 200);
    let (decided, done) = (ws.of_kind("routing_decision"), ws.of_kind("inference"));
    assert_eq!((decided.len(), done.len()), (1, 1));
    assert!(decided[0].seq < done[0].seq);
    let id = |r: &Record| r.record.detail["request_id"].clone();
    assert_eq!(id(&decided[0]), id(&done[0]));
    let all = serde_json::to_string(&(&decided, &done)).unwrap();
    assert!(!all.contains("number 7"), "no content: {all}");
    let o = &done[0].record.detail;
    assert_eq!(o["upstream_status"], 200);
    assert!(o["latency_ms"].is_u64() && o.get("completion_tokens").is_some());
    // One request, although it has two records.
    let usage: Value = serde_json::from_str(&ws.ok(&["usage", "--format", "json"])).unwrap();
    assert_eq!(
        (&usage["requests"], &usage["without_outcome"]),
        (&json!(1), &json!(0))
    );
}

#[test]
fn nothing_is_sent_that_cannot_be_recorded() {
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    ws.deploy("a");
    let g = ws.start("serve");
    assert_eq!(ws.http(&g, "/healthz", None).1["status"], "ok");
    ws.sql(
        "CREATE TRIGGER full BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    let (code, v) = ws.ask(&g);
    assert_eq!(
        (code, &v["error"]["type"]),
        (503, &json!("audit_unavailable"))
    );
    assert_eq!(ws.sent.load(Ordering::SeqCst), 0, "the model was asked");
    let h = ws.http(&g, "/healthz", None).1;
    assert_eq!(h["status"], "degraded", "{h}");
    assert_eq!(h["ledger"]["write"], "failing");
    let unwritten = json!({"decisions": 1, "refusals": 0, "outcomes": 0});
    assert_eq!(h["ledger"]["unwritten"], unwritten);
    // It serves again as soon as the ledger can be written.
    ws.sql("DROP TRIGGER full");
    assert_eq!(ws.ask(&g).0, 200);
    let h = ws.http(&g, "/healthz", None).1;
    assert_eq!(
        (&h["status"], &h["ledger"]["write"]),
        (&json!("ok"), &json!("ok"))
    );
    assert_eq!(h["ledger"]["unwritten"], unwritten, "the count stays");
}

#[test]
fn an_answer_whose_outcome_cannot_be_recorded_is_returned_and_shows_as_a_gap() {
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    ws.deploy("a");
    let g = ws.start("serve");
    assert_eq!(ws.ask(&g).0, 200);
    ws.sql(
        "CREATE TRIGGER full BEFORE INSERT ON records WHEN NEW.kind = 'inference'
         BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    let (code, v) = ws.ask(&g);
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["choices"][0]["message"]["content"], "7");
    let streamed = json!({"model": "x", "stream": true,
        "messages": [{"role": "user", "content": "number 7"}]});
    assert_eq!(
        ws.http(&g, "/v1/chat/completions", Some(streamed)).0,
        200,
        "a stream too"
    );
    assert_eq!(ws.sent.load(Ordering::SeqCst), 3);
    let h = ws.http(&g, "/healthz", None).1;
    assert_eq!(h["status"], "degraded");
    let unwritten = json!({"decisions": 0, "refusals": 0, "outcomes": 2});
    assert_eq!(h["ledger"]["unwritten"], unwritten);
    // Three requests with four records: each counts once.
    let usage: Value = serde_json::from_str(&ws.ok(&["usage", "--format", "json"])).unwrap();
    assert_eq!(usage["requests"], 3);
    assert_eq!(usage["without_outcome"], 2);
    assert_eq!(
        usage["by_decision"],
        json!({"routed": 1, "outcome_unknown": 2})
    );
    assert_eq!(usage["by_day"][0]["requests"], 3);
    let text = ws.ok(&["usage"]);
    assert!(text.contains("GAP        2 request(s)"), "{text}");
}

#[test]
fn a_refusal_stays_a_refusal_when_it_cannot_be_recorded() {
    let ws = Ws::new(&["a", "b"]);
    ws.pass("a");
    let g = ws.start("serve");
    ws.sql(
        "CREATE TRIGGER full BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    // Nobody evaluated b.
    let body = json!({"model": "b", "intelos": {"task": "t"},
        "messages": [{"role": "user", "content": "number 7"}]});
    let (code, v) = ws.http(&g, "/v1/chat/completions", Some(body));
    assert_eq!((code, &v["error"]["type"]), (403, &json!("policy_denied")));
    assert_eq!(ws.sent.load(Ordering::SeqCst), 0);
    let h = ws.http(&g, "/healthz", None).1;
    assert_eq!(h["status"], "degraded");
    let unwritten = json!({"decisions": 0, "refusals": 1, "outcomes": 0});
    assert_eq!(h["ledger"]["unwritten"], unwritten);
}

#[test]
fn a_gateway_that_could_not_read_serves_again_when_it_can() {
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    ws.deploy("a");
    let g = ws.start("serve");
    ws.sql("ALTER TABLE records RENAME TO hidden");
    // Three refreshes of five seconds each.
    std::thread::sleep(Duration::from_secs(16));
    let (code, v) = ws.ask(&g);
    assert_eq!(
        (code, &v["error"]["type"]),
        (503, &json!("evidence_unavailable"))
    );
    let explain = ws.http(&g, "/v1/route", Some(json!({"model": "x"})));
    assert_eq!(explain.0, 503);
    let h = ws.http(&g, "/healthz", None).1;
    assert_eq!(
        (&h["status"], &h["ledger"]["read"]),
        (&json!("degraded"), &json!("failing"))
    );
    ws.sql("ALTER TABLE hidden RENAME TO records");
    assert_eq!(ws.ask(&g).0, 200);
    assert_eq!(ws.http(&g, "/healthz", None).1["status"], "ok");
}

#[test]
fn a_rollback_can_name_the_deployment_to_undo() {
    let ws = Ws::new(&["a", "b"]);
    for m in ["a", "b"] {
        ws.pass(m);
        ws.deploy(m);
    }
    let seq = ws.of_kind("deployment")[0].seq;
    let api = ws.start("api");
    let path = "/api/v1/deployments/x/rollback";
    for wrong in [
        json!({"undo": "4"}),
        json!({"undo": 1.5}),
        json!({"undo": null}),
        json!({"Undo": seq}),
        json!({"undo": seq, "x": 1}),
        json!([]),
    ] {
        assert_eq!(ws.http(&api, path, Some(wrong.clone())).0, 400, "{wrong}");
    }
    // Two people want to undo the same deployment. The second changes nothing.
    let (code, v) = ws.http(&api, path, Some(json!({"undo": seq})));
    assert_eq!(code, 201, "{v}");
    let (code, v) = ws.http(&api, path, Some(json!({"undo": seq})));
    assert_eq!((code, &v["error"]["type"]), (409, &json!("refused")), "{v}");
    let (code, text) = ws.run(&["rollback", "x", "--undo", &seq.to_string()]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(ws.of_kind("deployment").len(), 3);
    // Without a number it is the one in force, as before.
    ws.ok(&["rollback", "x"]);
    assert_eq!(ws.of_kind("deployment")[0].record.detail["model"], "b");
}

#[test]
fn a_waiver_is_only_repeated_for_the_same_training_run() {
    let ws = Ws::new(&["a", "ft"]);
    ws.pass("a");
    ws.pass("ft");
    let run = |n: u32| {
        let found = json!({"run_status": "ok", "findings": [{"severity": "warning", "detector": "spike",
            "title": "loss spike", "id": "1"}]});
        let ns = ws.record("runs/r", "training_run", "fail", n, found);
        let detail = json!({"exit_code": 0, "problems": [], "weights_sha256": sha256_hex(b"v1"),
            "neuralsurgeon": {"seq": ns, "status": "fail"}});
        ws.record("t/ft", "training_run", "fail", n, detail)
    };
    let first = run(1);
    let waived = "deploy x --model ft --task t --waive spike --reason known --waived-by test";
    ws.ok(&waived.split(' ').collect::<Vec<_>>());
    ws.deploy("a");
    // Back to ft, on to a, and back again: the rollback keeps the waiver too.
    for _ in 0..3 {
        ws.ok(&["rollback", "x"]);
    }
    let d = &ws.of_kind("deployment")[0].record.detail;
    assert_eq!(d["model"], "ft");
    assert_eq!(d["training"]["seq"], first);
    assert_eq!(d["training"]["waived"]["by"], "test");
    ws.deploy("a");
    // A later run has the same warning. Nobody has accepted that one.
    run(2);
    let (code, text) = ws.run(&["rollback", "x"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("not rolling x back to ft"), "{text}");
    assert_eq!(ws.of_kind("deployment")[0].record.detail["model"], "a");
}

#[test]
fn a_recorded_pass_over_a_part_of_the_data_does_not_count() {
    // As an earlier version of `intelos eval --limit` recorded it.
    let ws = Ws::new(&["a"]);
    let part = json!({"result": {"n": 60}, "dataset": {"n": 200}});
    ws.record("t/a", "model_evaluation", "pass", 1, part);
    let (code, text) = ws.run(&["deploy", "x", "--model", "a", "--task", "t"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("60 of 200 items"), "{text}");
    let whole = json!({"result": {"n": 200}, "dataset": {"n": 200}});
    ws.record("t/a", "model_evaluation", "pass", 2, whole);
    ws.deploy("a");
}

/// A project with a passing CodeProof report, and a `codeproof` whose
/// check-proof ends with `exit`.
fn ingest_checked_report(ws: &Ws, exit: i32) {
    use std::os::unix::fs::PermissionsExt;
    let root = ws.dir.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("p/.codeproof")).unwrap();
    let report = json!({"schema_version": "0.8.0", "verdict": "pass", "proof_hash": "x",
        "project_name": "p", "requirements": []});
    fs::write(root.join("p/.codeproof/report.json"), report.to_string()).unwrap();
    // The exit code is read from a file: rewriting a script that another
    // process still holds open would fail.
    fs::write(root.join("exit"), exit.to_string()).unwrap();
    let tool = root.join("codeproof.sh");
    if !tool.exists() {
        let script = format!("#!/bin/sh\nexit $(cat '{}')\n", root.join("exit").display());
        fs::write(&tool, script).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut c = ws.command(&["ingest", "codeproof", "p"]);
    let o = c.env("INTELOS_CODEPROOF", &tool).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn a_check_that_fails_again_counts_again() {
    let ws = Ws::new(&["a"]);
    let gate = || ws.run(&["gate", "-r", "codeproof"]).0;
    ingest_checked_report(&ws, 1);
    assert_ne!(gate(), 0);
    ingest_checked_report(&ws, 0);
    assert_eq!(gate(), 0);
    // The report is the same as at first. The check is not: it ran just now.
    ingest_checked_report(&ws, 1);
    assert_ne!(gate(), 0, "the newest check failed, the gate passes");
    // And a check that passes again counts again too.
    ingest_checked_report(&ws, 0);
    assert_eq!(gate(), 0, "the newest check passed, the gate does not");
}

#[test]
fn a_threshold_that_was_used_before_counts_again() {
    let ws = Ws::new(&["a"]);
    let run = ws.dir.path().join("r");
    fs::create_dir_all(&run).unwrap();
    let meta = json!({"format_version": 1, "name": "l", "created": "2026-12-08T10:00:00",
        "steps": 1, "status": "ok", "error": null});
    fs::write(run.join("meta.json"), meta.to_string()).unwrap();
    let found = json!([{"severity": "warning", "title": "loss spike", "detector": "s", "id": "1"}]);
    fs::write(run.join("findings.json"), found.to_string()).unwrap();
    let ingest = |on: &str| ws.ok(&["ingest", "neuralsurgeon", "r", "--fail-on", on]);
    let gate = || ws.run(&["gate", "-r", "neuralsurgeon"]).0;
    ingest("warning");
    assert_ne!(gate(), 0);
    ingest("error");
    assert_eq!(gate(), 0);
    ingest("warning");
    assert_ne!(gate(), 0, "the newest reading failed, the gate passes");
}

#[test]
fn guard_the_same_check_with_the_same_result_is_recorded_once() {
    let ws = Ws::new(&["a"]);
    for (exit, records) in [(0, 1), (0, 1), (1, 2), (1, 2), (1, 2)] {
        ingest_checked_report(&ws, exit);
        assert_eq!(ws.of_kind("verification").len(), records, "exit {exit}");
    }
}

#[test]
fn a_gateway_that_cannot_write_its_log_still_answers() {
    use std::io::{BufRead, BufReader};
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    ws.deploy("a");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let mut c = ws.command(&["serve", "--listen", &format!("127.0.0.1:{port}")]);
    c.stdout(Stdio::null()).stderr(Stdio::piped());
    let mut g = Server(c.spawn().unwrap(), port);
    // Read the first line, then close the log: every later line fails, as on
    // a full disk.
    let mut log = BufReader::new(g.0.stderr.take().unwrap());
    log.read_line(&mut String::new()).unwrap();
    for _ in 0..200 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(log);
    // Without panicking on a connection that is closed without an answer.
    let ask = || {
        let body = json!({"model": "x", "messages": [{"role": "user", "content": "number 7"}]});
        ws.rt.block_on(async {
            let c = reqwest::Client::builder().no_proxy().build().unwrap();
            let url = format!("http://127.0.0.1:{port}/v1/chat/completions");
            let r = c.post(url).json(&body).send().await;
            r.map(|r| r.status().as_u16()).unwrap_or(0)
        })
    };
    ws.sql(
        "CREATE TRIGGER full BEFORE INSERT ON records WHEN NEW.kind = 'inference'
         BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    assert_eq!(ask(), 200, "the model answered, the client gets nothing");
    ws.sql(
        "DROP TRIGGER full; CREATE TRIGGER full BEFORE INSERT ON records
         BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    assert_eq!(ask(), 503);
}

#[test]
fn a_folder_with_runs_of_one_name_is_recorded_once() {
    let ws = Ws::new(&["a"]);
    for (dir, status) in [("1", "error"), ("2", "ok")] {
        let run = ws.dir.path().join("runs").join(dir);
        fs::create_dir_all(&run).unwrap();
        let meta = json!({"format_version": 1, "name": "l", "steps": 1, "status": status,
            "created": format!("2026-12-0{dir}T10:00:00")});
        fs::write(run.join("meta.json"), meta.to_string()).unwrap();
        fs::write(run.join("findings.json"), "[]").unwrap();
    }
    for _ in 0..3 {
        ws.ok(&["ingest", "neuralsurgeon", "runs"]);
        assert_eq!(ws.of_kind("training_run").len(), 2);
        assert_eq!(ws.run(&["gate", "-r", "neuralsurgeon"]).0, 0);
    }
}

#[test]
fn a_sandbox_audit_chain_that_fails_again_counts_again() {
    use std::os::unix::fs::PermissionsExt;
    let ws = Ws::new(&["a"]);
    let root = ws.dir.path().canonicalize().unwrap();
    let host = json!({"version": "broker.exec/v1", "os": "linux", "arch": "x86_64",
        "layers": [{"name": "ns", "required": true, "ok": true}], "limits": {}});
    fs::write(root.join("host"), host.to_string()).unwrap();
    let broker = root.join("broker.sh");
    let dir = root.display();
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = capabilities ]; then cat '{dir}/host'; else cat '{dir}/audit'; fi\n"
    );
    fs::write(&broker, script).unwrap();
    fs::set_permissions(&broker, fs::Permissions::from_mode(0o755)).unwrap();
    // Two sessions of one task: (verified, session records, gate passes).
    for (verified, records, pass) in [
        (false, 2, false),
        (true, 4, true),
        (true, 4, true),
        (false, 6, false),
        (false, 6, false),
        (true, 8, true),
    ] {
        let session = |id: &str| {
            json!({"session_id": id, "kind": "exec", "task": "t",
                "execution": {"state": "succeeded"}, "decisions": {"allowed": 1, "denied": 0}})
        };
        let audit = json!({"version": "broker.evidence/v1", "audit": {"verified": verified},
            "sessions": [session("s2"), session("s1")]});
        fs::write(root.join("audit"), audit.to_string()).unwrap();
        let mut c = ws.command(&["sandbox"]);
        let o = c.env("INTELOS_BROKER", &broker).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(ws.of_kind("sandbox_session").len(), records);
        assert_eq!(ws.run(&["gate", "-r", "sandbox"]).0 == 0, pass);
    }
}

#[test]
fn a_control_api_that_cannot_write_its_log_still_answers() {
    use std::io::{BufRead, BufReader};
    let ws = Ws::new(&["a"]);
    ws.pass("a");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let token = "0123456789abcdef-test";
    let mut c = ws.command(&["api", "--listen", &format!("127.0.0.1:{port}")]);
    c.env("INTELOS_API_TOKEN", token)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut api = Server(c.spawn().unwrap(), port);
    // The first line comes when the port is bound. Then the log is closed.
    let mut log = BufReader::new(api.0.stderr.take().unwrap());
    log.read_line(&mut String::new()).unwrap();
    drop(log);
    ws.sql(
        "CREATE TRIGGER full BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'no space'); END",
    );
    let status = ws.rt.block_on(async {
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let r = c
            .post(format!("http://127.0.0.1:{port}/api/v1/deployments"))
            .bearer_auth(token)
            .json(&json!({"alias": "x", "model": "a", "task": "t"}))
            .send()
            .await;
        r.map(|r| r.status().as_u16()).unwrap_or(0)
    });
    assert_eq!(status, 500);
}

/// A workspace where x serves `a`, which answers none of ten items, and where
/// `ft` answers them all: a fine-tune with a training run and a weights file.
fn with_weights_on_disk() -> Ws {
    let ws = Ws::new(&["a", "ft"]);
    let items =
        (0..10).map(|i| format!("{{\"id\":\"{i}\",\"input\":\"{i}\",\"expected\":\"{i}\"}}\n"));
    fs::write(ws.dir.path().join("d.jsonl"), items.collect::<String>()).unwrap();
    fs::write(ws.dir.path().join("ft.gguf"), "v1").unwrap();
    let toml = ws.dir.path().join("intelos.toml");
    let cfg = fs::read_to_string(&toml).unwrap();
    let with = cfg.replace("base = \"a\"\n", "base = \"a\"\nweights = \"ft.gguf\"\n");
    fs::write(&toml, with).unwrap();
    ws.ok(&["policy", "approve", "--by", "test"]);
    let made = json!({"exit_code": 0, "problems": [], "weights_sha256": sha256_hex(b"v1")});
    ws.record("t/ft", "training_run", "pass", 1, made);
    for (model, failed) in [("a", 10), ("ft", 0)] {
        let failed: Vec<String> = (0..failed).map(|i| i.to_string()).collect();
        let d = json!({"model": {"sha256": sha256_hex(b"v1")}, "dataset": {"n": 10},
            "result": {"n": 10, "failed_ids": failed}});
        ws.record(&format!("t/{model}"), "model_evaluation", "pass", 1, d);
    }
    ws.deploy("a");
    ws
}

/// A promotion and a rollback check the training run and the weights file, as
/// a deployment does, and record both.
#[test]
fn a_promotion_and_a_rollback_check_the_training_and_the_weights_file() {
    let ws = with_weights_on_disk();
    let file = ws.dir.path().join("ft.gguf");
    let newest = || ws.of_kind("deployment")[0].record.detail.clone();
    let promote: &[&str] = &["promote", "x", "--candidate", "ft", "--task", "t"];
    for command in [promote, &["rollback", "x"]] {
        let before = ws.of_kind("deployment").len();
        fs::write(&file, "v2").unwrap();
        let (code, text) = ws.run(command);
        assert_eq!(code, 1, "{command:?}: {text}");
        assert!(text.contains("not deploying ft: weights"), "{text}");
        assert_eq!(ws.of_kind("deployment").len(), before);

        fs::write(&file, "v1").unwrap();
        ws.ok(command);
        let d = newest();
        assert_eq!(d["model"], "ft");
        assert_eq!(d["weights_sha256"], sha256_hex(b"v1"), "{d}");
        assert_eq!(d["training"]["status"], "pass", "{d}");
        ws.deploy("a");
    }
}

/// Two results can be compared only if the same metric, prompt and dataset gave
/// them: the evaluation of the current model must be as current as the other.
#[test]
fn a_promotion_does_not_compare_with_an_evaluation_under_another_definition() {
    let ws = with_weights_on_disk();
    let failed: Vec<String> = (0..10).map(|i| i.to_string()).collect();
    let evaluated = |model: &str, n: u32, definition: Value| {
        let failed = if model == "a" { &failed[..] } else { &[] };
        let d = json!({"model": {"sha256": sha256_hex(b"v1")}, "dataset": {"n": 10},
            "task_definition": definition, "result": {"n": 10, "failed_ids": failed}});
        ws.record(&format!("t/{model}"), "model_evaluation", "pass", n, d)
    };
    let promote = &["promote", "x", "--candidate", "ft", "--task", "t"];
    let system = sha256_hex(b"another prompt");
    for (n, old, what) in [
        (2, json!({"metric": "contains"}), "metric"),
        (
            3,
            json!({"metric": "exact_match", "system_sha256": system}),
            "system",
        ),
    ] {
        let seq = evaluated("a", n, old);
        let (code, text) = ws.run(promote);
        assert_eq!(code, 1, "{what}: {text}");
        let why = format!(
            "evaluation #{seq} was made under another definition of task t (changed: {what})"
        );
        assert!(
            text.contains(&why) && text.contains("evaluate it again"),
            "{text}"
        );
        assert_eq!(ws.of_kind("deployment").len(), 1);
    }
    evaluated("a", 4, json!({"metric": "exact_match"}));
    // The same for the candidate, even if the policy requires no evaluation.
    let toml = ws.dir.path().join("intelos.toml");
    let cfg = fs::read_to_string(&toml).unwrap();
    fs::write(
        &toml,
        format!("[policy]\nrequire_evaluation = false\n{cfg}"),
    )
    .unwrap();
    ws.ok(&["policy", "approve", "--by", "test"]);
    evaluated("ft", 5, json!({"metric": "contains"}));
    let (code, text) = ws.run(promote);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("ft has no evaluation under"), "{text}");
    evaluated("ft", 6, json!({"metric": "exact_match"}));
    ws.ok(promote);
    assert_eq!(ws.of_kind("deployment")[0].record.detail["model"], "ft");
}
