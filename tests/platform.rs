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
