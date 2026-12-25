//! Sandbox adapter: imports the broker's evidence export into the ledger.
//!
//! `broker evidence` (`broker.evidence/v1`) summarises each broker session
//! from the broker's hash-chained audit log: ids, policy and restriction
//! digests, decision counts by reason, hosts, MCP tools, approvals and
//! credential ids. It never carries a credential value, a request or
//! response body, or tool arguments; this adapter copies only the fields it
//! names below, so anything the broker adds later is not imported until it
//! is reviewed here.
//!
//! `broker capabilities --json` describes the host: contract versions,
//! sandbox layers and which limits are enforced. Limits the broker reports
//! as `unsupported` are listed as such, never as enforced.
//!
//! Statuses: an exec session that succeeded is `pass`; one that failed,
//! timed out, expired or was cancelled is `fail`; a refusal, an error or an
//! unverified audit chain is `inconclusive`; agent and MCP-server sessions
//! are `info` (a deny is enforcement, not a failure).

use std::path::PathBuf;
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::evidence::{sha256_hex, source, NewRecord, Status};

pub const SESSION_KIND: &str = "sandbox_session";
pub const HOST_KIND: &str = "sandbox_host";
pub const EVIDENCE_VERSION: &str = "broker.evidence/v1";
pub const EXEC_VERSION: &str = "broker.exec/v1";

/// Session fields imported from `broker.evidence/v1`; nothing else is kept.
const SESSION_FIELDS: &[&str] = &[
    "session_id",
    "kind",
    "task",
    "agent",
    "agent_sha256",
    "enduser",
    "sandbox",
    "profile",
    "started",
    "ended",
    "refused",
    "exit",
    "execution",
    "grants",
    "credentials",
    "restrictions",
    "decisions",
    "hosts",
    "mcp_tools",
    "credential_uses",
    "approvals",
    "kernel_denials",
    "labels",
];

/// Host fields imported from `broker capabilities --json`.
const HOST_FIELDS: &[&str] = &[
    "contract_versions",
    "broker_version",
    "backend",
    "isolation",
    "os",
    "arch",
    "layers",
    "limits",
    "policy_digest",
];

fn binary() -> PathBuf {
    std::env::var_os("INTELOS_BROKER")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("broker"))
}

fn broker_json(args: &[&str]) -> Result<Value> {
    let bin = binary();
    let out = Command::new(&bin).args(args).output().with_context(|| {
        format!(
            "running `{}` (is the Sandbox broker installed? set INTELOS_BROKER)",
            bin.display()
        )
    })?;
    if !out.status.success() {
        bail!(
            "`broker {}` failed ({}): {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    serde_json::from_slice(&out.stdout).with_context(|| format!("`broker {}`", args.join(" ")))
}

/// Run the broker and build the records for its host and latest sessions.
pub fn import(limit: usize) -> Result<Vec<NewRecord>> {
    let caps = broker_json(&["capabilities", "--json"])?;
    let evidence = broker_json(&["evidence", "--limit", &limit.to_string()])?;
    let mut records = vec![host_record(&caps)?];
    records.extend(session_records(&evidence)?);
    Ok(records)
}

fn pick(v: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .filter_map(|k| v.get(*k).map(|x| ((*k).to_string(), x.clone())))
            .collect::<Map<_, _>>(),
    )
}

fn payload_hash(detail: &Value) -> String {
    sha256_hex(serde_json::to_string(detail).unwrap_or_default().as_bytes())
}

/// The host record: which contract and sandbox layers this broker offers,
/// and which limits it enforces and which it does not.
pub fn host_record(caps: &Value) -> Result<NewRecord> {
    if caps["version"].as_str() != Some(EXEC_VERSION) {
        bail!("broker capabilities are not {EXEC_VERSION}");
    }
    let mut detail = pick(caps, HOST_FIELDS);
    let (mut enforced, mut unsupported) = (Vec::new(), Vec::new());
    if let Some(limits) = caps["limits"].as_object() {
        for (name, how) in limits {
            match how.as_str() {
                Some("unsupported") | None => unsupported.push(name.clone()),
                Some(_) => enforced.push(name.clone()),
            }
        }
    }
    detail["limits_enforced"] = json!(enforced);
    detail["limits_unsupported"] = json!(unsupported);
    let layers_ok = caps["layers"].as_array().is_some_and(|ls| {
        !ls.is_empty()
            && ls
                .iter()
                .all(|l| l["required"].as_bool() == Some(false) || l["ok"].as_bool() == Some(true))
    });
    let status = if layers_ok {
        Status::Info
    } else {
        Status::Inconclusive
    };
    let subject = format!(
        "broker:{}-{}",
        caps["os"].as_str().unwrap_or("unknown"),
        caps["arch"].as_str().unwrap_or("unknown")
    );
    let title = format!(
        "Sandbox broker {} · {} · {}",
        caps["broker_version"].as_str().unwrap_or("?"),
        caps["backend"].as_str().unwrap_or("?"),
        if layers_ok {
            "every required sandbox layer up"
        } else {
            "a required sandbox layer is missing: launches are refused"
        }
    );
    Ok(NewRecord {
        source: source::SANDBOX.into(),
        subject,
        kind: HOST_KIND.into(),
        status,
        title,
        payload_sha256: payload_hash(&detail),
        detail,
    })
}

/// One record per session in a `broker.evidence/v1` export.
pub fn session_records(evidence: &Value) -> Result<Vec<NewRecord>> {
    if evidence["version"].as_str() != Some(EVIDENCE_VERSION) {
        bail!("broker evidence is not {EVIDENCE_VERSION}");
    }
    let verified = evidence["audit"]["verified"].as_bool() == Some(true);
    let sessions = evidence["sessions"]
        .as_array()
        .context("broker evidence has no session list")?;
    Ok(sessions
        .iter()
        .map(|s| session_record(s, verified))
        .collect())
}

fn session_record(s: &Value, audit_verified: bool) -> NewRecord {
    let mut detail = pick(s, SESSION_FIELDS);
    detail["audit_verified"] = json!(audit_verified);
    let kind = s["kind"].as_str().unwrap_or("unknown");
    let x = &s["execution"];
    let state = x["state"].as_str();
    // The broker logs a start before it launches. When it then refuses, the
    // session has a start and a refusal but no end and no state.
    let refused = !s["refused"].is_null();
    let status = if !audit_verified {
        Status::Inconclusive
    } else {
        match (kind, state) {
            ("exec", Some("failed" | "timed_out" | "expired" | "cancelled")) => Status::Fail,
            _ if refused => Status::Inconclusive,
            ("exec", Some("succeeded")) => Status::Pass,
            ("exec", Some(_)) | ("refused", _) => Status::Inconclusive,
            _ => Status::Info,
        }
    };
    let subject = match (
        x["workspace_id"].as_str(),
        x["workload_id"].as_str(),
        x["attempt_id"].as_str(),
    ) {
        (Some(w), Some(l), Some(a)) => format!("exec:{w}/{l}/{a}"),
        _ => s["task"]
            .as_str()
            .or_else(|| s["session_id"].as_str())
            .unwrap_or("unknown-session")
            .to_string(),
    };
    let d = &s["decisions"];
    let what = match (kind, state) {
        (k, _) if refused || k == "refused" => format!(
            "launch refused ({})",
            s["refused"]["reason"].as_str().unwrap_or("no reason")
        ),
        ("exec", Some(st)) => format!("exec {st}"),
        ("exec", None) => "exec running".to_string(),
        (k, _) => format!("{k} session"),
    };
    let title = format!(
        "Sandbox {} · {} · {} · {} allowed, {} denied{}",
        status.as_str().to_ascii_uppercase(),
        subject,
        what,
        d["allowed"].as_u64().unwrap_or(0),
        d["denied"].as_u64().unwrap_or(0),
        if audit_verified {
            ""
        } else {
            " · audit chain NOT verified"
        }
    );
    NewRecord {
        source: source::SANDBOX.into(),
        subject,
        kind: SESSION_KIND.into(),
        status,
        title,
        payload_sha256: payload_hash(&detail),
        detail,
    }
}

#[cfg(test)]
mod tests;
