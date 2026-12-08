//! Posture: the current verdict for every subject, and gates over it.
//!
//! The posture takes the newest verdict-bearing record per (source, subject,
//! kind) and downgrades it to `inconclusive` when it is stale:
//! * older than `max_age`, or
//! * a CodeProof report for a git commit that is no longer `HEAD` of the
//!   project it was produced in (the code changed after it was verified).
//!
//! The overall verdict is fail-dominant: any fail is a fail, otherwise any
//! inconclusive (or no evidence at all) is inconclusive.

use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;

use crate::adapters::codeproof;
use crate::evidence::{source, Record, Status};
use crate::ledger::Ledger;

#[derive(Debug, Clone)]
pub struct Options {
    pub max_age: Option<Duration>,
    pub now: SystemTime,
    /// Compare CodeProof reports with the project's current git HEAD.
    pub check_git: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_age: None,
            now: SystemTime::now(),
            check_git: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub seq: i64,
    pub source: String,
    pub subject: String,
    pub kind: String,
    /// Status as recorded.
    pub status: Status,
    /// Status after staleness checks; this is what counts.
    pub effective: Status,
    pub stale: Option<String>,
    pub recorded_at: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Posture {
    pub verdict: Status,
    pub generated_at: String,
    pub entries: Vec<Entry>,
}

impl Posture {
    pub fn counts(&self) -> (usize, usize, usize) {
        let n = |s| self.entries.iter().filter(|e| e.effective == s).count();
        (n(Status::Pass), n(Status::Fail), n(Status::Inconclusive))
    }
}

pub fn compute(ledger: &Ledger, opts: &Options) -> Result<Posture> {
    let entries: Vec<Entry> = ledger
        .latest()?
        .into_iter()
        .map(|r| entry(r, opts))
        .collect();
    let verdict = if entries.is_empty() {
        Status::Inconclusive
    } else {
        entries
            .iter()
            .map(|e| e.effective)
            .fold(Status::Info, Status::combine)
    };
    Ok(Posture {
        verdict,
        generated_at: humantime::format_rfc3339_seconds(opts.now).to_string(),
        entries,
    })
}

fn entry(r: Record, opts: &Options) -> Entry {
    let stale = staleness(&r, opts);
    let effective = if stale.is_some() {
        Status::Inconclusive
    } else {
        r.record.status
    };
    Entry {
        seq: r.seq,
        source: r.record.source,
        subject: r.record.subject,
        kind: r.record.kind,
        status: r.record.status,
        effective,
        stale,
        recorded_at: r.recorded_at,
        title: r.record.title,
    }
}

fn staleness(r: &Record, opts: &Options) -> Option<String> {
    if let (Some(max), Ok(at)) = (opts.max_age, humantime::parse_rfc3339(&r.recorded_at)) {
        if let Ok(age) = opts.now.duration_since(at) {
            if age > max {
                return Some(format!(
                    "recorded {} ago, older than max_age {}",
                    humantime::format_duration(Duration::from_secs(age.as_secs())),
                    humantime::format_duration(max)
                ));
            }
        }
    }
    if opts.check_git && r.record.source == source::CODEPROOF {
        let d = &r.record.detail;
        if let (Some(commit), Some(root)) = (
            d.get("git_commit").and_then(Value::as_str),
            d.get("root_path").and_then(Value::as_str),
        ) {
            let root = Path::new(root);
            if root.is_dir() {
                if let Some(head) = codeproof::git_head(root) {
                    if head != commit {
                        return Some(format!(
                            "report is for commit {}, HEAD is now {}",
                            short(commit),
                            short(&head)
                        ));
                    }
                }
            }
        }
    }
    if let Some(binds) = r.record.detail.get("binds") {
        if let Some(reason) = binds_stale(binds, opts.check_git) {
            return Some(reason);
        }
    }
    None
}

/// Generic input binding, usable by any source (spec: docs/INTEGRATION_SPEC.md §5):
///
/// ```json
/// "binds": {
///   "git":   {"repo": "/abs/path", "commit": "<sha>"},
///   "files": {"/abs/path/eval.jsonl": "<sha256>"}
/// }
/// ```
///
/// The evidence is stale when the repo's HEAD moved or a bound file changed or
/// disappeared. A git binding whose repo is not on this machine is ignored (the
/// evidence may come from CI); a missing *file* is stale, because file bindings
/// are only meaningful on the machine that recorded them.
fn binds_stale(binds: &Value, check_git: bool) -> Option<String> {
    if check_git {
        if let Some(g) = binds.get("git") {
            if let (Some(repo), Some(commit)) = (
                g.get("repo").and_then(Value::as_str),
                g.get("commit").and_then(Value::as_str),
            ) {
                let repo = Path::new(repo);
                if repo.is_dir() {
                    if let Some(head) = codeproof::git_head(repo) {
                        if head != commit {
                            return Some(format!(
                                "evidence is for commit {}, HEAD is now {}",
                                short(commit),
                                short(&head)
                            ));
                        }
                    }
                }
            }
        }
    }
    if let Some(files) = binds.get("files").and_then(Value::as_object) {
        for (path, want) in files {
            let Some(want) = want.as_str() else { continue };
            match std::fs::read(path) {
                Ok(bytes) => {
                    if crate::evidence::sha256_hex(&bytes) != want.to_ascii_lowercase() {
                        return Some(format!("bound input {path} changed since it was recorded"));
                    }
                }
                Err(_) => return Some(format!("bound input {path} is missing")),
            }
        }
    }
    None
}

fn short(c: &str) -> &str {
    &c[..c.len().min(12)]
}

/// One gate requirement: `SOURCE` or `SOURCE/SUBJECT`. Every matching entry must pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub source: String,
    pub subject: Option<String>,
}

impl std::str::FromStr for Requirement {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim();
        let (source, subject) = match s.split_once('/') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (s, None),
        };
        if source.is_empty() || subject.as_deref() == Some("") {
            bail!("requirement {s:?} must be SOURCE or SOURCE/SUBJECT, e.g. codeproof or neuralsurgeon/gpt-small");
        }
        crate::evidence::validate_name("source", source)?;
        Ok(Requirement {
            source: source.to_string(),
            subject,
        })
    }
}

impl std::fmt::Display for Requirement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.subject {
            Some(s) => write!(f, "{}/{}", self.source, s),
            None => write!(f, "{}", self.source),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub requirement: String,
    pub verdict: Status,
    pub reason: String,
    pub evidence: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GateResult {
    pub verdict: Status,
    pub checks: Vec<Check>,
}

/// Evaluate requirements against a posture. With no requirements, the gate is
/// the overall posture verdict.
pub fn gate(p: &Posture, reqs: &[Requirement]) -> GateResult {
    if reqs.is_empty() {
        let (pass, fail, inc) = p.counts();
        return GateResult {
            verdict: p.verdict,
            checks: vec![Check {
                requirement: "*".into(),
                verdict: p.verdict,
                reason: if p.entries.is_empty() {
                    "no evidence in the ledger".into()
                } else {
                    format!("{pass} pass, {fail} fail, {inc} inconclusive")
                },
                evidence: p.entries.iter().map(|e| e.seq).collect(),
            }],
        };
    }
    let checks: Vec<Check> = reqs
        .iter()
        .map(|req| {
            let matched: Vec<&Entry> = p
                .entries
                .iter()
                .filter(|e| {
                    e.source == req.source && req.subject.as_ref().is_none_or(|s| *s == e.subject)
                })
                .collect();
            if matched.is_empty() {
                return Check {
                    requirement: req.to_string(),
                    verdict: Status::Inconclusive,
                    reason: "no evidence".into(),
                    evidence: vec![],
                };
            }
            let verdict = matched
                .iter()
                .map(|e| e.effective)
                .fold(Status::Info, Status::combine);
            let bad: Vec<String> = matched
                .iter()
                .filter(|e| e.effective != Status::Pass)
                .map(|e| match &e.stale {
                    Some(why) => format!("{} is stale ({why})", e.subject),
                    None => format!("{} is {}", e.subject, e.effective),
                })
                .collect();
            let reason = if bad.is_empty() {
                format!("{} subject(s) pass", matched.len())
            } else {
                bad.join("; ")
            };
            Check {
                requirement: req.to_string(),
                verdict,
                reason,
                evidence: matched.iter().map(|e| e.seq).collect(),
            }
        })
        .collect();
    let verdict = checks
        .iter()
        .map(|c| c.verdict)
        .fold(Status::Info, Status::combine);
    GateResult { verdict, checks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::{sha256_hex, NewRecord};
    use serde_json::json;

    fn add(l: &mut Ledger, source: &str, subject: &str, status: Status, at: &str, n: u32) {
        l.append_at(
            NewRecord {
                source: source.into(),
                subject: subject.into(),
                kind: "k".into(),
                status,
                title: "t".into(),
                detail: json!({}),
                payload_sha256: sha256_hex(&n.to_le_bytes()),
            },
            at,
        )
        .unwrap();
    }

    fn opts(now: &str, max_age: Option<&str>) -> Options {
        Options {
            max_age: max_age.map(|m| humantime::parse_duration(m).unwrap()),
            now: humantime::parse_rfc3339(now).unwrap(),
            check_git: false,
        }
    }

    #[test]
    fn bound_file_change_makes_evidence_stale() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("eval.jsonl");
        std::fs::write(&f, b"{\"input\":1}\n").unwrap();
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(
            NewRecord {
                source: "codeproof".into(),
                subject: "order-extraction/qwen".into(),
                kind: "model_evaluation".into(),
                status: Status::Pass,
                title: "t".into(),
                detail: json!({"binds": {"files": {
                    f.to_str().unwrap(): sha256_hex(b"{\"input\":1}\n")
                }}}),
                payload_sha256: sha256_hex(b"x"),
            },
            "2026-12-08T10:00:00Z",
        )
        .unwrap();
        let o = opts("2026-12-08T11:00:00Z", None);
        assert_eq!(compute(&l, &o).unwrap().verdict, Status::Pass);
        std::fs::write(&f, b"{\"input\":2}\n").unwrap();
        let p = compute(&l, &o).unwrap();
        assert_eq!(p.verdict, Status::Inconclusive);
        assert!(p.entries[0].stale.as_deref().unwrap().contains("changed"));
        std::fs::remove_file(&f).unwrap();
        assert!(compute(&l, &o).unwrap().entries[0]
            .stale
            .as_deref()
            .unwrap()
            .contains("missing"));
    }

    #[test]
    fn empty_ledger_is_inconclusive() {
        let l = Ledger::open_in_memory().unwrap();
        let p = compute(&l, &opts("2026-12-08T00:00:00Z", None)).unwrap();
        assert_eq!(p.verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[]).verdict, Status::Inconclusive);
    }

    #[test]
    fn newest_record_wins_and_fail_dominates() {
        let mut l = Ledger::open_in_memory().unwrap();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Fail,
            "2026-12-01T00:00:00Z",
            1,
        );
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-12-02T00:00:00Z",
            2,
        );
        add(
            &mut l,
            "neuralsurgeon",
            "gpt",
            Status::Pass,
            "2026-12-02T00:00:00Z",
            3,
        );
        let p = compute(&l, &opts("2026-12-03T00:00:00Z", None)).unwrap();
        assert_eq!(p.verdict, Status::Pass);
        add(
            &mut l,
            "computemesh",
            "render",
            Status::Fail,
            "2026-12-02T00:00:00Z",
            4,
        );
        let p = compute(&l, &opts("2026-12-03T00:00:00Z", None)).unwrap();
        assert_eq!(p.verdict, Status::Fail);
    }

    #[test]
    fn old_evidence_is_stale() {
        let mut l = Ledger::open_in_memory().unwrap();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-11-01T00:00:00Z",
            1,
        );
        let p = compute(&l, &opts("2026-12-08T00:00:00Z", Some("7d"))).unwrap();
        assert_eq!(p.entries[0].status, Status::Pass);
        assert_eq!(p.entries[0].effective, Status::Inconclusive);
        assert!(p.entries[0]
            .stale
            .as_ref()
            .unwrap()
            .contains("older than max_age"));
        assert_eq!(p.verdict, Status::Inconclusive);
    }

    #[test]
    fn gate_requirements() {
        let mut l = Ledger::open_in_memory().unwrap();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-12-01T00:00:00Z",
            1,
        );
        add(
            &mut l,
            "codeproof",
            "web",
            Status::Fail,
            "2026-12-01T00:00:00Z",
            2,
        );
        let p = compute(&l, &opts("2026-12-02T00:00:00Z", None)).unwrap();
        let req = |s: &str| s.parse::<Requirement>().unwrap();
        assert_eq!(gate(&p, &[req("codeproof/api")]).verdict, Status::Pass);
        let g = gate(&p, &[req("codeproof")]);
        assert_eq!(g.verdict, Status::Fail);
        assert!(g.checks[0].reason.contains("web is fail"));
        let g = gate(&p, &[req("codeproof/api"), req("neuralsurgeon")]);
        assert_eq!(
            g.verdict,
            Status::Inconclusive,
            "missing evidence is never a pass"
        );
    }

    #[test]
    fn requirement_parsing() {
        assert_eq!(
            "codeproof".parse::<Requirement>().unwrap(),
            Requirement {
                source: "codeproof".into(),
                subject: None
            }
        );
        assert_eq!(
            "neuralsurgeon/gpt/v2"
                .parse::<Requirement>()
                .unwrap()
                .subject
                .as_deref(),
            Some("gpt/v2")
        );
        assert!("".parse::<Requirement>().is_err());
        assert!("codeproof/".parse::<Requirement>().is_err());
        assert!("Code Proof".parse::<Requirement>().is_err());
    }
}
