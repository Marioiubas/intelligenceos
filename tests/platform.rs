//! End-to-end tests of evaluation, routing, the gateway and deployments,
//! against a stand-in OpenAI-compatible server. The stand-in serves two
//! "providers" (`/owned/v1` and `/external/v1`) and counts the requests each
//! receives, so the tests can prove that refused data never left.

use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path as AxPath, State};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};

#[derive(Default)]
struct Counters {
    owned: AtomicUsize,
    external: AtomicUsize,
    /// Every Authorization header a provider received.
    auth_seen: std::sync::Mutex<Vec<String>>,
}

/// Answers order-extraction prompts ("... SKU <sku> ... qty <n> ...").
/// Model `good` answers correctly; `sloppy` gets every 3rd item wrong; `bad` never answers JSON.
async fn completions(
    State(c): State<Arc<Counters>>,
    AxPath(loc): AxPath<String>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    if let Some(a) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        c.auth_seen.lock().unwrap().push(a.to_string());
    }
    match loc.as_str() {
        "owned" => c.owned.fetch_add(1, Ordering::SeqCst),
        _ => c.external.fetch_add(1, Ordering::SeqCst),
    };
    let model = body["model"].as_str().unwrap_or("").to_string();
    let user = body["messages"]
        .as_array()
        .and_then(|m| m.iter().rev().find(|m| m["role"] == "user"))
        .and_then(|m| m["content"].as_str())
        .unwrap_or("")
        .to_string();
    let words: Vec<&str> = user.split_whitespace().collect();
    let after = |k: &str| {
        words
            .iter()
            .position(|w| *w == k)
            .and_then(|i| words.get(i + 1))
            .map(|s| {
                s.trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
                    .to_string()
            })
            .unwrap_or_default()
    };
    let sku = after("SKU");
    let qty: u64 = after("qty").parse().unwrap_or(0);
    let content = match model.as_str() {
        "good" => format!("```json\n{{\"sku\": \"{sku}\", \"quantity\": {qty}}}\n```"),
        "sloppy" if qty % 3 == 0 => format!("{{\"sku\": \"{sku}\", \"quantity\": {}}}", qty + 1),
        "sloppy" => format!("{{\"sku\": \"{sku}\", \"quantity\": {qty}}}"),
        _ => "Sorry, I cannot help with that.".into(),
    };
    Json(json!({
        "id": "cmpl-test", "object": "chat.completion", "model": model,
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 50, "completion_tokens": 10, "total_tokens": 60}
    }))
}

struct Stub {
    port: u16,
    counters: Arc<Counters>,
    _rt: tokio::runtime::Runtime,
}

fn stub() -> Stub {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let counters = Arc::new(Counters::default());
    let app = Router::new()
        .route("/{loc}/v1/chat/completions", post(completions))
        .with_state(counters.clone());
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
    Stub {
        port,
        counters,
        _rt: rt,
    }
}

struct Ws {
    dir: tempfile::TempDir,
}

impl Ws {
    fn new(stub_port: u16, extra: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ws = Self { dir };
        assert!(ws.run(&["init"]).status.success());
        // 200 held-out orders; the stand-in reads SKU and qty from the text.
        let mut lines = String::new();
        for i in 1..=200 {
            let sku = format!("AB-{:04}", 1000 + i);
            lines.push_str(
                &json!({"id": format!("{i:03}"),
                        "input": format!("Hello, please ship SKU {sku} qty {i} to Rotterdam. Thanks, customer {i}"),
                        "expected": {"sku": sku, "quantity": i}})
                .to_string(),
            );
            lines.push('\n');
        }
        std::fs::create_dir_all(ws.path().join("evals")).unwrap();
        std::fs::write(ws.path().join("evals/orders.jsonl"), lines).unwrap();
        let cfg = format!(
            r#"
[[providers]]
name = "office-gpu"
base_url = "http://127.0.0.1:{stub_port}/owned/v1"
location = "owned"

[[providers]]
name = "frontier"
base_url = "http://127.0.0.1:{stub_port}/external/v1"
location = "external"
cost_per_1k_input = 3.0
cost_per_1k_output = 15.0

[[models]]
name = "small"
provider = "office-gpu"
upstream = "good"

[[models]]
name = "small-sloppy"
provider = "office-gpu"
upstream = "sloppy"

[[models]]
name = "broken"
provider = "office-gpu"
upstream = "bad"

[[models]]
name = "frontier-xl"
provider = "frontier"
upstream = "good"

[[tasks]]
name = "order-extraction"
system = "Extract the SKU and quantity as JSON with keys sku and quantity."
dataset = "evals/orders.jsonl"
metric = "json_fields"
fields = ["sku", "quantity"]
min_score = 0.8
min_samples = 100
{extra}
"#
        );
        std::fs::write(ws.path().join("intelos.toml"), cfg).unwrap();
        let o = ws.run(&["policy", "approve", "--by", "test"]);
        assert!(o.status.success(), "{}", text(&o));
        ws
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_intelos"));
        c.current_dir(self.path()).env_remove("INTELOS_WORKSPACE");
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
            panic!(
                "{e}: {}\n{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
        })
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn evaluation_verdicts_follow_the_confidence_interval() {
    let s = stub();
    let ws = Ws::new(s.port, "");

    let o = ws.run(&["eval", "--task", "order-extraction", "--model", "small"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("json_fields 1.000"), "{}", text(&o));

    // 67% correct: the whole interval is below 0.8.
    let o = ws.run(&[
        "eval",
        "--task",
        "order-extraction",
        "--model",
        "small-sloppy",
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));

    // Perfect, but only 20 items: n < min_samples and the lower bound is ~0.84,
    // so it can't pass; it isn't a fail either.
    let o = ws.run(&[
        "eval",
        "--task",
        "order-extraction",
        "--model",
        "frontier-xl",
        "--limit",
        "20",
    ]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));

    let rec = ws.json(&["show", "2", "--format", "json"]);
    assert_eq!(rec["kind"], "model_evaluation");
    assert_eq!(rec["subject"], "order-extraction/small");
    assert_eq!(rec["detail"]["result"]["n"], 200);
    assert_eq!(rec["detail"]["model"]["location"], "owned");
    assert!(rec["detail"]["result"]["ci"]["low"].as_f64().unwrap() > 0.98);

    // The evaluation set is bound: editing it makes the pass stale.
    let p = ws.path().join("evals/orders.jsonl");
    let mut d = std::fs::read_to_string(&p).unwrap();
    d.push_str("{\"input\":\"x\",\"expected\":{\"sku\":\"y\",\"quantity\":1}}\n");
    std::fs::write(&p, d).unwrap();
    let o = ws.run(&[
        "route",
        "--task",
        "order-extraction",
        "--class",
        "restricted",
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("stale"), "{}", text(&o));
}

/// An evaluation counts only for the task as it was defined when it ran, and a
/// model is deployed only while its weights are the pinned ones.
#[test]
fn a_pass_does_not_outlive_the_task_or_the_weights_it_was_given_for() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let toml = ws.path().join("intelos.toml");
    std::fs::write(ws.path().join("w.gguf"), "weights A").unwrap();
    let pin = |d: &str| {
        format!("name = \"small\"\nprovider = \"office-gpu\"\nupstream = \"good\"\nweights = \"w.gguf\"\nsha256 = \"{d}\"\n")
    };
    let base = std::fs::read_to_string(&toml).unwrap().replace(
        "name = \"small\"\nprovider = \"office-gpu\"\nupstream = \"good\"\n",
        &pin(&intelligenceos::evidence::sha256_hex(b"weights A")),
    );
    // Writes the configuration, approves it and tries to deploy.
    let deploy = |cfg: &str, alias: &str| {
        std::fs::write(&toml, cfg).unwrap();
        assert!(ws.run(&["policy", "approve", "--by", "t"]).status.success());
        ws.run(&[
            "deploy",
            alias,
            "--model",
            "small",
            "--task",
            "order-extraction",
        ])
    };
    std::fs::write(&toml, &base).unwrap();
    assert!(ws
        .run(&["eval", "--task", "order-extraction", "--model", "small"])
        .status
        .success());
    let o = deploy(&base, "control");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));

    for (from, to, what) in [
        ("min_score = 0.8", "min_score = 0.99", "min_score"),
        ("min_score = 0.8", "min_score = 0.1", "min_score"),
        ("min_samples = 100", "min_samples = 150", "min_samples"),
        (
            "min_samples = 100",
            "min_samples = 100\nconfidence = 0.99",
            "confidence",
        ),
        (
            "min_samples = 100",
            "min_samples = 100\nmax_tokens = 9",
            "max_tokens",
        ),
        ("[\"sku\", \"quantity\"]", "[\"sku\"]", "fields"),
        (
            "metric = \"json_fields\"\nfields = [\"sku\", \"quantity\"]",
            "metric = \"contains\"",
            "metric",
        ),
        ("Extract the SKU", "Guess the SKU", "system"),
    ] {
        let cfg = base.replace(from, to);
        assert_ne!(cfg, base, "{what}");
        let o = deploy(&cfg, "attack");
        assert_eq!(o.status.code(), Some(1), "{what}: {}", text(&o));
        let t = text(&o);
        assert!(
            t.contains("another definition of task order-extraction") && t.contains(what),
            "{what}: {t}"
        );
    }
    // Another dataset pinned for the task.
    let o = deploy(
        &base.replace(
            "min_samples = 100",
            &format!("min_samples = 100\ndataset_sha256 = \"{}\"", "1".repeat(64)),
        ),
        "attack",
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("measured another dataset"),
        "{}",
        text(&o)
    );

    // The weights file changed under an unchanged pin.
    std::fs::write(ws.path().join("w.gguf"), "weights B").unwrap();
    let o = deploy(&base, "attack");
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("not deploying small: weights"),
        "{}",
        text(&o)
    );
    // The same with the pin moved along: the evaluation was of other weights.
    let o = deploy(
        &base.replace(
            &intelligenceos::evidence::sha256_hex(b"weights A"),
            &intelligenceos::evidence::sha256_hex(b"weights B"),
        ),
        "attack",
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("different weights"), "{}", text(&o));

    // All undone: allowed again.
    std::fs::write(ws.path().join("w.gguf"), "weights A").unwrap();
    let o = deploy(&base, "restored");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let d = ws.json(&["deployments", "--format", "json"]);
    assert!(d["current"]["attack"].is_null(), "{d}");
}

#[test]
fn eval_writes_the_answers_only_when_asked_and_never_over_a_file() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let args = [
        "eval",
        "--task",
        "order-extraction",
        "--model",
        "small-sloppy",
        "--answers",
        "a.jsonl",
    ];
    let o = ws.run(&args);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let lines: Vec<Value> = std::fs::read_to_string(ws.path().join("a.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let rec = ws.json(&["show", "2", "--format", "json"]);
    let right = lines.iter().filter(|l| l["correct"] == true).count();
    assert_eq!(lines.len(), 200);
    assert_eq!(rec["detail"]["result"]["successes"], right);
    assert!(
        lines[0]["output"].as_str().unwrap().contains("AB-1001"),
        "{}",
        lines[0]
    );
    // The ledger holds no answer.
    assert!(!rec.to_string().contains("AB-1001"));

    let o = ws.run(&args);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("the file exists already"), "{}", text(&o));
    assert_eq!(
        ws.run(&["show", "3"]).status.code(),
        Some(2),
        "nothing was recorded"
    );
}

#[test]
fn pinned_dataset_cannot_change_silently() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let cfg = std::fs::read_to_string(ws.path().join("intelos.toml")).unwrap();
    std::fs::write(
        ws.path().join("intelos.toml"),
        cfg.replace(
            "min_samples = 100\n",
            &format!(
                "min_samples = 100\ndataset_sha256 = \"{}\"\n",
                "0".repeat(64)
            ),
        ),
    )
    .unwrap();
    let o = ws.run(&["eval", "--task", "order-extraction", "--model", "small"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        text(&o).contains("does not match the pinned"),
        "{}",
        text(&o)
    );
    assert_eq!(s.counters.owned.load(Ordering::SeqCst), 0);
}

#[test]
fn routing_is_policy_first_then_evidence_then_cost() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    // No evidence: a task request is refused everywhere.
    let o = ws.run(&["route", "--task", "order-extraction", "--class", "public"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));

    for m in ["small", "frontier-xl"] {
        assert!(ws
            .run(&["eval", "--task", "order-extraction", "--model", m])
            .status
            .success());
    }
    // Both pass; the owned model is cheaper.
    let d = ws.json(&[
        "route",
        "--task",
        "order-extraction",
        "--class",
        "public",
        "--format",
        "json",
    ]);
    assert_eq!(d["selected"], "small");
    // Even if forced to the external model, restricted data is refused.
    let o = ws.run(&[
        "route",
        "--task",
        "order-extraction",
        "--class",
        "restricted",
        "--model",
        "frontier-xl",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o).contains("is not allowed at external locations"),
        "{}",
        text(&o)
    );
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Served(Child);
impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(ws: &Ws, env: &[(&str, &str)]) -> (Served, u16) {
    let port = free_port();
    let mut c = ws.cmd();
    c.args(["serve", "--listen", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    let child = Served(c.spawn().unwrap());
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (child, port);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("gateway did not start");
}

fn post_json(
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> (u16, Value, Vec<(String, String)>) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut req = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .post(format!("http://127.0.0.1:{port}{path}"))
            .json(&body);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let r = req.send().await.unwrap();
        let status = r.status().as_u16();
        let hs = r
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
            .collect();
        let v = r.json().await.unwrap_or(Value::Null);
        (status, v, hs)
    })
}

fn header<'a>(hs: &'a [(String, String)], k: &str) -> Option<&'a str> {
    hs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

const SECRET: &str = "ship SKU AB-1007 qty 7 to Jan de Vries, IBAN NL91ABNA0417164300";

#[test]
fn gateway_enforces_policy_and_audits_without_content() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    assert!(ws
        .run(&[
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "frontier-xl"
        ])
        .status
        .success());
    let (_g, port) = serve(&ws, &[]);
    let before = s.counters.external.load(Ordering::SeqCst);

    // Only the external model is evaluated, and the default class is
    // confidential: refused, and nothing reaches the external provider.
    let (st, v, hs) = post_json(
        port,
        "/v1/chat/completions",
        &[("x-intelos-task", "order-extraction")],
        json!({"model": "auto", "messages": [{"role": "user", "content": SECRET}]}),
    );
    assert_eq!(st, 403, "{v}");
    assert_eq!(v["error"]["type"], "policy_denied");
    assert!(header(&hs, "x-intelos-request-id").is_some());
    assert_eq!(
        s.counters.external.load(Ordering::SeqCst),
        before,
        "no egress on refusal"
    );

    // Public data may use it.
    let (st, v, hs) = post_json(
        port,
        "/v1/chat/completions",
        &[
            ("x-intelos-task", "order-extraction"),
            ("x-intelos-data-class", "public"),
        ],
        json!({"model": "auto", "messages": [{"role": "user", "content": "SKU AB-1 qty 2"}]}),
    );
    assert_eq!(st, 200, "{v}");
    assert_eq!(header(&hs, "x-intelos-model"), Some("frontier-xl"));
    assert_eq!(header(&hs, "x-intelos-location"), Some("external"));
    assert_eq!(s.counters.external.load(Ordering::SeqCst), before + 1);

    // Unknown class: a client error, not a silent default.
    let (st, _, _) = post_json(
        port,
        "/v1/chat/completions",
        &[("x-intelos-data-class", "top-secret")],
        json!({"messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(st, 400);

    drop(_g);
    // Every decision is in the ledger, with no prompt content.
    let rows = ws.json(&["log", "--kind", "inference", "--format", "json"]);
    let rows = rows.as_array().unwrap();
    assert_eq!(
        rows.len(),
        2,
        "refusal and routed request audited; bad request not"
    );
    let all = serde_json::to_string(rows).unwrap();
    for needle in ["IBAN", "Jan de Vries", "AB-1007", "Rotterdam"] {
        assert!(!all.contains(needle), "audit leaked {needle}: {all}");
    }
    assert_eq!(rows[1]["detail"]["decision"], "refused");
    assert_eq!(rows[0]["detail"]["decision"], "routed");
    assert_eq!(rows[0]["detail"]["location"], "external");
    let usage = ws.json(&["usage", "--format", "json"]);
    assert_eq!(usage["requests"], 2);
    assert_eq!(usage["by_decision"]["refused"], 1);
    assert!((usage["usd"].as_f64().unwrap() - (0.05 * 3.0 + 0.01 * 15.0)).abs() < 1e-9);
    let vo = ws.run(&["verify"]);
    assert!(vo.status.success(), "{}", text(&vo));
}

#[test]
fn gateway_routes_confidential_work_to_owned_hardware_and_keeps_keys() {
    let s = stub();
    let ws = Ws::new(s.port, "[gateway]\ntoken_env = \"GW_TOKEN\"\n");
    for m in ["small", "frontier-xl"] {
        assert!(ws
            .run(&["eval", "--task", "order-extraction", "--model", m])
            .status
            .success());
    }
    let (_g, port) = serve(&ws, &[("GW_TOKEN", "s3cret")]);
    let body = json!({"model": "auto", "intelos": {"task": "order-extraction", "data_class": "restricted"},
                      "messages": [{"role": "user", "content": "SKU AB-9 qty 4"}]});
    let (st, _, _) = post_json(port, "/v1/chat/completions", &[], body.clone());
    assert_eq!(st, 401, "token required");
    let ext = s.counters.external.load(Ordering::SeqCst);
    let (st, v, hs) = post_json(
        port,
        "/v1/chat/completions",
        &[("authorization", "Bearer s3cret")],
        body,
    );
    assert_eq!(st, 200, "{v}");
    assert_eq!(header(&hs, "x-intelos-location"), Some("owned"));
    assert!(v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .contains("AB-9"));
    assert_eq!(s.counters.external.load(Ordering::SeqCst), ext);
    // The client's gateway token is never passed on to a provider.
    assert!(
        !s.counters
            .auth_seen
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.contains("s3cret")),
        "client token forwarded to a provider"
    );

    // /v1/route explains without sending anything.
    let owned = s.counters.owned.load(Ordering::SeqCst);
    let (st, d, _) = post_json(
        port,
        "/v1/route",
        &[("authorization", "Bearer s3cret")],
        json!({"task": "order-extraction", "data_class": "public"}),
    );
    assert_eq!(st, 200);
    assert_eq!(d["selected"], "small");
    assert_eq!(s.counters.owned.load(Ordering::SeqCst), owned);
}

#[test]
fn gateway_refuses_to_listen_publicly_without_a_token() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let o = ws.run(&["serve", "--listen", "0.0.0.0:0"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("without authentication"), "{}", text(&o));
}

#[test]
fn deployments_need_passing_evidence_and_roll_back() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let o = ws.run(&[
        "deploy",
        "orders",
        "--model",
        "small",
        "--task",
        "order-extraction",
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("no evaluation"), "{}", text(&o));

    for m in ["small", "frontier-xl"] {
        assert!(ws
            .run(&["eval", "--task", "order-extraction", "--model", m])
            .status
            .success());
    }
    assert!(ws
        .run(&[
            "deploy",
            "orders",
            "--model",
            "frontier-xl",
            "--task",
            "order-extraction"
        ])
        .status
        .success());
    assert!(ws
        .run(&[
            "deploy",
            "orders",
            "--model",
            "small",
            "--task",
            "order-extraction"
        ])
        .status
        .success());
    let d = ws.json(&["deployments", "--format", "json"]);
    assert_eq!(d["current"]["orders"]["model"], "small");

    // Requests to the alias use its model and task; restricted data is fine on owned.
    let (_g, port) = serve(&ws, &[]);
    let (st, v, hs) = post_json(
        port,
        "/v1/chat/completions",
        &[("x-intelos-data-class", "restricted")],
        json!({"model": "orders", "messages": [{"role": "user", "content": "SKU AB-3 qty 3"}]}),
    );
    assert_eq!(st, 200, "{v}");
    assert_eq!(header(&hs, "x-intelos-model"), Some("small"));
    drop(_g);

    let o = ws.run(&["rollback", "orders"]);
    assert!(o.status.success(), "{}", text(&o));
    let d = ws.json(&["deployments", "--format", "json"]);
    assert_eq!(d["current"]["orders"]["model"], "frontier-xl");
    // After rollback the alias points at an external model: restricted data is refused.
    let o = ws.run(&["route", "--model", "orders", "--class", "restricted"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
}

#[test]
fn the_gateway_only_serves_an_approved_signed_policy() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    assert!(ws
        .run(&["eval", "--task", "order-extraction", "--model", "small"])
        .status
        .success());
    // An evaluation records which policy it ran under.
    let e = ws.json(&["show", "2", "--format", "json"]);
    assert_eq!(e["detail"]["policy"]["approved"], true, "{e}");

    // Someone widens the policy: restricted data may now go to external APIs.
    let cfg = ws.path().join("intelos.toml");
    let text0 = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(
        &cfg,
        format!("{text0}\n[policy.classes]\npublic = [\"owned\", \"external\"]\nconfidential = [\"owned\"]\nrestricted = [\"owned\", \"external\"]\n"),
    )
    .unwrap();
    let o = ws.run(&["policy", "status"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("policy changed"), "{}", text(&o));
    let o = ws.run(&["serve", "--listen", "127.0.0.1:0"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(
        text(&o).contains("refusing to serve policy"),
        "{}",
        text(&o)
    );
    let o = ws.run(&[
        "deploy",
        "orders",
        "--model",
        "small",
        "--task",
        "order-extraction",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("not approved"), "{}", text(&o));

    // With a trusted key outside the workspace, an unsigned approval is not enough.
    let keys = tempfile::tempdir().unwrap();
    let prefix = keys.path().join("owner");
    assert!(ws
        .run(&["policy", "keygen", prefix.to_str().unwrap()])
        .status
        .success());
    let public = keys.path().join("owner.pub");
    let secret = keys.path().join("owner.key");
    assert!(ws.run(&["policy", "approve"]).status.success());
    let o = ws.run(&[
        "serve",
        "--listen",
        "127.0.0.1:0",
        "--policy-key",
        public.to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("not signed"), "{}", text(&o));

    // Signed by the owner: it serves, and reports the policy it enforces.
    let o = ws.run(&[
        "policy",
        "approve",
        "--key",
        secret.to_str().unwrap(),
        "--by",
        "owner",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let o = ws.run(&["policy", "status", "--policy-key", public.to_str().unwrap()]);
    assert!(o.status.success(), "{}", text(&o));
    let (_g, port) = serve(&ws, &[("INTELOS_POLICY_KEYS", public.to_str().unwrap())]);
    let h: Value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(format!("http://127.0.0.1:{port}/healthz"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap()
        });
    let st = ws.json(&["policy", "status", "--format", "json"]);
    assert_eq!(h["policy_sha256"], st["policy_sha256"]);
}

/// A stand-in training command: writes weights, a healthy NeuralSurgeon run
/// and the manifest `intelos train` reads.
#[cfg(unix)]
fn fake_trainer(ws: &Ws) -> String {
    let script = ws.path().join("train.sh");
    std::fs::write(
        &script,
        r#"#!/bin/sh
set -e
test -s "$INTELOS_TRAIN_DATA"
mkdir -p "$INTELOS_OUT/ns/run-1"
printf 'tuned weights v1' > "$INTELOS_OUT/weights.bin"
cat > "$INTELOS_OUT/ns/run-1/meta.json" <<J
{"format_version": 1, "name": "lora", "created": "2026-12-08T10:00:00", "steps": 100, "status": "ok", "error": null}
J
if [ -f "$(dirname "$0")/ns-findings.json" ]; then
  cp "$(dirname "$0")/ns-findings.json" "$INTELOS_OUT/ns/run-1/findings.json"
else
  echo '[]' > "$INTELOS_OUT/ns/run-1/findings.json"
fi
cat > "$INTELOS_OUT/manifest.json" <<J
{"weights": "$INTELOS_OUT/weights.bin", "neuralsurgeon_run": "$INTELOS_OUT/ns/run-1", "method": {"name": "lora"}}
J
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script.display().to_string()
}

#[cfg(unix)]
#[test]
fn fine_tunes_are_recorded_and_promoted_only_when_significantly_better() {
    let s = stub();
    // A lenient task the sloppy model (67%) passes, so it can be the incumbent.
    let ws = Ws::new(
        s.port,
        r#"
[[tasks]]
name = "orders-lenient"
system = "Extract the SKU and quantity as JSON with keys sku and quantity."
dataset = "evals/orders.jsonl"
metric = "json_fields"
fields = ["sku", "quantity"]
min_score = 0.5
min_samples = 100
"#,
    );
    let trainer = fake_trainer(&ws);
    assert!(ws
        .run(&[
            "eval",
            "--task",
            "orders-lenient",
            "--model",
            "small-sloppy"
        ])
        .status
        .success());
    let o = ws.run(&[
        "deploy",
        "orders",
        "--model",
        "small-sloppy",
        "--task",
        "orders-lenient",
    ]);
    assert!(o.status.success(), "{}", text(&o));

    // Training data that contains a test item is refused before anything runs.
    let test0 = std::fs::read_to_string(ws.path().join("evals/orders.jsonl")).unwrap();
    let mut train = String::new();
    for i in 1..=50 {
        train.push_str(
            &json!({"id": format!("tr{i}"), "input": format!("Order SKU ZZ-{i:04} qty {i} please"),
                               "expected": {"sku": format!("ZZ-{i:04}"), "quantity": i}})
            .to_string(),
        );
        train.push('\n');
    }
    let leaked = format!(
        "{train}{}\n",
        test0
            .lines()
            .nth(7)
            .unwrap()
            .replace("\"id\":\"008\"", "\"id\":\"tr-x\"")
    );
    std::fs::write(ws.path().join("leaky.jsonl"), leaked).unwrap();
    let o = ws.run(&[
        "train",
        "--task",
        "orders-lenient",
        "--base",
        "small-sloppy",
        "--as",
        "small-tuned",
        "--data",
        "leaky.jsonl",
        "--",
        &trainer,
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("contains 1 evaluation input"),
        "{}",
        text(&o)
    );

    // Clean data: the run is recorded with its NeuralSurgeon verdict.
    std::fs::write(ws.path().join("train.jsonl"), &train).unwrap();
    let o = ws.run(&[
        "train",
        "--task",
        "orders-lenient",
        "--base",
        "small-sloppy",
        "--as",
        "small-tuned",
        "--data",
        "train.jsonl",
        "--",
        &trainer,
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let out = text(&o);
    assert!(
        out.contains("NeuralSurgeon #") && out.contains("PASS"),
        "{out}"
    );
    let sha = out
        .lines()
        .find_map(|l| l.strip_prefix("sha256 = \""))
        .unwrap()
        .trim_end_matches('"')
        .to_string();
    let weights = out
        .lines()
        .find_map(|l| l.strip_prefix("weights = \""))
        .unwrap()
        .trim_end_matches('"')
        .to_string();

    // Register the fine-tune (served by the stand-in as the "good" model).
    let cfg = ws.path().join("intelos.toml");
    let mut c = std::fs::read_to_string(&cfg).unwrap();
    c.push_str(&format!(
        "\n[[models]]\nname = \"small-tuned\"\nprovider = \"office-gpu\"\nupstream = \"good\"\n\
         weights = \"{weights}\"\nsha256 = \"{sha}\"\nbase = \"small-sloppy\"\n"
    ));
    std::fs::write(&cfg, c).unwrap();
    // A changed policy blocks promotion until it is approved.
    let o = ws.run(&[
        "promote",
        "orders",
        "--candidate",
        "small-tuned",
        "--task",
        "orders-lenient",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("not approved"), "{}", text(&o));
    assert!(ws.run(&["policy", "approve"]).status.success());
    assert!(ws
        .run(&["eval", "--task", "orders-lenient", "--model", "small-tuned"])
        .status
        .success());

    let o = ws.run(&[
        "promote",
        "orders",
        "--candidate",
        "small-tuned",
        "--task",
        "orders-lenient",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("66 better, 0 worse"), "{}", text(&o));
    let d = ws.json(&["deployments", "--format", "json"]);
    assert_eq!(d["current"]["orders"]["model"], "small-tuned");

    // A plain deploy of a fine-tune also needs its training run to pass. A
    // retrain on which NeuralSurgeon raises a warning blocks it...
    let finding = |sev: &str| {
        json!([{"detector": "ignored_labels", "severity": sev, "title": "96% of the target labels are ignore_index (-100)",
                "summary": "", "step": 0, "confidence": "high", "id": "ignored_labels::0"}])
        .to_string()
    };
    let retrain = |sev: &str| {
        std::fs::write(ws.path().join("ns-findings.json"), finding(sev)).unwrap();
        let o = ws.run(&[
            "train",
            "--task",
            "orders-lenient",
            "--base",
            "small-sloppy",
            "--as",
            "small-tuned",
            "--data",
            "train.jsonl",
            "--",
            &trainer,
        ]);
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    };
    retrain("warning");
    let deploy_tuned = |extra: &[&str]| {
        let mut a = vec![
            "deploy",
            "orders-2",
            "--model",
            "small-tuned",
            "--task",
            "orders-lenient",
        ];
        a.extend_from_slice(extra);
        ws.run(&a)
    };
    let o = deploy_tuned(&[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("training run #"), "{}", text(&o));
    // ...a waiver needs a reason and a name...
    let o = deploy_tuned(&["--waive", "ignored_labels"]);
    assert_ne!(o.status.code(), Some(0), "{}", text(&o));
    // ...waiving a different detector does not help...
    let o = deploy_tuned(&["--waive", "nan_loss", "--reason", "r", "--waived-by", "me"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("not waived"), "{}", text(&o));
    // ...and naming the warning, with a reason, records the waiver.
    let o = deploy_tuned(&[
        "--waive",
        "ignored_labels",
        "--reason",
        "answer-only loss",
        "--waived-by",
        "lead",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let d = ws.json(&["deployments", "--format", "json"]);
    let seq = d["current"]["orders-2"]["seq"].as_i64().unwrap();
    let rec = ws.json(&["show", &seq.to_string(), "--format", "json"]);
    assert_eq!(rec["detail"]["training"]["waived"]["by"], "lead", "{rec}");
    // An error-level finding cannot be waived.
    retrain("error");
    let o = deploy_tuned(&[
        "--waive",
        "ignored_labels",
        "--reason",
        "answer-only loss",
        "--waived-by",
        "lead",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("cannot be waived"), "{}", text(&o));
    std::fs::remove_file(ws.path().join("ns-findings.json")).unwrap();

    // Going back to the worse model is not a promotion.
    let o = ws.run(&[
        "promote",
        "orders",
        "--candidate",
        "small-sloppy",
        "--task",
        "orders-lenient",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o).contains("not significantly better"),
        "{}",
        text(&o)
    );
}

/// A stand-in for `cmesh`: `submit` runs every task locally, each in its own
/// workspace with the --input files, like a worker would; `fetch` copies the
/// collected file back. `FAKE_CMESH_DROP=k` loses shard k;
/// `FAKE_CMESH_STATE` overrides the job state it reports;
/// `FAKE_CMESH_STDOUT` (with `FAKE_CMESH_EXIT`) replaces its whole stdout;
/// `FAKE_CMESH_JOB` (a JSON object) is merged into the job it reports and
/// `FAKE_CMESH_JOB_DROP` removes one of its fields (comma-separated);
/// `FAKE_CMESH_TASKS` replaces the document's `tasks` (JSON, or `drop`);
/// `FAKE_CMESH_SUBMIT_EXIT`
/// overrides submit's exit code; `FAKE_CMESH_KILL` kills submit while it
/// waits; `FAKE_CMESH_FETCH_EXIT` makes fetch fail after copying every
/// file; `FAKE_CMESH_SHORT=k` drops one result from shard k.
/// It always writes some noise to stderr, as a real cmesh may.
#[cfg(unix)]
fn fake_cmesh(dir: &Path) -> std::path::PathBuf {
    let script = dir.join("cmesh");
    std::fs::write(
        &script,
        r#"#!/usr/bin/env python3
import json, os, shutil, subprocess, sys
state = os.path.join(os.path.dirname(os.path.abspath(__file__)), "jobs")
args = sys.argv[1:]
sys.stderr.write("uploading inputs: 100%\n")
if args[0] == "submit" and "FAKE_CMESH_STDOUT" in os.environ:
    sys.stdout.write(os.environ["FAKE_CMESH_STDOUT"])
    sys.exit(int(os.environ.get("FAKE_CMESH_EXIT", "1")))
if args[0] == "submit":
    rng, inputs, collect, cmd = None, [], [], None
    i = 1
    while i < len(args):
        a = args[i]
        if a == "--": cmd = " ".join(args[i + 1:]); break
        if a == "--range": rng = args[i + 1]; i += 2; continue
        if a == "--input": inputs.append(args[i + 1]); i += 2; continue
        if a == "--collect": collect.append(args[i + 1]); i += 2; continue
        if a in ("--name", "--attempts"): i += 2; continue
        i += 1
    lo, hi = map(int, rng.split(":"))
    shutil.rmtree(os.path.join(state, "1"), ignore_errors=True)
    drop = os.environ.get("FAKE_CMESH_DROP")
    failed = 0
    for t in range(lo, hi + 1):
        w = os.path.join(state, "1", str(t)); os.makedirs(w, exist_ok=True)
        for spec in inputs:
            src, dest = spec.rsplit(":", 1)
            os.makedirs(os.path.dirname(os.path.join(w, dest)) or w, exist_ok=True)
            shutil.copy2(src, os.path.join(w, dest))
        if drop == str(t): failed += 1; continue
        env = dict(os.environ, CMESH_TASK_INDEX=str(t))
        r = subprocess.run(cmd.replace("{i}", str(t)), shell=True, cwd=w, env=env)
        failed += r.returncode != 0
    n = hi - lo + 1
    short = os.environ.get("FAKE_CMESH_SHORT")
    if short is not None:
        p = os.path.join(state, "1", short, "intelos-shard.json")
        d = json.load(open(p)); d["results"] = d["results"][:-1]; json.dump(d, open(p, "w"))
    if "FAKE_CMESH_KILL" in os.environ:
        os.kill(os.getpid(), 9)
    job = {"id": 1, "name": "t", "total": n, "succeeded": n - failed, "failed": failed,
           "cancelled": 0, "pending": 0, "running": 0, "finished": True, "durable": True,
           "cancel_reason": None,
           "state": os.environ.get("FAKE_CMESH_STATE") or ("failed" if failed else "succeeded")}
    job.update(json.loads(os.environ.get("FAKE_CMESH_JOB", "{}")))
    for k in os.environ.get("FAKE_CMESH_JOB_DROP", "").split(","):
        job.pop(k, None)
    doc = {"schema": "computemesh.cli/v1", "kind": "submitted", "job_id": 1, "tasks": n, "job": job}
    tasks = os.environ.get("FAKE_CMESH_TASKS")
    if tasks == "drop": del doc["tasks"]
    elif tasks is not None: doc["tasks"] = json.loads(tasks)
    print(json.dumps(doc))
    sys.exit(int(os.environ.get("FAKE_CMESH_SUBMIT_EXIT", 2 if failed else 0)))
if args[0] == "fetch":
    out = args[args.index("--out") + 1]
    root = os.path.join(state, args[1])
    for t in os.listdir(root):
        src = os.path.join(root, t, "intelos-shard.json")
        if os.path.exists(src):
            os.makedirs(os.path.join(out, t), exist_ok=True)
            shutil.copy2(src, os.path.join(out, t, "intelos-shard.json"))
    sys.exit(int(os.environ.get("FAKE_CMESH_FETCH_EXIT", "0")))
sys.exit(1)
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
#[test]
fn evaluation_shards_across_a_mesh_and_merges_into_one_record() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 is needed for the stand-in cmesh");
        return;
    }
    let s = stub();
    let ws = Ws::new(s.port, "");
    let bin = tempfile::tempdir().unwrap();
    let cmesh = fake_cmesh(bin.path());
    // Pin some weights; each "worker" keeps its copy under INTELOS_WEIGHTS_ROOT.
    let store = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(store.path().join("w")).unwrap();
    std::fs::write(store.path().join("w/small.bin"), b"small weights").unwrap();
    let pin = intelligenceos::evidence::sha256_hex(b"small weights");
    let cfg = ws.path().join("intelos.toml");
    let c = std::fs::read_to_string(&cfg).unwrap().replace(
        "name = \"small\"\nprovider = \"office-gpu\"\nupstream = \"good\"\n",
        &format!("name = \"small\"\nprovider = \"office-gpu\"\nupstream = \"good\"\nweights = \"w/small.bin\"\nsha256 = \"{pin}\"\n"),
    );
    std::fs::write(&cfg, c).unwrap();
    assert!(ws.run(&["policy", "approve"]).status.success());

    let mesh_eval = |extra_env: &[(&str, &str)]| {
        let mut c = ws.cmd();
        c.args([
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "small",
            "--mesh",
            "--shards",
            "3",
        ])
        .env("INTELOS_CMESH", &cmesh)
        .env("INTELOS_WEIGHTS_ROOT", store.path());
        for (k, v) in extra_env {
            c.env(k, v);
        }
        c.output().unwrap()
    };

    let o = mesh_eval(&[]);
    assert!(o.status.success(), "{}", text(&o));
    let seq = text(&o)
        .lines()
        .find_map(|l| l.strip_prefix("recorded #"))
        .and_then(|l| l.split(':').next())
        .unwrap()
        .to_string();
    let r = ws.json(&["show", &seq, "--format", "json"]);
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(r["detail"]["result"]["n"], 200);
    let shards = r["detail"]["execution"]["shards"].as_array().unwrap();
    assert_eq!(shards.len(), 3);
    let items: u64 = shards.iter().map(|s| s["items"].as_u64().unwrap()).sum();
    assert_eq!(items, 200, "every item exactly once");

    // A lost shard: never a pass, and the record says why.
    let o = mesh_eval(&[("FAKE_CMESH_DROP", "1")]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(
        text(&o).contains("Shard 1 produced no results"),
        "{}",
        text(&o)
    );

    // Mixed operating systems: each worker runs its own `intelos` from PATH.
    // Nothing is shipped, and every shard reports the same build.
    let path_dir = tempfile::tempdir().unwrap();
    let real = env!("CARGO_BIN_EXE_intelos");
    let wrapper = |body: &str| {
        let w = path_dir.path().join("intelos");
        std::fs::write(&w, format!("#!/bin/sh\n{body}\n")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&w, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let path = format!(
        "{}:{}",
        path_dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let installed_eval = |extra_env: &[(&str, &str)]| {
        let mut c = ws.cmd();
        c.args([
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "small",
            "--mesh",
            "--shards",
            "2",
            "--worker-bin",
            "installed",
        ])
        .env("INTELOS_CMESH", &cmesh)
        .env("INTELOS_WEIGHTS_ROOT", store.path())
        .env("PATH", &path);
        for (k, v) in extra_env {
            c.env(k, v);
        }
        c.output().unwrap()
    };
    wrapper(&format!("exec '{real}' \"$@\""));
    let o = installed_eval(&[]);
    assert!(o.status.success(), "{}", text(&o));
    let seq = text(&o)
        .lines()
        .find_map(|l| l.strip_prefix("recorded #"))
        .and_then(|l| l.split(':').next())
        .unwrap()
        .to_string();
    let r = ws.json(&["show", &seq, "--format", "json"]);
    assert_eq!(
        r["detail"]["execution"]["computemesh"]["worker_bin"],
        "installed"
    );
    let sh = &r["detail"]["execution"]["shards"][0];
    assert!(
        sh["build"]["commit"].is_string() && sh["platform"].is_string(),
        "{sh}"
    );

    // A worker whose intelos was built from other code: refused, nothing recorded.
    wrapper(&format!(
        "'{real}' \"$@\" || exit $?\n\
         python3 -c 'import json,sys; p=\"intelos-shard.json\"; d=json.load(open(p)); \
         d[\"build\"][\"commit\"]=\"0\"*40; json.dump(d,open(p,\"w\"))'"
    ));
    let before = ws.json(&["log", "--format", "json", "-n", "1"]);
    let o = installed_eval(&[]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("same commit"), "{}", text(&o));
    assert_eq!(ws.json(&["log", "--format", "json", "-n", "1"]), before);

    // A worker with different weights: refused, nothing recorded.
    std::fs::write(store.path().join("w/small.bin"), b"other weights").unwrap();
    let before = ws.json(&["log", "--format", "json", "-n", "1"]);
    let o = mesh_eval(&[]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("different weights"), "{}", text(&o));
    assert_eq!(ws.json(&["log", "--format", "json", "-n", "1"]), before);
}

/// `eval --mesh` takes ComputeMesh's job state into account: only a job
/// that ended `succeeded` can back a conclusive result, and output that is
/// not one `computemesh.cli/v1` `submitted` document (an older cmesh, an
/// error, truncated JSON) is refused with nothing recorded.
#[cfg(unix)]
#[test]
fn mesh_evaluation_needs_a_succeeded_v1_job() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 is needed for the stand-in cmesh");
        return;
    }
    let s = stub();
    let ws = Ws::new(s.port, "");
    let bin = tempfile::tempdir().unwrap();
    let cmesh = fake_cmesh(bin.path());
    let mesh_eval = |extra_env: &[(&str, &str)]| {
        let mut c = ws.cmd();
        c.args([
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "small",
            "--mesh",
            "--shards",
            "2",
        ])
        .env("INTELOS_CMESH", &cmesh);
        for (k, v) in extra_env {
            c.env(k, v);
        }
        c.output().unwrap()
    };
    let last = || ws.json(&["log", "--format", "json", "-n", "1"]);

    // Every shard returned results, yet the job was cancelled (partly, or
    // a later state this intelos does not know): inconclusive, never pass.
    for state in ["cancelled", "failed", "suspended"] {
        let o = mesh_eval(&[("FAKE_CMESH_STATE", state)]);
        assert_eq!(o.status.code(), Some(3), "{state}: {}", text(&o));
        assert!(
            text(&o).contains(&format!("ended with state \"{state}\"")),
            "{}",
            text(&o)
        );
        let r = &last()[0];
        assert_eq!(r["status"], "inconclusive", "{r}");
        assert_eq!(r["detail"]["execution"]["computemesh"]["state"], state);
        assert_eq!(r["detail"]["execution"]["computemesh"]["durable"], true);
    }

    // Output that cannot be read: refused, and nothing is recorded.
    let before = last();
    let cases: &[(&str, &str, &str)] = &[
        ("", "2", "ComputeMesh 1.3 or later"),
        (
            r#"{"schema":"computemesh.cli/v1","kind":"submi"#,
            "1",
            "not one JSON document",
        ),
        ("Error: something odd", "1", "not one JSON document"),
        (r#"{"id": 1, "state": "succeeded"}"#, "0", "schema"),
        (
            r#"{"schema":"computemesh.cli/v2","kind":"submitted","job_id":1,"tasks":2,"job":null}"#,
            "0",
            "computemesh.cli/v2",
        ),
        (
            r#"{"schema":"computemesh.cli/v1","kind":"error","error":"connecting to 10.0.0.5:7878: refused"}"#,
            "1",
            "refused",
        ),
        (
            r#"{"schema":"computemesh.cli/v1","kind":"cancelled","job_id":1}"#,
            "0",
            "\"cancelled\" document",
        ),
    ];
    for (stdout, code, want) in cases {
        let o = mesh_eval(&[("FAKE_CMESH_STDOUT", stdout), ("FAKE_CMESH_EXIT", code)]);
        assert!(!o.status.success(), "{stdout}: {}", text(&o));
        assert_ne!(o.status.code(), Some(0));
        assert!(text(&o).contains(want), "{stdout}: {}", text(&o));
        assert_eq!(last(), before, "nothing is recorded for {stdout}");
    }

    // And the success path, read back by a new process from the ledger.
    let o = mesh_eval(&[]);
    assert!(o.status.success(), "{}", text(&o));
    let r = &last()[0];
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(
        r["detail"]["execution"]["computemesh"]["state"],
        "succeeded"
    );
    assert_eq!(ws.run(&["verify"]).status.code(), Some(0));
}

/// The evaluation and `intelos mesh` against a real ComputeMesh. Runs only
/// when `INTELOS_ITEST_CMESH` names a `cmesh` binary and `CMESH_COORDINATOR`,
/// `CMESH_FINGERPRINT` and `CMESH_ADMIN_TOKEN` reach a coordinator of the
/// same version with a worker on this machine (the shipped `intelos` calls
/// the provider stub on 127.0.0.1).
///
/// * 1.3 or later (`computemesh.cli/v1`): the evaluation passes; a job
///   cancelled while `submit --json --wait` waits on it (partly run), and
///   one cancelled before any task ran (read with `wait --json`), are
///   recorded as failures with their job ids.
/// * 1.2.x (no `--json`): the evaluation is refused with a clear message
///   and nothing is recorded; plain `intelos mesh` keeps working in text
///   mode, where a failed job is a failure and a success is only
///   inconclusive (text cannot show a durable outcome).
#[cfg(unix)]
#[test]
fn evaluation_on_a_real_computemesh() {
    let Some(cmesh) = std::env::var_os("INTELOS_ITEST_CMESH") else {
        eprintln!("skipped: set INTELOS_ITEST_CMESH to run against a real cmesh");
        return;
    };
    let version = String::from_utf8(
        Command::new(&cmesh)
            .arg("--version")
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let mut v = version
        .trim()
        .trim_start_matches("cmesh ")
        .split(['.', '-'])
        .map(|p| p.parse::<u64>().unwrap_or(0));
    let (major, minor) = (v.next().unwrap(), v.next().unwrap());
    let has_json = (major, minor) >= (1, 3);
    eprintln!("testing against {}", version.trim());

    let s = stub();
    let ws = Ws::new(s.port, "");
    let log_before = ws.json(&["log", "--format", "json"]);
    let eval = ws
        .cmd()
        .args([
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "small",
            "--mesh",
            "--shards",
            "3",
        ])
        .env("INTELOS_CMESH", &cmesh)
        .output()
        .unwrap();
    let mesh = |args: &[&str]| {
        ws.cmd()
            .args(["mesh", "--"])
            .args(args)
            .env("INTELOS_CMESH", &cmesh)
            .output()
            .unwrap()
    };
    let newest = || {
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
    let cm = |args: &[&str]| Command::new(&cmesh).args(args).output().unwrap();

    if !has_json {
        assert_eq!(eval.status.code(), Some(2), "{}", text(&eval));
        assert!(
            text(&eval).contains("ComputeMesh 1.3 or later is needed"),
            "{}",
            text(&eval)
        );
        assert_eq!(
            ws.json(&["log", "--format", "json"]),
            log_before,
            "nothing is recorded"
        );
        // Plain `intelos mesh` (text output) keeps working on 1.2.
        let o = mesh(&["submit", "--wait", "-r", "0:1", "--", "exit {i}"]);
        assert_eq!(o.status.code(), Some(1), "task 1 fails: {}", text(&o));
        let r = newest();
        assert_eq!(r["status"], "fail", "{r}");
        assert!(r["detail"]["job_id"].is_u64(), "{r}");
        assert_eq!(r["detail"]["tasks"], 2, "{r}");
        assert_eq!(r["detail"]["interface"], "text", "{r}");
        assert_eq!(r["detail"]["job_state"], "failed", "from the summary: {r}");
        // Text output cannot show a durable outcome: never a pass (IOS-CM-06).
        let o = mesh(&["submit", "--wait", "-r", "0:1", "--", "true"]);
        assert_eq!(o.status.code(), Some(3), "{}", text(&o));
        let r = newest();
        assert_eq!(r["status"], "inconclusive", "{r}");
        assert_eq!(r["detail"]["job_state"], "succeeded", "{r}");
        return;
    }

    assert!(eval.status.success(), "{}", text(&eval));
    let seq = text(&eval)
        .lines()
        .find_map(|l| l.strip_prefix("recorded #"))
        .and_then(|l| l.split(':').next())
        .unwrap()
        .to_string();
    let r = ws.json(&["show", &seq, "--format", "json"]);
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(r["detail"]["result"]["n"], 200);
    assert_eq!(
        r["detail"]["execution"]["computemesh"]["state"],
        "succeeded"
    );
    assert_eq!(r["detail"]["execution"]["computemesh"]["durable"], true);
    let shards = r["detail"]["execution"]["shards"].as_array().unwrap();
    let items: u64 = shards.iter().map(|s| s["items"].as_u64().unwrap()).sum();
    assert_eq!(items, 200, "every item exactly once");

    // `intelos mesh` with --json: the job id comes from the v1 document.
    let o = mesh(&["submit", "--json", "--wait", "-r", "0:1", "--", "exit {i}"]);
    assert_eq!(o.status.code(), Some(1), "task 1 fails: {}", text(&o));
    let doc: Value = serde_json::from_str(
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .find(|l| l.starts_with('{'))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(doc["schema"], "computemesh.cli/v1");
    assert_eq!(doc["job"]["state"], "failed");
    let r = newest();
    assert_eq!(r["status"], "fail", "{r}");
    assert_eq!(r["detail"]["job_id"], doc["job_id"], "{r}");
    assert_eq!(r["detail"]["tasks"], 2, "{r}");
    assert_eq!(r["detail"]["job_state"], "failed", "{r}");
    assert_eq!(r["detail"]["job_durable"], true, "{r}");

    // Cancelled while `submit --json --wait` waits: task 0 has succeeded,
    // task 1 is still running when the job is cancelled.
    let name = format!("itest-partly-{}", std::process::id());
    let child = ws
        .cmd()
        .args(["mesh", "--", "submit", "--json", "--wait", "--name", &name])
        .args(["-r", "0:1", "--", "[ {i} = 0 ] || sleep 60"])
        .env("INTELOS_CMESH", &cmesh)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let id = loop {
        assert!(std::time::Instant::now() < deadline, "job never ran");
        let st: Value = serde_json::from_slice(&cm(&["status", "--json"]).stdout).unwrap();
        let job = st["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["name"] == name.as_str())
            .cloned();
        if let Some(j) = job {
            if j["succeeded"] == 1 && j["running"] == 1 {
                break j["id"].as_u64().unwrap();
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let c = cm(&["cancel", &id.to_string(), "--json"]);
    assert!(c.status.success(), "{}", text(&c));
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let r = newest();
    assert_eq!(r["status"], "fail", "{r}");
    assert_eq!(r["detail"]["job_id"], id, "{r}");
    assert_eq!(r["detail"]["job_state"], "cancelled", "{r}");

    // Cancelled before any task ran (no worker has the tag), read with
    // `intelos mesh -- wait --json`.
    let sub = cm(&[
        "submit",
        "--json",
        "--require",
        "no-such-tag",
        "-r",
        "0:2",
        "--",
        "true",
    ]);
    assert!(sub.status.success(), "{}", text(&sub));
    let doc: Value = serde_json::from_slice(&sub.stdout).unwrap();
    assert_eq!(
        (doc["kind"].clone(), doc["job"].clone()),
        ("submitted".into(), Value::Null)
    );
    let id = doc["job_id"].as_u64().unwrap();
    assert!(cm(&["cancel", &id.to_string()]).status.success());
    let o = mesh(&["wait", "--json", &id.to_string()]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let r = newest();
    assert_eq!(r["status"], "fail", "{r}");
    assert_eq!(r["detail"]["job_id"], id, "{r}");
    assert_eq!(r["detail"]["job_state"], "cancelled", "{r}");
    assert_eq!(r["detail"]["tasks"], 3, "{r}");

    // Every record survives into a fresh `intelos` process, and the ledger verifies.
    let all = ws.json(&["log", "--source", "computemesh", "--format", "json"]);
    assert_eq!(all.as_array().unwrap().len(), 3, "{all}");
    assert_eq!(ws.run(&["verify"]).status.code(), Some(0));
}

// ───────────────────────── control-plane API (intelos api) ─────────────────────────

const API_TOKEN: &str = "test-operator-token-0123456789";

fn api(ws: &Ws, token: Option<&str>) -> (Served, u16) {
    let port = free_port();
    let mut c = ws.cmd();
    c.args(["api", "--listen", &format!("127.0.0.1:{port}")])
        .env_remove("INTELOS_API_TOKEN")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(t) = token {
        c.env("INTELOS_API_TOKEN", t);
    }
    let child = Served(c.spawn().unwrap());
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (child, port);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("api did not start");
}

fn api_get(port: u16, path: &str, token: Option<&str>) -> (u16, Value) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut req = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(format!("http://127.0.0.1:{port}{path}"));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let r = req.send().await.unwrap();
        let status = r.status().as_u16();
        (status, r.json().await.unwrap_or(Value::Null))
    })
}

fn bearer() -> String {
    format!("Bearer {API_TOKEN}")
}

#[test]
fn api_reads_match_the_cli_and_writes_are_off_without_a_token() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    assert!(ws
        .run(&["eval", "--task", "order-extraction", "--model", "small"])
        .status
        .success());
    let (_g, port) = api(&ws, None);

    let (st, h) = api_get(port, "/api/v1/health", None);
    assert_eq!(st, 200, "{h}");
    assert_eq!(h["writes_enabled"], false);
    assert_eq!(h["records"], 2);

    // Same JSON as the CLI.
    for (path, args) in [
        ("/api/v1/models", vec!["models", "--format", "json"]),
        (
            "/api/v1/deployments",
            vec!["deployments", "--format", "json"],
        ),
        ("/api/v1/verify", vec!["verify", "--format", "json"]),
        (
            "/api/v1/policy",
            vec!["policy", "status", "--format", "json"],
        ),
        ("/api/v1/records?limit=10", vec!["log", "--format", "json"]),
        ("/api/v1/records/2", vec!["show", "2", "--format", "json"]),
    ] {
        let (st, v) = api_get(port, path, None);
        assert_eq!(st, 200, "{path}: {v}");
        assert_eq!(v, ws.json(&args), "{path}");
    }
    let (st, v) = api_get(
        port,
        "/api/v1/route?task=order-extraction&class=restricted",
        None,
    );
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["selected"], "small");
    let (st, v) = api_get(port, "/api/v1/status", None);
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["verdict_scope"], "operational");
    assert_eq!(v["verdict"], v["groups"]["operational"]["verdict"]);
    assert_eq!(v["groups"]["simulation"]["subjects"], 0);
    for e in v["entries"].as_array().unwrap() {
        assert!(e["counted_status"].is_string(), "{e}");
    }
    // `source` filters entries for display; verdicts still cover everything.
    let (st, f) = api_get(port, "/api/v1/status?source=chronos", None);
    assert_eq!(st, 200, "{f}");
    assert_eq!(f["entries"], json!([]));
    assert_eq!(f["shown"]["of"], v["entries"].as_array().unwrap().len());
    assert_eq!((&f["verdict"], &f["groups"]), (&v["verdict"], &v["groups"]));
    let (st, f) = api_get(port, "/api/v1/status?source=Not%20A%20Source", None);
    assert_eq!(
        (st, f["error"]["type"].as_str()),
        (400, Some("bad_request"))
    );

    // Errors have one shape.
    let (st, v) = api_get(port, "/api/v1/records/999", None);
    assert_eq!((st, v["error"]["type"].as_str()), (404, Some("not_found")));
    let (st, v) = api_get(port, "/api/v1/records?status=maybe", None);
    assert_eq!(
        (st, v["error"]["type"].as_str()),
        (400, Some("bad_request"))
    );
    let (st, v) = api_get(port, "/api/v1/nope", None);
    assert_eq!((st, v["error"]["type"].as_str()), (404, Some("not_found")));

    // Without a token, the API cannot change deployments.
    let (st, v, _) = post_json(
        port,
        "/api/v1/deployments",
        &[],
        json!({"alias": "orders", "model": "small", "task": "order-extraction"}),
    );
    assert_eq!(st, 403, "{v}");
    assert_eq!(v["error"]["type"], "writes_disabled");
    assert_eq!(
        ws.json(&["deployments", "--format", "json"])["current"],
        json!({})
    );
}

#[test]
fn api_deploys_only_with_the_token_and_passing_evidence() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let (_g, port) = api(&ws, Some(API_TOKEN));
    let auth = bearer();
    let h = [
        ("authorization", auth.as_str()),
        ("x-intelos-actor", "studio"),
    ];
    let body = |m: &str| json!({"alias": "orders", "model": m, "task": "order-extraction"});

    // Reads and writes need the token.
    assert_eq!(api_get(port, "/api/v1/health", None).0, 401);
    assert_eq!(
        api_get(port, "/api/v1/health", Some(API_TOKEN)).1["writes_enabled"],
        true
    );
    let (st, _, _) = post_json(port, "/api/v1/deployments", &[], body("small"));
    assert_eq!(st, 401);
    let (st, _, _) = post_json(
        port,
        "/api/v1/deployments",
        &[("authorization", "Bearer wrong-token-wrong-token")],
        body("small"),
    );
    assert_eq!(st, 401);

    // No evidence: refused with the reason, and nothing is recorded.
    let before = ws.json(&["verify", "--format", "json"])["records"].clone();
    let (st, v, _) = post_json(port, "/api/v1/deployments", &h, body("small"));
    assert_eq!(st, 409, "{v}");
    assert_eq!(v["error"]["type"], "refused");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no evaluation"),
        "{v}"
    );
    assert_eq!(ws.json(&["verify", "--format", "json"])["records"], before);

    // Malformed requests.
    let (st, _, _) = post_json(port, "/api/v1/deployments", &h, json!({"alias": "orders"}));
    assert_eq!(st, 400);
    let (st, v, _) = post_json(
        port,
        "/api/v1/deployments",
        &h,
        json!({"alias": "small", "model": "small", "task": "order-extraction"}),
    );
    assert_eq!(
        (st, v["error"]["type"].as_str()),
        (400, Some("bad_request")),
        "{v}"
    );
    let (st, _, _) = post_json(port, "/api/v1/deployments/nobody/rollback", &h, json!({}));
    assert_eq!(st, 404);

    for m in ["small", "frontier-xl"] {
        assert!(ws
            .run(&["eval", "--task", "order-extraction", "--model", m])
            .status
            .success());
    }
    let (st, v, _) = post_json(port, "/api/v1/deployments", &h, body("frontier-xl"));
    assert_eq!(st, 201, "{v}");
    let (st, v, _) = post_json(port, "/api/v1/deployments", &h, body("small"));
    assert_eq!(st, 201, "{v}");
    assert_eq!(v["outcome"], "recorded");
    assert!(v["evaluation_seq"].is_i64(), "{v}");
    let rec = ws.json(&["show", &v["seq"].to_string(), "--format", "json"]);
    assert_eq!(rec["kind"], "deployment");
    assert_eq!(rec["detail"]["via"], "api");
    assert_eq!(rec["detail"]["declared_actor"], "studio");
    assert_eq!(rec["detail"]["previous"]["model"], "frontier-xl");

    let (st, v, _) = post_json(port, "/api/v1/deployments", &h, body("small"));
    assert_eq!((st, v["outcome"].as_str()), (200, Some("unchanged")), "{v}");

    let (st, v, _) = post_json(port, "/api/v1/deployments/orders/rollback", &h, json!({}));
    assert_eq!(st, 201, "{v}");
    let (_, d) = api_get(port, "/api/v1/deployments", Some(API_TOKEN));
    assert_eq!(d["current"]["orders"]["model"], "frontier-xl");

    // The API re-reads intelos.toml: an edited, unapproved policy blocks writes.
    let cfg = ws.path().join("intelos.toml");
    let t = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, t.replace("min_score = 0.8", "min_score = 0.5")).unwrap();
    let (st, v, _) = post_json(port, "/api/v1/deployments", &h, body("small"));
    assert_eq!(st, 409, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not approved"),
        "{v}"
    );
}

#[test]
fn api_usage_reports_traffic_per_day() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    assert!(ws
        .run(&["eval", "--task", "order-extraction", "--model", "small"])
        .status
        .success());
    let (g, gport) = serve(&ws, &[]);
    for class in ["restricted", "restricted"] {
        let (st, v, _) = post_json(
            gport,
            "/v1/chat/completions",
            &[
                ("x-intelos-task", "order-extraction"),
                ("x-intelos-data-class", class),
            ],
            json!({"messages": [{"role": "user", "content": "SKU AB-3 qty 3"}]}),
        );
        assert_eq!(st, 200, "{v}");
    }
    drop(g);
    let (_a, port) = api(&ws, None);
    let (st, u) = api_get(port, "/api/v1/usage", None);
    assert_eq!(st, 200, "{u}");
    assert_eq!(u["requests"], 2);
    let days = u["by_day"].as_array().unwrap();
    assert_eq!(days.len(), 1, "{u}");
    assert_eq!(days[0]["requests"], 2);
    assert_eq!(days[0]["routed"], 2);
    assert_eq!(days[0]["owned"], 2);
    assert_eq!(days[0]["day"].as_str().unwrap().len(), 10);
    // The CLI reports the same.
    assert_eq!(ws.json(&["usage", "--format", "json"]), u);
    let (st, _) = api_get(port, "/api/v1/usage?since=forever", None);
    assert_eq!(st, 400);
}

#[test]
fn api_refuses_to_listen_publicly_without_a_token() {
    let s = stub();
    let ws = Ws::new(s.port, "");
    let o = ws
        .cmd()
        .env_remove("INTELOS_API_TOKEN")
        .args(["api", "--listen", "0.0.0.0:0"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("without authentication"), "{}", text(&o));
    let o = ws
        .cmd()
        .env("INTELOS_API_TOKEN", "short")
        .args(["api"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("too short"), "{}", text(&o));
}

/// A matrix row: its name, the fake cmesh's settings, and what to look for.
#[cfg(unix)]
type EvalRow<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);

/// `eval --mesh` against the independent review's regression matrix
/// (IOS-CM-03, -04, -05): a conclusive evaluation needs exit 0, a durable,
/// finished `succeeded` job about the job submitted, a successful fetch and
/// every shard complete. Anything less is recorded as inconclusive, with
/// the reason; output that is no usable document, an interrupted cmesh and
/// a ledger that cannot be written are explicit errors with nothing
/// recorded.
#[cfg(unix)]
#[test]
fn mesh_evaluation_regression_matrix() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 is needed for the stand-in cmesh");
        return;
    }
    let s = stub();
    let ws = Ws::new(s.port, "");
    let bin = tempfile::tempdir().unwrap();
    let cmesh = fake_cmesh(bin.path());
    let mesh_eval = |extra_env: &[(&str, &str)]| {
        let mut c = ws.cmd();
        c.args([
            "eval",
            "--task",
            "order-extraction",
            "--model",
            "small",
            "--mesh",
            "--shards",
            "2",
        ])
        .env("INTELOS_CMESH", &cmesh);
        for (k, v) in extra_env {
            c.env(k, v);
        }
        c.output().unwrap()
    };
    let last = || ws.json(&["log", "--format", "json", "-n", "1"]);

    // (matrix row, fake cmesh settings, a limitation the record must state)
    let rows: &[EvalRow] = &[
        (
            "succeeded job, exit 2",
            &[("FAKE_CMESH_SUBMIT_EXIT", "2")],
            "exited 2 but reported job state \"succeeded\"",
        ),
        (
            "succeeded job, exit 1",
            &[("FAKE_CMESH_SUBMIT_EXIT", "1")],
            "exited 1",
        ),
        (
            "succeeded job, durable false",
            &[("FAKE_CMESH_JOB", r#"{"durable": false}"#)],
            "not durable",
        ),
        (
            "succeeded job, durability missing",
            &[("FAKE_CMESH_JOB_DROP", "durable")],
            "no \"durable\" flag",
        ),
        (
            "succeeded job, finished false",
            &[("FAKE_CMESH_JOB", r#"{"finished": false}"#)],
            "finished: false",
        ),
        (
            "mismatched job identities",
            &[("FAKE_CMESH_JOB", r#"{"id": 2}"#)],
            "about job 2",
        ),
        (
            "conflicting terminal state",
            &[("FAKE_CMESH_JOB", r#"{"failed": 1}"#)],
            "conflicting terminal state",
        ),
        (
            "cancelled job, exit 0",
            &[
                ("FAKE_CMESH_STATE", "cancelled"),
                ("FAKE_CMESH_JOB", r#"{"cancelled": 1}"#),
            ],
            "ended with state \"cancelled\"",
        ),
        (
            "unknown terminal state",
            &[("FAKE_CMESH_STATE", "paused")],
            "not a terminal state known",
        ),
        (
            "failed fetch",
            &[("FAKE_CMESH_FETCH_EXIT", "1")],
            "cmesh fetch of ComputeMesh job 1 failed (exit 1)",
        ),
        (
            "partial shards: one missing",
            &[("FAKE_CMESH_DROP", "1")],
            "Shard 1 produced no results",
        ),
        // IOS-CM-07: task counts.
        (
            "task counts missing",
            &[(
                "FAKE_CMESH_JOB_DROP",
                "total,succeeded,failed,cancelled,pending,running",
            )],
            "no \"total\" task count",
        ),
        (
            "running count missing",
            &[("FAKE_CMESH_JOB_DROP", "running")],
            "no \"running\" task count",
        ),
        (
            "failed count null",
            &[("FAKE_CMESH_JOB", r#"{"failed": null}"#)],
            "job.failed is null",
        ),
        (
            "total a string",
            &[("FAKE_CMESH_JOB", r#"{"total": "2"}"#)],
            "job.total is not a non-negative integer",
        ),
        (
            "pending negative",
            &[("FAKE_CMESH_JOB", r#"{"pending": -1}"#)],
            "job.pending is not a non-negative integer",
        ),
        (
            "succeeded a fraction",
            &[("FAKE_CMESH_JOB", r#"{"succeeded": 1.5}"#)],
            "job.succeeded is not a non-negative integer",
        ),
        (
            "succeeded short of total",
            &[("FAKE_CMESH_JOB", r#"{"succeeded": 1}"#)],
            "1 of 2 tasks succeeded",
        ),
        (
            "pending task in a succeeded job",
            &[("FAKE_CMESH_JOB", r#"{"pending": 1}"#)],
            "1 pending task",
        ),
        (
            "submitted tasks missing",
            &[("FAKE_CMESH_TASKS", "drop")],
            "no \"tasks\" count",
        ),
        (
            "submitted tasks contradict the total",
            &[("FAKE_CMESH_TASKS", "3")],
            "reports 3 tasks but the job's total is 2",
        ),
        (
            "partial shards: one short",
            &[("FAKE_CMESH_SHORT", "0")],
            "Shard 0 returned",
        ),
    ];
    for (row, env, why) in rows {
        let o = mesh_eval(env);
        assert_eq!(o.status.code(), Some(3), "{row}: {}", text(&o));
        let r = &last()[0];
        assert_eq!(r["status"], "inconclusive", "{row}: {r}");
        let notes: Vec<&str> = r["detail"]["limitations"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(notes.iter().any(|n| n.contains(why)), "{row}: {notes:#?}");
    }

    // A failed fetch is recorded as such, although every file arrived.
    mesh_eval(&[("FAKE_CMESH_FETCH_EXIT", "1")]);
    let r = &last()[0];
    let cm = &r["detail"]["execution"]["computemesh"];
    assert_eq!(cm["fetch"], json!({"ok": false, "exit_code": 1}), "{r}");
    assert!(r["detail"]["execution"]["shards"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["ok"] == true));
    // The process outcome is recorded next to the job's.
    mesh_eval(&[("FAKE_CMESH_SUBMIT_EXIT", "2")]);
    let cm = &last()[0]["detail"]["execution"]["computemesh"];
    assert_eq!(
        (
            cm["exit_code"].clone(),
            cm["state"].clone(),
            cm["verdict"].clone()
        ),
        (json!(2), json!("succeeded"), json!("inconclusive"))
    );
    mesh_eval(&[
        ("FAKE_CMESH_STATE", "cancelled"),
        ("FAKE_CMESH_JOB", r#"{"cancelled": 1}"#),
    ]);
    let cm = &last()[0]["detail"]["execution"]["computemesh"];
    assert!(
        cm["protocol_inconsistency"]
            .as_str()
            .unwrap()
            .contains("exited 0"),
        "{cm}"
    );

    // No successful evidence: refused, nothing recorded.
    let before = last();
    let refused: &[EvalRow] = &[
        ("interrupted during wait", &[("FAKE_CMESH_KILL", "1")], "killed by a signal"),
        ("multiple conflicting documents", &[
            ("FAKE_CMESH_STDOUT", "{\"schema\":\"computemesh.cli/v1\",\"kind\":\"submitted\",\"job_id\":1,\"tasks\":2,\"job\":{\"id\":1,\"state\":\"cancelled\"}}\n{\"schema\":\"computemesh.cli/v1\",\"kind\":\"submitted\",\"job_id\":1,\"tasks\":2,\"job\":{\"id\":1,\"state\":\"succeeded\",\"finished\":true,\"durable\":true}}\n"),
            ("FAKE_CMESH_EXIT", "0"),
        ], "exactly one"),
        ("missing job id", &[
            ("FAKE_CMESH_STDOUT", r#"{"schema":"computemesh.cli/v1","kind":"submitted","tasks":2,"job":{"id":1,"state":"succeeded","finished":true,"durable":true}}"#),
            ("FAKE_CMESH_EXIT", "0"),
        ], "no job id"),
        // A-1: a repeated key is not read as "the last one wins".
        ("repeated key", &[
            ("FAKE_CMESH_STDOUT", r#"{"schema":"computemesh.cli/v1","kind":"submitted","job_id":1,"tasks":2,"job":{"id":1,"state":"failed","state":"succeeded","finished":true,"durable":true,"total":2,"succeeded":2,"failed":0,"cancelled":0,"pending":0,"running":0}}"#),
            ("FAKE_CMESH_EXIT", "0"),
        ], "repeats a key"),
    ];
    for (row, env, want) in refused {
        let o = mesh_eval(env);
        assert!(!o.status.success(), "{row}: {}", text(&o));
        assert!(text(&o).contains(want), "{row}: {}", text(&o));
        assert_eq!(last(), before, "{row}: nothing is recorded");
    }

    // Ledger that cannot be written: an explicit error, no result reported.
    let db = ws.path().join(".intelos/ledger.db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'disk full'); END;")
        .unwrap();
    let o = mesh_eval(&[]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("disk full"), "{}", text(&o));
    assert!(!text(&o).contains("recorded #"), "{}", text(&o));
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch("DROP TRIGGER refuse;")
        .unwrap();
    assert_eq!(last(), before);

    // Valid succeeded, durable job, exit 0, fetched, every shard complete: PASS.
    let o = mesh_eval(&[]);
    assert!(o.status.success(), "{}", text(&o));
    let r = &last()[0];
    assert_eq!(r["status"], "pass", "{r}");
    let cm = &r["detail"]["execution"]["computemesh"];
    assert_eq!(
        (
            cm["state"].clone(),
            cm["finished"].clone(),
            cm["durable"].clone(),
            cm["exit_code"].clone(),
            cm["fetch"]["ok"].clone(),
            cm["verdict"].clone()
        ),
        (
            json!("succeeded"),
            json!(true),
            json!(true),
            json!(0),
            json!(true),
            json!("pass")
        )
    );
    assert_eq!(ws.run(&["verify"]).status.code(), Some(0));
}
