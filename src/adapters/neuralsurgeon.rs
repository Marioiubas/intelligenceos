//! NeuralSurgeon adapter: reads a run directory (`meta.json` + `findings.json`).
//!
//! Verdict, mirroring `neuralsurgeon check --fail-on`:
//! * any finding at or above `fail_on` severity, or the run raised an error -> `fail`;
//! * no `findings.json` (never analyzed), the run is still running, its status
//!   is one this adapter does not know, or its `format_version` is not the one
//!   read here -> `inconclusive`;
//! * otherwise -> `pass`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use super::codeproof::strip_nulls;
use crate::evidence::{sha256_hex, source, NewRecord, Status};
use crate::ledger::{Appended, Ledger};

pub const KIND: &str = "training_run";
/// The run format read here (NeuralSurgeon docs/FORMAT.md). A run without the
/// field is version 1 by that document.
pub const FORMAT_VERSION: u64 = 1;
/// Findings kept verbatim in the record detail; the rest are counted.
const MAX_FINDINGS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailOn {
    Info,
    Warning,
    Error,
    Never,
}

impl std::str::FromStr for FailOn {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s {
            "info" => FailOn::Info,
            "warning" => FailOn::Warning,
            "error" => FailOn::Error,
            "never" => FailOn::Never,
            _ => bail!("--fail-on must be info, warning, error or never"),
        })
    }
}

impl FailOn {
    fn as_str(self) -> &'static str {
        match self {
            FailOn::Info => "info",
            FailOn::Warning => "warning",
            FailOn::Error => "error",
            FailOn::Never => "never",
        }
    }
    fn fails(self, severity: &str) -> bool {
        let rank = |s: &str| match s {
            "info" => 0,
            "warning" => 1,
            "error" => 2,
            _ => 1, // unknown severities are treated as warnings, not ignored
        };
        match self {
            FailOn::Never => false,
            FailOn::Info => rank(severity) >= 0,
            FailOn::Warning => rank(severity) >= 1,
            FailOn::Error => rank(severity) >= 2,
        }
    }
}

/// Run directories under `path`: `path` itself if it holds `meta.json`, else
/// its direct children that do (a `runs/` directory).
pub fn discover(path: &Path) -> Result<Vec<PathBuf>> {
    if path.join("meta.json").is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.is_dir() {
        bail!("{} is not a NeuralSurgeon run directory", path.display());
    }
    let mut runs: Vec<(String, PathBuf)> = std::fs::read_dir(path)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("meta.json").is_file())
        .map(|p| (created(&p), p))
        .collect();
    if runs.is_empty() {
        bail!(
            "no NeuralSurgeon runs (directories with meta.json) in {}",
            path.display()
        );
    }
    // Oldest first, so the newest run of a name is appended last and becomes
    // the latest evidence (directory names like run-10 / run-2 do not sort by time).
    runs.sort();
    Ok(runs.into_iter().map(|(_, p)| p).collect())
}

/// Record every run under `path`. Runs of one name are compared together, so
/// reading a `runs/` directory twice adds nothing. If one cannot be read, the
/// runs before it are recorded and the error is returned.
pub fn ingest(
    ledger: &mut Ledger,
    path: &Path,
    fail_on: FailOn,
) -> Result<(Vec<Appended>, Result<()>)> {
    let (mut readings, mut res) = (Vec::new(), Ok(()));
    for run in discover(path)? {
        match ingest_run(&run, fail_on) {
            Ok(r) => readings.push(r),
            Err(e) => {
                res = Err(e);
                break;
            }
        }
    }
    Ok((ledger.append_readings(readings, None)?, res))
}

/// `meta.json` "created" (ISO 8601, sorts as text); empty if missing.
fn created(run_dir: &Path) -> String {
    std::fs::read(run_dir.join("meta.json"))
        .ok()
        .and_then(|b| parse_python_json(&b).ok())
        .and_then(|(m, _)| m.get("created").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

pub fn ingest_run(run_dir: &Path, fail_on: FailOn) -> Result<NewRecord> {
    let meta_raw = std::fs::read(run_dir.join("meta.json"))
        .with_context(|| format!("reading {}/meta.json", run_dir.display()))?;
    let findings_path = run_dir.join("findings.json");
    let findings_raw = if findings_path.is_file() {
        Some(std::fs::read(&findings_path)?)
    } else {
        None
    };
    from_run_bytes(run_dir, &meta_raw, findings_raw.as_deref(), fail_on)
}

pub fn from_run_bytes(
    run_dir: &Path,
    meta_raw: &[u8],
    findings_raw: Option<&[u8]>,
    fail_on: FailOn,
) -> Result<NewRecord> {
    let (meta, meta_non_finite) =
        parse_python_json(meta_raw).context("meta.json is not valid JSON")?;
    let name = meta
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            run_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "unnamed-run".into());
    let run_status = meta
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let steps = meta.get("steps").and_then(Value::as_u64);
    let unknown_format = meta
        .get("format_version")
        .filter(|v| v.as_u64() != Some(FORMAT_VERSION));

    let mut non_finite = meta_non_finite;
    let findings: Option<Vec<Value>> = match findings_raw {
        Some(raw) => {
            let (v, n) = parse_python_json(raw).context("findings.json is not valid JSON")?;
            non_finite += n;
            Some(
                v.as_array()
                    .cloned()
                    .context("findings.json is not a JSON array")?,
            )
        }
        None => None,
    };

    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut failing = 0usize;
    let mut kept = Vec::new();
    for f in findings.iter().flatten() {
        let sev = f
            .get("severity")
            .and_then(Value::as_str)
            .unwrap_or("warning");
        *counts.entry(sev.to_string()).or_default() += 1;
        if fail_on.fails(sev) {
            failing += 1;
        }
        if kept.len() < MAX_FINDINGS {
            kept.push(json!({
                "id": f.get("id"),
                "detector": f.get("detector"),
                "severity": sev,
                "title": f.get("title"),
                "step": f.get("step"),
                "location": f.get("location"),
                "confidence": f.get("confidence"),
                "fixes": f.get("fixes"),
            }));
        }
    }

    let (status, why) = if run_status == "error" {
        (
            Status::Fail,
            format!(
                "run raised {}",
                meta.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("an error")
            ),
        )
    } else if findings.is_none() {
        (
            Status::Inconclusive,
            "not analyzed yet (run `neuralsurgeon analyze`)".to_string(),
        )
    } else if failing > 0 {
        (
            Status::Fail,
            format!("{failing} finding(s) at or above {}", fail_on.as_str()),
        )
    } else if let Some(v) = unknown_format {
        (
            Status::Inconclusive,
            format!("run format {v} is not known to this intelos (it reads {FORMAT_VERSION})"),
        )
    } else if run_status == "running" {
        (Status::Inconclusive, "run still in progress".to_string())
    } else if run_status != "ok" {
        (
            Status::Inconclusive,
            format!("run status {run_status:?} is not a completed run"),
        )
    } else {
        (
            Status::Pass,
            "no findings at or above the threshold".to_string(),
        )
    };

    let top = kept
        .iter()
        .find(|f| f["severity"] == "error")
        .or_else(|| kept.iter().find(|f| f["severity"] == "warning"))
        .and_then(|f| f["title"].as_str());
    let title = format!(
        "NeuralSurgeon {} · {} · {}{}{}",
        status.as_str().to_ascii_uppercase(),
        name,
        steps.map(|s| format!("{s} steps · ")).unwrap_or_default(),
        why,
        top.map(|t| format!(" · e.g. {t}")).unwrap_or_default(),
    );

    // Hash both files: re-analysis with new detectors yields a new record.
    // The threshold too: the same run under another one is another verdict.
    let mut payload = meta_raw.to_vec();
    payload.push(0);
    payload.extend_from_slice(findings_raw.unwrap_or(b"<none>"));
    payload.extend_from_slice(b"\0fail-on=");
    payload.extend_from_slice(fail_on.as_str().as_bytes());

    let detail = json!({
        "run_dir": run_dir.display().to_string(),
        "name": name,
        "run_status": run_status,
        "error": meta.get("error"),
        "steps": steps,
        "model": meta.get("model"),
        "num_params": meta.get("num_params"),
        "optimizer": meta.get("optimizer"),
        "created": meta.get("created"),
        "format_version": meta.get("format_version"),
        "fail_on": fail_on.as_str(),
        "analyzed": findings.is_some(),
        "finding_counts": counts,
        "findings": kept,
        "findings_omitted": findings.as_ref().map(|f| f.len().saturating_sub(MAX_FINDINGS)),
        // Python's json writes NaN/Infinity, which JSON forbids. They are kept
        // visible as a count (and null in place), never silently dropped.
        "non_finite_values": (non_finite > 0).then_some(non_finite),
    });

    Ok(NewRecord {
        source: source::NEURALSURGEON.into(),
        subject: name,
        kind: KIND.into(),
        status,
        title,
        detail: strip_nulls(detail),
        payload_sha256: sha256_hex(&payload),
    })
}

/// Parse JSON as written by Python's `json` module, which emits the bare
/// tokens `NaN`, `Infinity` and `-Infinity` (not valid JSON) for non-finite
/// floats: NeuralSurgeon writes them for diverged runs, exactly the runs that
/// matter. Each such token outside a string becomes `null`; the count is
/// returned so the caller can surface it. Anything else invalid still fails.
pub fn parse_python_json(raw: &[u8]) -> Result<(Value, usize)> {
    match serde_json::from_slice::<Value>(raw) {
        Ok(v) => return Ok((v, 0)),
        Err(e) if !raw.windows(3).any(|w| w == b"NaN" || w == b"Inf") => return Err(e.into()),
        Err(_) => {}
    }
    let mut out = Vec::with_capacity(raw.len());
    let (mut in_str, mut esc, mut count, mut i) = (false, false, 0usize, 0usize);
    while i < raw.len() {
        let b = raw[i];
        if in_str {
            out.push(b);
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push(b);
            i += 1;
            continue;
        }
        let rest = &raw[i..];
        let token = [&b"-Infinity"[..], b"Infinity", b"NaN"]
            .into_iter()
            .find(|t| rest.starts_with(t));
        if let Some(t) = token {
            out.extend_from_slice(b"null");
            count += 1;
            i += t.len();
        } else {
            out.push(b);
            i += 1;
        }
    }
    Ok((serde_json::from_slice(&out)?, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    const META_OK: &str = r#"{"format_version":1,"name":"gpt-small","steps":300,"status":"ok","error":null,"model":"GPT"}"#;
    const FINDINGS: &str = r#"[
        {"id":"grads_not_cleared:::","detector":"grads_not_cleared","severity":"error","title":"Gradients are never cleared","step":0,"location":null,"confidence":"high","fixes":["call optimizer.zero_grad()"]},
        {"id":"dead_units:fc1:12","detector":"dead_units","severity":"info","title":"Some dead ReLU units","step":12,"location":"fc1","confidence":"medium"}
    ]"#;

    fn run(meta: &str, findings: Option<&str>, fail_on: FailOn) -> NewRecord {
        from_run_bytes(
            Path::new("runs/gpt-small"),
            meta.as_bytes(),
            findings.map(str::as_bytes),
            fail_on,
        )
        .unwrap()
    }

    #[test]
    fn python_non_finite_floats_are_counted_not_rejected() {
        let meta =
            r#"{"name":"div","status":"ok","steps":9,"loss":NaN,"note":"NaN in a string stays"}"#;
        let findings =
            r#"[{"severity":"error","title":"Loss became NaN","value":-Infinity,"max":Infinity}]"#;
        let r = run(meta, Some(findings), FailOn::Warning);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.detail["non_finite_values"], 3);
        let (v, n) = parse_python_json(meta.as_bytes()).unwrap();
        assert_eq!(n, 1);
        assert_eq!(v["note"], "NaN in a string stays");
        assert!(v["loss"].is_null());
        // Other invalid JSON still fails loudly.
        assert!(parse_python_json(b"{\"a\": NaNx}").is_err());
        assert!(parse_python_json(b"{\"a\": nope}").is_err());
        // Finite input carries no count.
        assert!(run(META_OK, Some(FINDINGS), FailOn::Warning)
            .detail
            .get("non_finite_values")
            .is_none());
    }

    #[test]
    fn error_finding_fails() {
        let r = run(META_OK, Some(FINDINGS), FailOn::Warning);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.subject, "gpt-small");
        assert!(
            r.title.contains("Gradients are never cleared"),
            "{}",
            r.title
        );
        assert_eq!(r.detail["finding_counts"]["error"], 1);
    }

    #[test]
    fn fail_on_never_passes_even_with_errors() {
        assert_eq!(
            run(META_OK, Some(FINDINGS), FailOn::Never).status,
            Status::Pass
        );
    }

    #[test]
    fn info_only_passes_at_warning() {
        assert_eq!(
            run(
                META_OK,
                Some(r#"[{"severity":"info","title":"x"}]"#),
                FailOn::Warning
            )
            .status,
            Status::Pass
        );
    }

    #[test]
    fn unanalyzed_run_is_inconclusive() {
        let r = run(META_OK, None, FailOn::Warning);
        assert_eq!(r.status, Status::Inconclusive);
        assert!(r.title.contains("not analyzed"));
    }

    #[test]
    fn crashed_run_fails() {
        let meta = r#"{"name":"r","status":"error","error":"RuntimeError('CUDA OOM')"}"#;
        let r = run(meta, Some("[]"), FailOn::Warning);
        assert_eq!(r.status, Status::Fail);
        assert!(r.title.contains("CUDA OOM"));
    }

    #[test]
    fn running_clean_run_is_inconclusive() {
        let meta = r#"{"name":"r","status":"running"}"#;
        assert_eq!(
            run(meta, Some("[]"), FailOn::Warning).status,
            Status::Inconclusive
        );
    }

    #[test]
    fn unknown_format_version_never_passes() {
        for v in ["2", "99", "\"1\"", "null", "1.5"] {
            let meta = format!(r#"{{"format_version":{v},"name":"r","status":"ok"}}"#);
            let r = run(&meta, Some("[]"), FailOn::Warning);
            assert_eq!(r.status, Status::Inconclusive, "{v}");
            assert!(r.title.contains("run format"), "{}", r.title);
            // Findings that fail still fail: an unknown format only blocks a pass.
            let r = run(&meta, Some(FINDINGS), FailOn::Warning);
            assert_eq!(r.status, Status::Fail, "{v}");
        }
        // Written before the field existed: version 1 (NeuralSurgeon FORMAT.md).
        let r = run(r#"{"name":"r","status":"ok"}"#, Some("[]"), FailOn::Warning);
        assert_eq!(r.status, Status::Pass);
    }

    #[test]
    fn unknown_run_status_never_passes() {
        for meta in [
            r#"{"name":"r","status":"stopped"}"#,
            r#"{"name":"r","status":"new"}"#,
            r#"{"name":"r"}"#,
        ] {
            let r = run(meta, Some("[]"), FailOn::Warning);
            assert_eq!(r.status, Status::Inconclusive, "{meta}");
        }
    }

    #[test]
    fn reanalysis_changes_payload() {
        let a = run(META_OK, Some("[]"), FailOn::Warning);
        let b = run(META_OK, Some(FINDINGS), FailOn::Warning);
        assert_ne!(a.payload_sha256, b.payload_sha256);
    }
}
