//! CodeProof adapter: reads `.codeproof/report.json` (schema 0.4 to 0.8).
//!
//! The adapter reads fields leniently by name, so a report with another
//! `schema_version` is still recorded, but it cannot pass: a field that was
//! renamed or changed its meaning would go unnoticed. The adapter does not
//! recompute CodeProof's `proof_hash`; for cryptographic and freshness checks
//! it calls `codeproof check-proof`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::evidence::{sha256_hex, source, NewRecord, Status};

pub const KIND: &str = "verification";

/// Report schemas read here: 0.4 to 0.8, any patch version.
const SCHEMA_MINORS: std::ops::RangeInclusive<u64> = 4..=8;

/// Whether `schema_version` is one this adapter reads (`0.MINOR.PATCH`).
fn known_schema(v: Option<&Value>) -> bool {
    let Some(v) = v.and_then(Value::as_str) else {
        return false;
    };
    let parts: Vec<Option<u64>> = v.split('.').map(|p| p.parse().ok()).collect();
    matches!(parts[..], [Some(0), Some(minor), Some(_)] if SCHEMA_MINORS.contains(&minor))
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Override the subject (default: the report's `project_name`).
    pub subject: Option<String>,
    /// Run `codeproof check-proof` (digest, freshness, signature) and fold its
    /// result into the record. On by default in the CLI and MCP server: a
    /// report that fails it cannot pass. When off, the record says so.
    pub check_proof: bool,
    /// Public key for `check-proof --verify-key`.
    pub verify_key: Option<PathBuf>,
    /// Path of the `codeproof` binary (default: `codeproof` on PATH, or `$INTELOS_CODEPROOF`).
    pub binary: Option<PathBuf>,
    /// An approved `codeproof.toml` kept outside the project. `check-proof
    /// --config` then fails unless the report was produced under exactly this
    /// configuration, so an agent that edits the project's own `codeproof.toml`
    /// (for example to replace `test_command` with one that prints fake
    /// PASSED lines) cannot produce a passing record.
    pub approved_config: Option<PathBuf>,
}

/// Find the report: a JSON file, or a project directory containing `.codeproof/report.json`.
pub fn locate(path: &Path) -> Result<PathBuf> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let candidate = path.join(".codeproof").join("report.json");
    if candidate.is_file() {
        return Ok(candidate);
    }
    bail!(
        "no CodeProof report at {} (expected a report.json or a project with .codeproof/report.json; run `codeproof verify` first)",
        path.display()
    )
}

pub fn ingest(path: &Path, opts: &Options) -> Result<NewRecord> {
    let report_path = locate(path)?;
    let raw = std::fs::read(&report_path)
        .with_context(|| format!("reading {}", report_path.display()))?;
    let mut record = from_report_bytes(&raw, opts.subject.as_deref())?;
    let integrity;
    if opts.check_proof {
        let project_root = report_path
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let check = run_check_proof(&project_root, opts)?;
        if let Value::Object(map) = &mut record.detail {
            map.insert("check_proof".into(), check.detail.clone());
        }
        integrity = if check.ok { "ok" } else { "failed" };
        if !check.ok {
            // The report itself may say pass, but it is stale or was edited:
            // the evidence no longer stands.
            record.status = Status::combine(record.status, Status::Inconclusive);
            record.title = format!("{} · check-proof failed", record.title);
        }
    } else {
        integrity = "skipped";
        if let Value::Object(map) = &mut record.detail {
            map.insert("check_proof".into(), json!({"skipped": true}));
        }
        // Unverified evidence cannot pass (docs/INTEGRATION_SPEC.md §3 rule 2);
        // a FAIL stays a fail.
        record.status = Status::combine(record.status, Status::Inconclusive);
        record.title = format!("{} · integrity not checked", record.title);
    }
    // The verdict depends on the report and on this check, so both identify
    // the record: the same report whose check now fails is new evidence.
    record.payload_sha256 =
        sha256_hex(&[&raw[..], b"\0check-proof=", integrity.as_bytes()].concat());
    Ok(record)
}

/// Normalize a CodeProof report. `raw` is the exact file content (hashed for dedupe).
pub fn from_report_bytes(raw: &[u8], subject: Option<&str>) -> Result<NewRecord> {
    let report: Value =
        serde_json::from_slice(raw).context("CodeProof report is not valid JSON")?;
    let obj = report
        .as_object()
        .context("CodeProof report is not a JSON object")?;
    if !obj.contains_key("verdict") || !obj.contains_key("proof_hash") {
        bail!("this does not look like a CodeProof report (no verdict / proof_hash)");
    }

    let verdict_raw = str_field(obj, "verdict").unwrap_or("inconclusive");
    let schema_ok = known_schema(obj.get("schema_version"));
    let status = match verdict_raw {
        "pass" if schema_ok => Status::Pass,
        "fail" => Status::Fail,
        _ => Status::Inconclusive,
    };
    let project = str_field(obj, "project_name").unwrap_or("unknown-project");
    let subject = subject
        .map(str::to_string)
        .unwrap_or_else(|| project.to_string());

    // Requirements: keep the identifying fields and the evidence strength.
    let mut req_counts: BTreeMap<String, u64> = BTreeMap::new();
    let requirements: Vec<Value> = arr_field(obj, "requirements")
        .iter()
        .map(|r| {
            let st = r
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            *req_counts.entry(st.clone()).or_default() += 1;
            json!({
                "id": r.get("id").cloned().unwrap_or(Value::Null),
                "title": r.get("title").cloned().unwrap_or(Value::Null),
                "criticality": r.get("criticality").cloned().unwrap_or(Value::Null),
                "status": st,
                "evidence_level": r.get("evidence_level").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let verified = req_counts.get("verified").copied().unwrap_or(0);

    let mut by_severity: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_rule: BTreeMap<String, u64> = BTreeMap::new();
    for f in arr_field(obj, "findings") {
        let sev = f
            .get("severity")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        *by_severity.entry(sev.to_string()).or_default() += 1;
        if let Some(kind) = f.get("kind") {
            let k = match kind {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            *by_rule.entry(k).or_default() += 1;
        }
    }

    let mutation = obj.get("mutation").filter(|m| !m.is_null()).map(|m| {
        let killed = m.get("killed").and_then(Value::as_u64).unwrap_or(0);
        let survived = m.get("survived").and_then(Value::as_u64).unwrap_or(0);
        let score = if killed + survived > 0 {
            Some(killed as f64 / (killed + survived) as f64)
        } else {
            None
        };
        json!({ "killed": killed, "survived": survived, "score": score })
    });

    let signature = obj.get("signature").filter(|s| !s.is_null());
    let trust_score = obj.get("trust_score").and_then(Value::as_u64);
    let findings_total: u64 = by_severity.values().sum();

    let title = format!(
        "CodeProof {} · {} · {}/{} requirements verified · {} findings{}{}",
        verdict_raw.to_ascii_uppercase(),
        project,
        verified,
        requirements.len(),
        findings_total,
        trust_score
            .map(|s| format!(" · score {s}"))
            .unwrap_or_default(),
        if schema_ok {
            String::new()
        } else {
            format!(
                " · report schema {} is not known to this intelos",
                str_field(obj, "schema_version").unwrap_or("(missing)")
            )
        },
    );

    let detail = json!({
        "schema_version": obj.get("schema_version"),
        "tool_version": obj.get("tool_version"),
        "generated_at": obj.get("generated_at"),
        "project_name": project,
        "root_path": obj.get("root_path"),
        "git_commit": obj.get("git_commit"),
        "diff_base": obj.get("diff_base"),
        "source_tree_hash": obj.get("source_tree_hash"),
        "proof_hash": obj.get("proof_hash"),
        "signed": signature.is_some(),
        "signature_key_id": signature.and_then(|s| s.get("key_id")).cloned(),
        "verdict": verdict_raw,
        "trust_score": trust_score,
        "requirements": requirements,
        "requirement_counts": req_counts,
        "findings_by_severity": by_severity,
        "findings_by_rule": by_rule,
        "mutation": mutation,
        "threshold_failures": obj.get("threshold_failures"),
        "inconclusive_gates": obj.get("inconclusive_gates"),
        "limitations": obj.get("limitations"),
    });

    Ok(NewRecord {
        source: source::CODEPROOF.into(),
        subject,
        kind: KIND.into(),
        status,
        title,
        detail: strip_nulls(detail),
        payload_sha256: sha256_hex(raw),
    })
}

pub struct CheckProof {
    pub ok: bool,
    pub detail: Value,
}

fn run_check_proof(project_root: &Path, opts: &Options) -> Result<CheckProof> {
    let bin = opts
        .binary
        .clone()
        .or_else(|| std::env::var_os("INTELOS_CODEPROOF").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("codeproof"));
    let mut cmd = Command::new(&bin);
    cmd.arg("--color")
        .arg("never")
        .arg("check-proof")
        .arg(project_root);
    if let Some(key) = &opts.verify_key {
        // --require-signature (CodeProof 0.8+) also rejects an unsigned report;
        // --verify-key alone only checks a signature that is present.
        cmd.arg("--verify-key").arg(key).arg("--require-signature");
    }
    if let Some(cfg) = &opts.approved_config {
        cmd.arg("--config").arg(cfg);
    }
    let out = cmd.output().with_context(|| {
        format!(
            "running `{} check-proof` (is CodeProof installed? set INTELOS_CODEPROOF)",
            bin.display()
        )
    })?;
    let code = out.status.code();
    let tail = |b: &[u8]| {
        let s = String::from_utf8_lossy(b);
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(20)..].join("\n")
    };
    Ok(CheckProof {
        ok: code == Some(0),
        detail: json!({
            "exit_code": code,
            "verify_key": opts.verify_key.as_ref().map(|p| p.display().to_string()),
            "approved_config": opts.approved_config.as_ref().map(|p| p.display().to_string()),
            "approved_config_sha256": opts.approved_config.as_ref()
                .and_then(|p| std::fs::read(p).ok())
                .map(|b| sha256_hex(&b)),
            "stdout_tail": tail(&out.stdout),
            "stderr_tail": tail(&out.stderr),
        }),
    })
}

/// Current `git rev-parse HEAD` of `dir`, if it is a git checkout.
pub fn git_head(dir: &Path) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn str_field<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str)
}

fn arr_field<'a>(obj: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    obj.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub(crate) fn strip_nulls(v: Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, strip_nulls(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(strip_nulls).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"{
        "schema_version": "0.8.0", "tool_version": "0.8.0", "generated_at": "2026-12-08T10:00:00Z",
        "project_name": "demo-auth", "root_path": "/tmp/demo-auth", "git_commit": null,
        "source_tree_hash": "abc", "proof_hash": "def", "signature": null,
        "verdict": "fail", "trust_score": 0, "files_scanned": 6, "test_cases_found": 5,
        "findings": [
            {"kind": "placeholder_impl", "severity": "critical", "file": "src/auth.rs", "line": 3},
            {"kind": "skipped_test", "severity": "high", "file": "src/auth.rs", "line": 9}
        ],
        "requirements": [
            {"id": "AUTH-1", "title": "login", "criticality": "critical", "status": "verified", "evidence_level": "tested"},
            {"id": "AUTH-2", "title": "lockout", "criticality": "high", "status": "not_tested", "evidence_level": "none"}
        ],
        "mutation": {"killed": 3, "survived": 3, "tested": 6},
        "threshold_failures": ["mutation score 50% < 80%"], "inconclusive_gates": [], "limitations": []
    }"#;

    #[test]
    fn normalizes_a_failing_report() {
        let r = from_report_bytes(REPORT.as_bytes(), None).unwrap();
        assert_eq!(r.source, "codeproof");
        assert_eq!(r.subject, "demo-auth");
        assert_eq!(r.status, Status::Fail);
        assert!(r.title.contains("1/2 requirements verified"), "{}", r.title);
        assert_eq!(r.detail["findings_by_severity"]["critical"], 1);
        assert_eq!(r.detail["findings_by_rule"]["placeholder_impl"], 1);
        assert_eq!(r.detail["mutation"]["score"], 0.5);
        assert_eq!(r.detail["signed"], false);
        assert!(r.detail.get("git_commit").is_none(), "nulls are stripped");
    }

    #[test]
    fn unknown_verdict_is_inconclusive_never_pass() {
        let raw = REPORT.replace("\"verdict\": \"fail\"", "\"verdict\": \"weird\"");
        assert_eq!(
            from_report_bytes(raw.as_bytes(), None).unwrap().status,
            Status::Inconclusive
        );
    }

    #[test]
    fn unknown_report_schema_never_passes() {
        let pass = REPORT.replace("\"verdict\": \"fail\"", "\"verdict\": \"pass\"");
        let with = |raw: &str, v: &str| {
            let raw = raw.replace("\"schema_version\": \"0.8.0\",", v);
            from_report_bytes(raw.as_bytes(), None).unwrap()
        };
        for v in ["0.4.0", "0.8.0", "0.8.3"] {
            let r = with(&pass, &format!("\"schema_version\": \"{v}\","));
            assert_eq!(r.status, Status::Pass, "{v}");
        }
        for v in [
            "",
            "\"schema_version\": null,",
            "\"schema_version\": 0.8,",
            "\"schema_version\": \"0.3.0\",",
            "\"schema_version\": \"0.9.0\",",
            "\"schema_version\": \"1.0.0\",",
            "\"schema_version\": \"0.8\",",
            "\"schema_version\": \"acme-report/7\",",
        ] {
            let r = with(&pass, v);
            assert_eq!(r.status, Status::Inconclusive, "{v}");
            assert!(r.title.contains("is not known"), "{}", r.title);
            // Only a pass is withheld; a failure still counts.
            assert_eq!(with(REPORT, v).status, Status::Fail, "{v}");
        }
    }

    #[test]
    fn rejects_non_reports() {
        assert!(from_report_bytes(br#"{"hello": 1}"#, None).is_err());
        assert!(from_report_bytes(b"not json", None).is_err());
    }

    #[test]
    fn subject_override() {
        assert_eq!(
            from_report_bytes(REPORT.as_bytes(), Some("svc"))
                .unwrap()
                .subject,
            "svc"
        );
    }
}
