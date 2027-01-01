//! MCP server (JSON-RPC 2.0 over stdio, one message per line).
//!
//! One endpoint for coding agents to ask what is true across every tool.
//! Read-only by default; the ingest and record tools need `--allow-write`, and
//! ingest paths are confined to the workspace unless `--allow-any-path`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

use crate::adapters::{codeproof, neuralsurgeon};
use crate::evidence::{sha256_hex, validate_name, NewRecord, Status};
use crate::ledger::{Ledger, Query};
use crate::posture::{self, Requirement};
use crate::workspace::{parse_duration, Workspace};

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, Default)]
pub struct McpConfig {
    pub allow_write: bool,
    pub allow_any_path: bool,
}

pub struct Server {
    ws: Workspace,
    ledger: Ledger,
    cfg: McpConfig,
}

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "posture",
            "description": "Current verdict for every subject across CodeProof, NeuralSurgeon, ComputeMesh and other sources: the newest evidence per subject, with stale evidence downgraded to inconclusive. `verdict` covers operational evidence only; Chronos simulation evidence is in `groups.simulation` with its own verdict and never makes the operational verdict pass or fail. Start here.",
            "inputSchema": {"type": "object", "properties": {
                "max_age": {"type": "string", "description": "Treat evidence older than this as stale, e.g. '7d'. Defaults to the workspace config."},
                "source": {"type": "string", "description": "Show only this source's entries. Display only: verdicts still cover every entry."}
            }},
            "write": false
        }),
        json!({
            "name": "gate",
            "description": "Evaluate release requirements (SOURCE or SOURCE/SUBJECT; every matching subject's latest evidence must pass). Returns pass, fail or inconclusive with reasons. Without requirements, uses the workspace config, then the operational verdict (simulation evidence counts only when required explicitly, e.g. chronos).",
            "inputSchema": {"type": "object", "properties": {
                "require": {"type": "array", "items": {"type": "string"}},
                "max_age": {"type": "string"}
            }},
            "write": false
        }),
        json!({
            "name": "query_ledger",
            "description": "List evidence records, newest first, filtered by source, subject, kind or status.",
            "inputSchema": {"type": "object", "properties": {
                "source": {"type": "string"}, "subject": {"type": "string"}, "kind": {"type": "string"},
                "status": {"type": "string", "enum": ["pass", "fail", "inconclusive", "info"]},
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
            }},
            "write": false
        }),
        json!({
            "name": "get_record",
            "description": "One evidence record with its full detail (requirements, findings, job output) and hashes.",
            "inputSchema": {"type": "object", "properties": {"seq": {"type": "integer"}}, "required": ["seq"]},
            "write": false
        }),
        json!({
            "name": "verify_ledger",
            "description": "Recompute the ledger's hash chain and report whether any record was modified, removed or reordered. Returns the head hash.",
            "inputSchema": {"type": "object", "properties": {}},
            "write": false
        }),
        json!({
            "name": "ingest_codeproof",
            "description": "Record a CodeProof report (a report.json, or a project directory with .codeproof/report.json). Runs `codeproof check-proof` first unless check_proof is false; a report that fails it cannot pass.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"}, "subject": {"type": "string"},
                "check_proof": {"type": "boolean", "default": true}
            }, "required": ["path"]},
            "write": true
        }),
        json!({
            "name": "ingest_neuralsurgeon",
            "description": "Record NeuralSurgeon training runs (a run directory, or a directory of runs).",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"},
                "fail_on": {"type": "string", "enum": ["info", "warning", "error", "never"]}
            }, "required": ["path"]},
            "write": true
        }),
        json!({
            "name": "record_evidence",
            "description": "Record a piece of evidence from any other source (for example AegisQ or a custom check). The newest result about a source, subject and kind counts; reporting the same one twice in a row records it once.",
            "inputSchema": {"type": "object", "properties": {
                "source": {"type": "string"}, "subject": {"type": "string"}, "kind": {"type": "string"},
                "status": {"type": "string", "enum": ["pass", "fail", "inconclusive", "info"]},
                "title": {"type": "string"}, "detail": {"type": "object"}
            }, "required": ["source", "subject", "kind", "status", "title"]},
            "write": true
        }),
    ]
}

impl Server {
    pub fn new(ws: Workspace, cfg: McpConfig) -> Result<Self> {
        let ledger = ws.open_ledger()?;
        Ok(Self { ws, ledger, cfg })
    }

    /// Serve until stdin closes.
    pub fn serve(&mut self, input: impl BufRead, mut output: impl Write) -> Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let response = match serde_json::from_str::<Value>(&line) {
                Ok(req) => self.handle(&req),
                Err(e) => Some(
                    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}}),
                ),
            };
            if let Some(resp) = response {
                writeln!(output, "{}", serde_json::to_string(&resp)?)?;
                output.flush()?;
            }
        }
        Ok(())
    }

    /// Handle one JSON-RPC message. Notifications (no id) get no response.
    pub fn handle(&mut self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned()?;
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));
        let result: std::result::Result<Value, (i64, String)> = match method {
            "initialize" => {
                let requested = params.get("protocolVersion").and_then(Value::as_str);
                let version = SUPPORTED_PROTOCOL_VERSIONS
                    .iter()
                    .find(|v| Some(**v) == requested)
                    .unwrap_or(&SUPPORTED_PROTOCOL_VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "intelligenceos", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Intelligence OS keeps a tamper-evident ledger of evidence from CodeProof, NeuralSurgeon, ComputeMesh and other tools. Call `posture` first to see what currently passes, fails or is unknown."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.visible_tools()})),
            "tools/call" => Ok(self.call_tool(&params)),
            other => Err((-32601, format!("Method not found: {other}"))),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        })
    }

    fn visible_tools(&self) -> Vec<Value> {
        tool_definitions()
            .into_iter()
            .filter(|t| self.cfg.allow_write || t["write"] == false)
            .map(|mut t| {
                let write = t["write"] == true;
                if let Value::Object(m) = &mut t {
                    m.remove("write");
                    m.insert(
                        "annotations".into(),
                        json!({"readOnlyHint": !write, "destructiveHint": false}),
                    );
                }
                t
            })
            .collect()
    }

    fn call_tool(&mut self, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        match self.dispatch(name, &args) {
            Ok(v) => json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}],
                "structuredContent": v,
                "isError": false
            }),
            Err(e) => {
                json!({"content": [{"type": "text", "text": format!("error: {e:#}")}], "isError": true})
            }
        }
    }

    fn dispatch(&mut self, name: &str, args: &Value) -> Result<Value> {
        let is_write = tool_definitions()
            .iter()
            .any(|t| t["name"] == name && t["write"] == true);
        if is_write && !self.cfg.allow_write {
            bail!("{name} writes to the ledger; start the server with `intelos mcp --allow-write`");
        }
        match name {
            "posture" => {
                let mut p = self.posture(args)?;
                if let Some(src) = args.get("source").and_then(Value::as_str) {
                    crate::evidence::validate_name("source", src)?;
                    p = p.show_source(src);
                }
                Ok(serde_json::to_value(p)?)
            }
            "gate" => {
                let p = self.posture(args)?;
                let reqs: Vec<Requirement> = match args.get("require").and_then(Value::as_array) {
                    Some(list) => list
                        .iter()
                        .map(|v| v.as_str().unwrap_or("").parse())
                        .collect::<Result<_>>()?,
                    None => self.ws.config.requirements()?,
                };
                Ok(serde_json::to_value(posture::gate(&p, &reqs))?)
            }
            "query_ledger" => {
                let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
                let q = Query {
                    source: s("source"),
                    subject: s("subject"),
                    kind: s("kind"),
                    status: s("status").map(|v| v.parse()).transpose()?,
                    limit: Some(
                        args.get("limit")
                            .and_then(Value::as_u64)
                            .map(|n| n as usize)
                            .unwrap_or(20)
                            .clamp(1, MAX_LIMIT),
                    ),
                };
                // Summaries only; get_record returns the full detail.
                let rows: Vec<Value> = self
                    .ledger
                    .query(&q)?
                    .into_iter()
                    .map(|r| json!({"seq": r.seq, "recorded_at": r.recorded_at, "source": r.record.source, "subject": r.record.subject, "kind": r.record.kind, "status": r.record.status, "title": r.record.title}))
                    .collect();
                Ok(json!({"records": rows}))
            }
            "get_record" => {
                let seq = args
                    .get("seq")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow!("seq (integer) is required"))?;
                let r = self
                    .ledger
                    .get(seq)?
                    .ok_or_else(|| anyhow!("no record #{seq}"))?;
                Ok(serde_json::to_value(r)?)
            }
            "verify_ledger" => Ok(serde_json::to_value(self.ledger.verify()?)?),
            "ingest_codeproof" => {
                let path = self.confined_path(args)?;
                let opts = codeproof::Options {
                    subject: args
                        .get("subject")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    check_proof: args
                        .get("check_proof")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    // Only the workspace config can name the approved policy;
                    // the agent calling this tool cannot supply its own.
                    approved_config: self.ws.approved_codeproof_config(),
                    ..Default::default()
                };
                let reading = codeproof::ingest(&path, &opts)?;
                let a = self.ledger.append_readings(vec![reading], None)?;
                Ok(appended(&a[0]))
            }
            "ingest_neuralsurgeon" => {
                let path = self.confined_path(args)?;
                let fail_on = args
                    .get("fail_on")
                    .and_then(Value::as_str)
                    .unwrap_or("warning")
                    .parse()?;
                let (runs, res) = neuralsurgeon::ingest(&mut self.ledger, &path, fail_on)?;
                res?;
                Ok(json!({"records": runs.iter().map(appended).collect::<Vec<_>>()}))
            }
            "record_evidence" => {
                let s = |k: &str| {
                    args.get(k)
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .ok_or_else(|| anyhow!("{k} is required"))
                };
                let (source, subject, kind, title) =
                    (s("source")?, s("subject")?, s("kind")?, s("title")?);
                validate_name("source", &source)?;
                validate_name("kind", &kind)?;
                let status: Status = s("status")?.parse()?;
                let detail = args.get("detail").cloned().unwrap_or(json!({}));
                let payload = serde_json::to_vec(args)?;
                // Reported just now, like a reading: see `append_readings`.
                let new = NewRecord {
                    source,
                    subject,
                    kind,
                    status,
                    title,
                    detail,
                    payload_sha256: sha256_hex(&payload),
                };
                let a = self.ledger.append_readings(vec![new], None)?;
                Ok(appended(&a[0]))
            }
            other => bail!("unknown tool {other:?}"),
        }
    }

    fn posture(&self, args: &Value) -> Result<posture::Posture> {
        let max_age = match args.get("max_age").and_then(Value::as_str) {
            Some(s) => Some(parse_duration(s)?),
            None => self.ws.config.max_age()?,
        };
        posture::compute(
            &self.ledger,
            &posture::Options {
                max_age,
                ..Default::default()
            },
        )
    }

    /// Resolve `path` against the workspace root and keep it inside unless allowed.
    fn confined_path(&self, args: &Value) -> Result<PathBuf> {
        let raw = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("path is required"))?;
        let p = Path::new(raw);
        let joined = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.ws.root.join(p)
        };
        let canon = joined
            .canonicalize()
            .map_err(|e| anyhow!("{}: {e}", joined.display()))?;
        if !self.cfg.allow_any_path && !canon.starts_with(&self.ws.root) {
            bail!("{} is outside the workspace {}; start the server with --allow-any-path to allow it", canon.display(), self.ws.root.display());
        }
        Ok(canon)
    }
}
/// What a tool that records evidence answers. `superseded_by` is set when this artifact was
/// recorded before and newer evidence counts instead.
fn appended(a: &crate::ledger::Appended) -> Value {
    json!({"seq": a.record.seq, "duplicate": a.duplicate, "superseded_by": a.superseded_by,
           "status": a.record.record.status, "title": a.record.record.title})
}
