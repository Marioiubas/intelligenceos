//! The inference gateway: an OpenAI-compatible endpoint that enforces the
//! data policy and the evaluation evidence on every request, and records every
//! routing decision in the hash-chained ledger without recording content.
//!
//! Endpoints:
//! * `POST /v1/chat/completions`: routed and proxied (streaming supported)
//! * `GET  /v1/models`: models and deployment aliases
//! * `POST /v1/route`: explain a routing decision without sending anything
//! * `GET  /healthz`
//!
//! A request says what it is with headers `x-intelos-task` and
//! `x-intelos-data-class`, or with a body field `"intelos": {"task", "data_class"}`
//! (removed before forwarding). Without a class, `[policy] default_class`
//! applies (`confidential` unless changed). The client's Authorization header
//! is never forwarded: provider keys stay in the gateway.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::sync::RwLock;

use crate::evidence::{sha256_hex, NewRecord, Status};
use crate::ledger::Ledger;
use crate::posture;
use crate::provider::{cost_usd, usage, Clients};
use crate::router::{self, Decision, Evidence};
use crate::workspace::Workspace;

pub const AUDIT_KIND: &str = "inference";

pub struct Gateway {
    ws: Workspace,
    clients: Clients,
    ledger: Arc<Mutex<Ledger>>,
    evidence: RwLock<(Instant, Arc<Evidence>)>,
    posture_opts: posture::Options,
    token: Option<String>,
    refresh: Duration,
    counter: AtomicU64,
    policy: crate::policy::Check,
}

pub struct Options {
    pub listen: Option<String>,
    /// How long routing evidence is cached before the ledger is re-read.
    pub refresh: Duration,
    pub posture: posture::Options,
    /// Keys the policy approval must be signed by (empty: any approval).
    pub trusted_policy_keys: Vec<ed25519_dalek::VerifyingKey>,
}

impl Gateway {
    pub fn new(ws: Workspace, opts: &Options) -> Result<Arc<Self>> {
        let cfg = &ws.config;
        let token = match &cfg.gateway.token_env {
            Some(var) => Some(std::env::var(var).with_context(|| {
                format!("[gateway] token_env: environment variable {var} is not set")
            })?),
            None => None,
        };
        let ledger = ws.open_ledger()?;
        // The policy this gateway enforces is the one in memory now; it must be
        // the approved one. Later edits to intelos.toml do not affect a running
        // gateway, and a restart checks them again.
        let policy = crate::policy::check(&ledger, cfg, &opts.trusted_policy_keys)?;
        if !policy.approved {
            bail!(
                "refusing to serve policy {}…: {}",
                &policy.policy_sha256[..12],
                policy.reason.as_deref().unwrap_or("not approved")
            );
        }
        let evidence = Evidence::load(&ledger, &opts.posture)?;
        Ok(Arc::new(Self {
            clients: Clients::new(&cfg.providers)?,
            ledger: Arc::new(Mutex::new(ledger)),
            evidence: RwLock::new((Instant::now(), Arc::new(evidence))),
            posture_opts: opts.posture.clone(),
            token,
            refresh: opts.refresh,
            counter: AtomicU64::new(0),
            policy,
            ws,
        }))
    }

    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/healthz", get(healthz))
            .route("/v1/models", get(models))
            .route("/v1/route", post(explain))
            .route("/v1/chat/completions", post(chat))
            .with_state(self.clone())
    }

    async fn evidence(&self) -> Arc<Evidence> {
        {
            let g = self.evidence.read().await;
            if g.0.elapsed() < self.refresh {
                return g.1.clone();
            }
        }
        let ledger = self.ledger.clone();
        let mut opts = self.posture_opts.clone();
        opts.now = std::time::SystemTime::now();
        let fresh = tokio::task::spawn_blocking(move || {
            Evidence::load(&ledger.lock().expect("ledger lock"), &opts)
        })
        .await;
        let mut g = self.evidence.write().await;
        match fresh {
            Ok(Ok(ev)) => *g = (Instant::now(), Arc::new(ev)),
            // Keep serving with the previous evidence; try again next time.
            other => eprintln!("intelos gateway: could not refresh evidence: {other:?}"),
        }
        g.1.clone()
    }

    fn request_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let h = sha256_hex(format!("{t}:{n}:{}", std::process::id()).as_bytes());
        format!("req_{}", &h[..20])
    }

    fn authorized(&self, headers: &HeaderMap) -> bool {
        let Some(want) = &self.token else { return true };
        let got = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        constant_time_eq(got.as_bytes(), want.as_bytes())
    }

    async fn audit(&self, title: String, subject: String, detail: Value) {
        let id = detail["request_id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let rec = NewRecord {
            source: crate::eval::SOURCE.into(),
            subject,
            kind: AUDIT_KIND.into(),
            status: Status::Info,
            title,
            detail,
            payload_sha256: sha256_hex(id.as_bytes()),
        };
        let ledger = self.ledger.clone();
        let res =
            tokio::task::spawn_blocking(move || ledger.lock().expect("ledger lock").append(rec))
                .await;
        if !matches!(res, Ok(Ok(_))) {
            eprintln!("intelos gateway: AUDIT WRITE FAILED: {res:?}");
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub async fn serve(gw: Arc<Gateway>, listen: Option<String>) -> Result<()> {
    let addr: SocketAddr = listen
        .unwrap_or_else(|| gw.ws.config.gateway.listen.clone())
        .parse()
        .context("[gateway] listen must be HOST:PORT")?;
    if !addr.ip().is_loopback() && gw.token.is_none() {
        bail!(
            "refusing to listen on {addr} without authentication: set [gateway] token_env, \
             or listen on 127.0.0.1"
        );
    }
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    eprintln!(
        "intelos gateway on http://{}/v1  (policy: default class {}, {} model(s), {} deployment(s))",
        listener.local_addr()?,
        gw.ws.config.policy.default_class,
        gw.ws.config.models.len(),
        gw.evidence().await.deployments.len()
    );
    axum::serve(listener, gw.router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

fn error(status: StatusCode, kind: &str, message: String, extra: Option<Value>) -> Response {
    let mut body = json!({"error": {"message": message, "type": kind}});
    if let Some(x) = extra {
        body["error"]["intelos"] = x;
    }
    (status, Json(body)).into_response()
}

async fn healthz(State(gw): State<Arc<Gateway>>) -> Json<Value> {
    Json(
        json!({"status": "ok", "policy_sha256": gw.policy.policy_sha256,
                "policy_approval_seq": gw.policy.approval_seq}),
    )
}

async fn models(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !gw.authorized(&headers) {
        return error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "bad or missing bearer token".into(),
            None,
        );
    }
    let cfg = &gw.ws.config;
    let ev = gw.evidence().await;
    let mut data: Vec<Value> = cfg
        .models
        .iter()
        .map(|m| {
            let loc = cfg.provider(&m.provider).map(|p| p.location.as_str());
            json!({"id": m.name, "object": "model", "owned_by": "intelos",
                   "intelos": {"kind": "model", "provider": m.provider, "location": loc}})
        })
        .collect();
    for d in ev.deployments.values() {
        data.push(json!({"id": d.alias, "object": "model", "owned_by": "intelos",
                         "intelos": {"kind": "deployment", "model": d.model, "task": d.task, "seq": d.seq}}));
    }
    Json(json!({"object": "list", "data": data})).into_response()
}

/// Pull routing hints out of headers and the body's `intelos` field.
fn routing_request(headers: &HeaderMap, body: &mut Value) -> router::Request {
    let hints = body
        .as_object_mut()
        .and_then(|o| o.remove("intelos"))
        .unwrap_or(Value::Null);
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    router::Request {
        model: body
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string),
        task: header("x-intelos-task").or_else(|| {
            hints
                .get("task")
                .and_then(Value::as_str)
                .map(str::to_string)
        }),
        data_class: header("x-intelos-data-class").or_else(|| {
            hints
                .get("data_class")
                .and_then(Value::as_str)
                .map(str::to_string)
        }),
    }
}

async fn explain(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Response {
    if !gw.authorized(&headers) {
        return error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "bad or missing bearer token".into(),
            None,
        );
    }
    let mut req = routing_request(&headers, &mut body);
    if req.task.is_none() {
        req.task = body.get("task").and_then(Value::as_str).map(str::to_string);
    }
    if req.data_class.is_none() {
        req.data_class = body
            .get("data_class")
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    let ev = gw.evidence().await;
    match router::route(&gw.ws.config, &ev, &req) {
        Ok(d) => Json(serde_json::to_value(d).unwrap_or_default()).into_response(),
        Err(router::BadRequest(m)) => {
            error(StatusCode::BAD_REQUEST, "invalid_request_error", m, None)
        }
    }
}

fn audit_detail(id: &str, d: &Decision, body: &Value) -> Value {
    let msgs = body.get("messages").and_then(Value::as_array);
    // Sizes only: no content, no content hash (a hash of a short prompt can be
    // reversed by guessing).
    let input_chars: usize = msgs
        .map(|m| {
            m.iter()
                .filter_map(|x| x.get("content").and_then(Value::as_str))
                .map(str::len)
                .sum()
        })
        .unwrap_or(0);
    json!({
        "request_id": id,
        "task": d.task,
        "data_class": d.data_class,
        "requested_model": body.get("model"),
        "deployment": d.deployment.as_ref().map(|x| json!({"alias": x.alias, "seq": x.seq})),
        "messages": msgs.map(Vec::len),
        "input_chars": input_chars,
        "stream": body.get("stream").and_then(Value::as_bool).unwrap_or(false),
    })
}

async fn chat(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Response {
    if !gw.authorized(&headers) {
        return error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "bad or missing bearer token".into(),
            None,
        );
    }
    if !body.is_object() || !body.get("messages").is_some_and(Value::is_array) {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "body must be a chat completion request with `messages`".into(),
            None,
        );
    }
    let req = routing_request(&headers, &mut body);
    let ev = gw.evidence().await;
    let cfg = &gw.ws.config;
    let decision = match router::route(cfg, &ev, &req) {
        Ok(d) => d,
        Err(router::BadRequest(m)) => {
            return error(StatusCode::BAD_REQUEST, "invalid_request_error", m, None)
        }
    };
    let id = gw.request_id();
    let subject = decision.task.clone().unwrap_or_else(|| "untasked".into());
    let mut detail = audit_detail(&id, &decision, &body);
    detail["policy_sha256"] = json!(gw.policy.policy_sha256);

    let Some(model_name) = decision.selected.clone() else {
        let why = decision.refusal.clone().unwrap_or_default();
        detail["decision"] = json!("refused");
        detail["reason"] = json!(why);
        gw.audit(
            format!("refused · {} · {subject}", decision.data_class),
            subject,
            detail,
        )
        .await;
        let mut r = error(
            StatusCode::FORBIDDEN,
            "policy_denied",
            why,
            Some(serde_json::to_value(&decision).unwrap_or_default()),
        );
        set_header(&mut r, "x-intelos-request-id", &id);
        return r;
    };
    let model = cfg
        .model(&model_name)
        .expect("router selects declared models");
    let provider = cfg.provider(&model.provider).expect("validated");
    let eval_seq = decision
        .candidates
        .iter()
        .find(|c| c.model == model_name)
        .and_then(|c| c.evaluation.as_ref())
        .map(|e| e.seq);

    body["model"] = json!(model.upstream());
    if let Some(sys) = decision
        .task
        .as_deref()
        .and_then(|t| cfg.task(t))
        .and_then(|t| t.system.clone())
    {
        let msgs = body["messages"].as_array_mut().expect("checked above");
        if !msgs
            .iter()
            .any(|m| m.get("role").and_then(Value::as_str) == Some("system"))
        {
            msgs.insert(0, json!({"role": "system", "content": sys}));
        }
    }
    let streaming = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    detail["decision"] = json!("routed");
    detail["model"] = json!(model.name);
    detail["provider"] = json!(provider.name);
    detail["location"] = json!(provider.location);
    detail["evaluation_seq"] = json!(eval_seq);

    let t0 = Instant::now();
    let upstream = gw.clients.chat(provider, &body).await;
    let resp = match upstream {
        Ok(r) => r,
        Err(e) => {
            detail["decision"] = json!("upstream_error");
            detail["error"] = json!(format!("{e:#}"));
            detail["latency_ms"] = json!(t0.elapsed().as_millis() as u64);
            gw.audit(
                format!(
                    "upstream error · {} ({}) · {subject}",
                    model.name,
                    provider.location.as_str()
                ),
                subject,
                detail,
            )
            .await;
            let mut r = error(
                StatusCode::BAD_GATEWAY,
                "upstream_error",
                format!("{e:#}"),
                None,
            );
            set_header(&mut r, "x-intelos-request-id", &id);
            return r;
        }
    };
    let status = resp.status();
    detail["upstream_status"] = json!(status.as_u16());
    let routed_headers = [
        ("x-intelos-request-id", id.clone()),
        ("x-intelos-model", model.name.clone()),
        ("x-intelos-location", provider.location.as_str().to_string()),
        ("x-intelos-data-class", decision.data_class.clone()),
    ];
    let title = format!(
        "{} · {} → {} ({})",
        decision.data_class,
        subject,
        model.name,
        provider.location.as_str()
    );

    if streaming && status.is_success() {
        // Audit the decision now; the stream's size and timing are not recorded.
        detail["latency_ms_to_headers"] = json!(t0.elapsed().as_millis() as u64);
        // Token counts are not known for a stream; a free provider still costs 0.
        detail["usd"] = json!(cost_usd(provider, None, None));
        gw.audit(title, subject, detail).await;
        let ct = resp
            .headers()
            .get("content-type")
            .cloned()
            .unwrap_or(HeaderValue::from_static("text/event-stream"));
        let mut r = Response::new(Body::from_stream(resp.bytes_stream()));
        r.headers_mut().insert("content-type", ct);
        for (k, v) in &routed_headers {
            set_header(&mut r, k, v);
        }
        return r;
    }

    let bytes = resp.bytes().await.unwrap_or_default();
    let latency = t0.elapsed().as_millis() as u64;
    let parsed: Option<Value> = serde_json::from_slice(&bytes).ok();
    let (pt, ct) = parsed.as_ref().map(usage).unwrap_or((None, None));
    detail["latency_ms"] = json!(latency);
    detail["prompt_tokens"] = json!(pt);
    detail["completion_tokens"] = json!(ct);
    detail["usd"] = json!(cost_usd(provider, pt, ct));
    gw.audit(format!("{title} · {latency}ms"), subject, detail)
        .await;

    let mut r = Response::new(Body::from(bytes));
    *r.status_mut() = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    r.headers_mut()
        .insert("content-type", HeaderValue::from_static("application/json"));
    for (k, v) in &routed_headers {
        set_header(&mut r, k, v);
    }
    r
}

fn set_header(r: &mut Response, k: &'static str, v: &str) {
    if let Ok(v) = HeaderValue::from_str(v) {
        r.headers_mut().insert(k, v);
    }
}
