//! The control-plane HTTP API (`intelos api`), specified in
//! `docs/CONTROL_API.md`.
//!
//! This is separate from the inference gateway on purpose: a client allowed
//! to send inference requests cannot repoint a deployment. Reads return the
//! same JSON as the CLI's `--format json`. Writes go through
//! [`crate::control`], so they obey exactly the CLI's rules, and they need
//! the operator token: with no token configured, the API is read-only.
//!
//! `intelos.toml` is re-read for every request, so a change on disk is seen
//! at once, and a write is checked against the policy as it is now (which
//! must be the approved one).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::control::{self, Outcome, Refusal};
use crate::ledger;
use crate::posture;
use crate::router;
use crate::workspace::{parse_duration, Workspace};

/// Environment variable holding the operator token.
pub const TOKEN_ENV: &str = "INTELOS_API_TOKEN";
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8788";
const MAX_LOG_LIMIT: usize = 1000;
const MAX_ACTOR_LEN: usize = 120;

pub struct Api {
    root: PathBuf,
    token: Option<String>,
    /// Serialises writes, so two deploys cannot both pass their checks
    /// against the same state and then both append.
    write_lock: tokio::sync::Mutex<()>,
}

impl Api {
    /// `token`: the operator token; `None` makes the API read-only.
    pub fn new(root: PathBuf, token: Option<String>) -> Result<Arc<Self>> {
        if token.as_deref().is_some_and(|t| t.len() < 16) {
            bail!("{TOKEN_ENV} is too short; use at least 16 random characters");
        }
        // Fail at start, not on the first request, if the workspace is broken.
        Workspace::find(Some(&root), &root)?;
        Ok(Arc::new(Self {
            root,
            token,
            write_lock: tokio::sync::Mutex::new(()),
        }))
    }

    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/api/v1/health", get(health))
            .route("/api/v1/status", get(status))
            .route("/api/v1/records", get(records))
            .route("/api/v1/records/{seq}", get(record))
            .route("/api/v1/verify", get(verify))
            .route("/api/v1/models", get(models))
            .route("/api/v1/deployments", get(deployments).post(deploy))
            .route("/api/v1/deployments/{alias}/rollback", post(rollback))
            .route("/api/v1/usage", get(usage))
            .route("/api/v1/policy", get(policy))
            .route("/api/v1/route", get(route))
            .fallback(|| async { err(StatusCode::NOT_FOUND, "not_found", "no such endpoint") })
            .with_state(self.clone())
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

    /// Reload the workspace and run `f` on a blocking thread.
    async fn with_ws<T, F>(self: &Arc<Self>, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(Workspace) -> Result<T> + Send + 'static,
    {
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || f(Workspace::find(Some(&root), &root)?))
            .await
            .context("worker thread failed")?
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn err(status: StatusCode, kind: &str, message: impl Into<String>) -> Response {
    (
        status,
        Json(json!({"error": {"type": kind, "message": message.into()}})),
    )
        .into_response()
}

fn internal(e: anyhow::Error) -> Response {
    crate::log(format_args!("intelos api: {e:#}"));
    err(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        format!("{e:#}"),
    )
}

fn unauthorized() -> Response {
    err(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "missing or wrong bearer token",
    )
}

/// Run a read: check the token, reload the workspace, map errors.
async fn read<F>(api: &Arc<Api>, headers: &HeaderMap, f: F) -> Response
where
    F: FnOnce(Workspace) -> Result<Value> + Send + 'static,
{
    if !api.authorized(headers) {
        return unauthorized();
    }
    match api.with_ws(f).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => match e.downcast_ref::<BadRequest>() {
            Some(b) => err(StatusCode::BAD_REQUEST, "bad_request", b.0.clone()),
            None => match e.downcast_ref::<NotFound>() {
                Some(n) => err(StatusCode::NOT_FOUND, "not_found", n.0.clone()),
                None => internal(e),
            },
        },
    }
}

#[derive(Debug)]
struct BadRequest(String);
impl std::fmt::Display for BadRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for BadRequest {}

#[derive(Debug)]
struct NotFound(String);
impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for NotFound {}

fn bad(msg: impl Into<String>) -> anyhow::Error {
    BadRequest(msg.into()).into()
}

fn duration_param(q: &HashMap<String, String>, key: &str) -> Result<Option<std::time::Duration>> {
    q.get(key)
        .map(|s| parse_duration(s).map_err(|e| bad(format!("{key}: {e:#}"))))
        .transpose()
}

async fn health(State(api): State<Arc<Api>>, headers: HeaderMap) -> Response {
    let writes = api.token.is_some();
    read(&api, &headers, move |ws| {
        Ok(json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "workspace": ws.root.display().to_string(),
            "writes_enabled": writes,
            "records": ws.open_ledger()?.count()?,
        }))
    })
    .await
}

async fn status(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read(&api, &headers, move |ws| {
        let max_age = match duration_param(&q, "max_age")? {
            Some(d) => Some(d),
            None => ws.config.max_age()?,
        };
        let mut p = posture::compute(
            &ws.open_ledger()?,
            &posture::Options {
                max_age,
                ..Default::default()
            },
        )?;
        // Display filter only: `verdict` and `groups` still cover every entry.
        if let Some(src) = q.get("source") {
            crate::evidence::validate_name("source", src).map_err(|e| bad(format!("{e:#}")))?;
            p = p.show_source(src);
        }
        Ok(serde_json::to_value(p)?)
    })
    .await
}

async fn records(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read(&api, &headers, move |ws| {
        let limit = match q.get("limit") {
            Some(l) => l
                .parse::<usize>()
                .map_err(|_| bad("limit must be a positive integer"))?
                .clamp(1, MAX_LOG_LIMIT),
            None => 50,
        };
        let status = q
            .get("status")
            .map(|s| s.parse().map_err(|e| bad(format!("status: {e:#}"))))
            .transpose()?;
        let rows = ws.open_ledger()?.query(&ledger::Query {
            source: q.get("source").cloned(),
            subject: q.get("subject").cloned(),
            kind: q.get("kind").cloned(),
            status,
            limit: Some(limit),
        })?;
        Ok(serde_json::to_value(rows)?)
    })
    .await
}

async fn record(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Path(seq): Path<String>,
) -> Response {
    read(&api, &headers, move |ws| {
        let seq: i64 = seq
            .parse()
            .map_err(|_| bad("record number must be an integer"))?;
        match ws.open_ledger()?.get(seq)? {
            Some(r) => Ok(serde_json::to_value(r)?),
            None => Err(NotFound(format!("no record #{seq}")).into()),
        }
    })
    .await
}

async fn verify(State(api): State<Arc<Api>>, headers: HeaderMap) -> Response {
    read(&api, &headers, |ws| {
        Ok(serde_json::to_value(ws.open_ledger()?.verify()?)?)
    })
    .await
}

async fn models(State(api): State<Arc<Api>>, headers: HeaderMap) -> Response {
    read(&api, &headers, |ws| {
        // No hashing here: reading multi-gigabyte weights on every page view
        // is the CLI's job (`intelos models --hash`).
        Ok(Value::Array(control::models_report(&ws, false)?.0))
    })
    .await
}

async fn deployments(State(api): State<Arc<Api>>, headers: HeaderMap) -> Response {
    read(&api, &headers, |ws| {
        control::deployments_report(&ws.open_ledger()?)
    })
    .await
}

async fn usage(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read(&api, &headers, move |ws| {
        let cutoff = duration_param(&q, "since")?.map(|d| std::time::SystemTime::now() - d);
        control::usage_report(&ws.open_ledger()?, cutoff)
    })
    .await
}

async fn policy(State(api): State<Arc<Api>>, headers: HeaderMap) -> Response {
    read(&api, &headers, |ws| {
        let c = crate::policy::check(
            &ws.open_ledger()?,
            &ws.config,
            &crate::policy::trusted_keys(&[])?,
        )?;
        Ok(serde_json::to_value(c)?)
    })
    .await
}

async fn route(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read(&api, &headers, move |ws| {
        let ev = router::Evidence::load(&ws.open_ledger()?, &control::posture_opts(&ws)?)?;
        let d = router::route(
            &ws.config,
            &ev,
            &router::Request {
                model: q.get("model").cloned(),
                task: q.get("task").cloned(),
                data_class: q.get("class").cloned(),
            },
        )
        .map_err(|e| bad(e.0))?;
        Ok(serde_json::to_value(d)?)
    })
    .await
}

/// What a write records about who asked for it. The actor header is a label
/// the client asserts, not an authenticated identity, and is recorded as such.
fn write_detail(headers: &HeaderMap) -> Value {
    let actor = headers
        .get("x-intelos-actor")
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.chars()
                .filter(|c| !c.is_control())
                .take(MAX_ACTOR_LEN)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty());
    json!({"via": "api", "declared_actor": actor})
}

/// Check the token for a write; with no token configured, writes are off.
fn write_allowed(api: &Api, headers: &HeaderMap) -> Option<Response> {
    if api.token.is_none() {
        return Some(err(
            StatusCode::FORBIDDEN,
            "writes_disabled",
            format!(
                "this API is read-only: start it with {TOKEN_ENV} set to allow deployment changes"
            ),
        ));
    }
    if !api.authorized(headers) {
        return Some(unauthorized());
    }
    None
}

fn outcome_response(o: Outcome) -> Response {
    match o {
        Outcome::Recorded {
            seq,
            title,
            evaluation_seq,
        } => (
            StatusCode::CREATED,
            Json(json!({"outcome": "recorded", "seq": seq, "title": title,
                        "evaluation_seq": evaluation_seq})),
        )
            .into_response(),
        Outcome::Unchanged(m) => {
            Json(json!({"outcome": "unchanged", "message": m})).into_response()
        }
        Outcome::Refused(Refusal::Rule, m) => err(StatusCode::CONFLICT, "refused", m),
        Outcome::Refused(Refusal::NotFound, m) => err(StatusCode::NOT_FOUND, "not_found", m),
        Outcome::Refused(Refusal::BadRequest, m) => err(StatusCode::BAD_REQUEST, "bad_request", m),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeployBody {
    alias: String,
    model: String,
    #[serde(default)]
    task: Option<String>,
}

async fn deploy(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Response {
    if let Some(r) = write_allowed(&api, &headers) {
        return r;
    }
    let b: DeployBody = match serde_json::from_slice(&body) {
        Ok(b) => b,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_request", format!("body: {e}")),
    };
    let extra = write_detail(&headers);
    let _guard = api.write_lock.lock().await;
    match api
        .with_ws(move |ws| {
            control::deploy(
                &ws,
                &b.alias,
                &b.model,
                b.task.as_deref(),
                &control::Waiver::default(),
                &extra,
            )
        })
        .await
    {
        Ok(o) => outcome_response(o),
        Err(e) => internal(e),
    }
}

async fn rollback(
    State(api): State<Arc<Api>>,
    headers: HeaderMap,
    Path(alias): Path<String>,
    body: Bytes,
) -> Response {
    if let Some(r) = write_allowed(&api, &headers) {
        return r;
    }
    // The body is optional. A field that is not understood is refused, never
    // ignored: the caller may have meant to name the deployment to undo.
    let undo = if body.iter().all(u8::is_ascii_whitespace) {
        None
    } else {
        match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Object(m)) if m.is_empty() => None,
            Ok(Value::Object(m)) if m.len() == 1 && m.get("undo").is_some_and(Value::is_i64) => {
                m["undo"].as_i64()
            }
            _ => {
                return err(
                    StatusCode::BAD_REQUEST,
                    "bad_request",
                    "body must be empty, {} or {\"undo\": SEQ}",
                )
            }
        }
    };
    let extra = write_detail(&headers);
    let _guard = api.write_lock.lock().await;
    match api
        .with_ws(move |ws| control::rollback(&ws, &alias, undo, &extra))
        .await
    {
        Ok(o) => outcome_response(o),
        Err(e) => internal(e),
    }
}

/// Bind and serve until Ctrl-C. Refuses a non-loopback address without a token.
pub async fn serve(api: Arc<Api>, listen: &str) -> Result<()> {
    let addr: SocketAddr = listen.parse().context("--listen must be HOST:PORT")?;
    if !addr.ip().is_loopback() && api.token.is_none() {
        bail!("refusing to listen on {addr} without authentication: set {TOKEN_ENV}");
    }
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    crate::log(format_args!(
        "intelos control API on http://{}/api/v1  (workspace {}, writes {})",
        listener.local_addr()?,
        api.root.display(),
        if api.token.is_some() {
            "enabled with token"
        } else {
            "disabled: set INTELOS_API_TOKEN"
        }
    ));
    axum::serve(listener, api.router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
