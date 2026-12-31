//! Posture: the current verdict for every subject, and gates over it.
//!
//! The posture takes the newest verdict-bearing record per (source, subject,
//! kind) and downgrades it to `inconclusive` when it is stale:
//! * older than `max_age`, or recorded more than [`CLOCK_SKEW`] in the future
//!   (its age is then unknown), or
//! * a CodeProof report for a git commit that is no longer `HEAD` of the
//!   project it was produced in (the code changed after it was verified), or
//! * its `detail.binds` no longer match (a moved commit, a changed file) or
//!   cannot be checked (an unreadable commit, a binding of a wrong shape).
//!
//! Every entry belongs to one evidence group ([`Group`], docs/POSTURE_GROUPS.md):
//! *operational* evidence about the real system, or *simulation* evidence that
//! satisfies a registered contract (contracts/, src/contracts.rs). Each group
//! has its own fail-dominant verdict: any fail is a fail, otherwise any
//! inconclusive is inconclusive, and a group with no evidence is inconclusive.
//! The posture's `verdict`, and a gate without requirements, is the
//! **operational** group's verdict: simulations neither make it fail nor pass.
//! Gates with explicit requirements (`-r chronos`) match entries by source and
//! subject whatever their group.

use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;

use crate::adapters::codeproof;
use crate::contracts;
pub use crate::contracts::Group;
use crate::evidence::{source, Record, Status};
use crate::ledger::Ledger;

/// How far in the future a record may lie, for clocks that differ a little.
pub const CLOCK_SKEW: Duration = Duration::from_secs(5 * 60);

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
    /// Status after staleness checks (stale evidence is inconclusive).
    pub effective: Status,
    /// What this entry contributes to its group's verdict, the group counts,
    /// and any gate requirement that matches it: `effective`, except that a
    /// contract error turns a pass into inconclusive (a fail stays a fail).
    /// `status` and `effective` are kept as they are, for display and audit.
    pub counted_status: Status,
    pub stale: Option<String>,
    pub recorded_at: String,
    pub title: String,
    /// The evidence group this entry counts toward (src/contracts.rs).
    pub group: Group,
    /// The contract that placed it in the simulation group, or the one it
    /// claims without satisfying it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<&'static str>,
    /// Why a claimed contract was not satisfied. The entry then stays
    /// operational and counts as inconclusive at best, never as a pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_error: Option<String>,
}

impl Entry {
    /// What this entry contributes to a verdict (`counted_status`).
    pub fn counted(&self) -> Status {
        self.counted_status
    }
}

/// One evidence group's verdict and counts (by counted status).
#[derive(Debug, Clone, Serialize)]
pub struct GroupPosture {
    pub verdict: Status,
    pub subjects: usize,
    pub pass: usize,
    pub fail: usize,
    pub inconclusive: usize,
    /// Entries in this group whose claimed contract was not satisfied.
    pub contract_errors: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Groups {
    pub operational: GroupPosture,
    pub simulation: GroupPosture,
}

impl Groups {
    pub fn get(&self, g: Group) -> &GroupPosture {
        match g {
            Group::Operational => &self.operational,
            Group::Simulation => &self.simulation,
        }
    }
}

/// A presentation filter applied to `entries` (`status --source`). It never
/// changes `verdict` or `groups`, which always cover the whole ledger.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub source: String,
    pub entries: usize,
    pub of: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Posture {
    /// The operational verdict (see `verdict_scope`).
    pub verdict: Status,
    /// Always `"operational"`: `verdict` covers operational evidence only.
    /// Absent from postures written before evidence groups existed, whose
    /// `verdict` covered every entry.
    pub verdict_scope: &'static str,
    pub groups: Groups,
    pub generated_at: String,
    pub entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Shown>,
}

impl Posture {
    /// (pass, fail, inconclusive) by counted status over the entries shown,
    /// all groups together.
    pub fn counts(&self) -> (usize, usize, usize) {
        let n = |s| {
            self.entries
                .iter()
                .filter(|e| e.counted_status == s)
                .count()
        };
        (n(Status::Pass), n(Status::Fail), n(Status::Inconclusive))
    }

    /// Keep only entries from `source`, for display. Verdicts are untouched.
    pub fn show_source(mut self, source: &str) -> Self {
        let of = self.entries.len();
        self.entries.retain(|e| e.source == source);
        self.shown = Some(Shown {
            source: source.to_string(),
            entries: self.entries.len(),
            of,
        });
        self
    }
}

pub fn compute(ledger: &Ledger, opts: &Options) -> Result<Posture> {
    let entries: Vec<Entry> = ledger
        .latest()?
        .into_iter()
        .map(|r| entry(r, opts))
        .collect();
    let groups = Groups {
        operational: group(&entries, Group::Operational),
        simulation: group(&entries, Group::Simulation),
    };
    Ok(Posture {
        verdict: groups.operational.verdict,
        verdict_scope: Group::Operational.as_str(),
        groups,
        generated_at: humantime::format_rfc3339_seconds(opts.now).to_string(),
        entries,
        shown: None,
    })
}

fn group(entries: &[Entry], g: Group) -> GroupPosture {
    let es: Vec<&Entry> = entries.iter().filter(|e| e.group == g).collect();
    let n = |s| es.iter().filter(|e| e.counted_status == s).count();
    GroupPosture {
        // Missing evidence is never a pass: an empty group is inconclusive.
        verdict: if es.is_empty() {
            Status::Inconclusive
        } else {
            es.iter()
                .map(|e| e.counted())
                .fold(Status::Info, Status::combine)
        },
        subjects: es.len(),
        pass: n(Status::Pass),
        fail: n(Status::Fail),
        inconclusive: n(Status::Inconclusive),
        contract_errors: es.iter().filter(|e| e.contract_error.is_some()).count(),
    }
}

fn entry(r: Record, opts: &Options) -> Entry {
    let stale = staleness(&r, opts);
    let effective = if stale.is_some() {
        Status::Inconclusive
    } else {
        r.record.status
    };
    let c = contracts::classify(
        &r.record.source,
        &r.record.subject,
        &r.record.kind,
        r.record.status,
        &r.record.title,
        &r.record.detail,
    );
    let counted_status = c.counted(effective);
    Entry {
        seq: r.seq,
        source: r.record.source,
        subject: r.record.subject,
        kind: r.record.kind,
        status: r.record.status,
        effective,
        counted_status,
        stale,
        recorded_at: r.recorded_at,
        title: r.record.title,
        group: c.group,
        contract: c.contract,
        contract_error: c.contract_error,
    }
}

fn staleness(r: &Record, opts: &Options) -> Option<String> {
    if let Some(max) = opts.max_age {
        let Ok(at) = humantime::parse_rfc3339(&r.recorded_at) else {
            return Some(format!(
                "recorded at {:?}, which is not a time",
                r.recorded_at
            ));
        };
        match opts.now.duration_since(at) {
            Ok(age) if age > max => {
                return Some(format!(
                    "recorded {} ago, older than max_age {}",
                    humantime::format_duration(Duration::from_secs(age.as_secs())),
                    humantime::format_duration(max)
                ));
            }
            // A clock was wrong, then or now: the real age is unknown.
            Err(ahead) if ahead.duration() > CLOCK_SKEW => {
                return Some(format!(
                    "recorded at {}, which is in the future: its age cannot be checked",
                    r.recorded_at
                ));
            }
            _ => {}
        }
    }
    if opts.check_git && r.record.source == source::CODEPROOF {
        let d = &r.record.detail;
        if let (Some(commit), Some(root)) = (
            d.get("git_commit").and_then(Value::as_str),
            d.get("root_path").and_then(Value::as_str),
        ) {
            if let Some(reason) = commit_moved("report", Path::new(root), commit) {
                return Some(reason);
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
///
/// A binding that cannot be checked is stale too, never "unchanged": a repo
/// that is here but whose HEAD cannot be read, or a field of another shape.
/// `null` means "not bound".
fn binds_stale(binds: &Value, check_git: bool) -> Option<String> {
    let wrong = |what: &str| Some(format!("its binding cannot be checked: {what}"));
    let binds = match binds {
        Value::Null => return None,
        Value::Object(m) => m,
        _ => return wrong("`binds` is not an object"),
    };
    if let Some(g) = binds.get("git").filter(|g| check_git && !g.is_null()) {
        let (Some(repo), Some(commit)) = (
            g.get("repo").and_then(Value::as_str),
            g.get("commit").and_then(Value::as_str),
        ) else {
            return wrong("`binds.git` needs the texts `repo` and `commit`");
        };
        if let Some(reason) = commit_moved("evidence", Path::new(repo), commit) {
            return Some(reason);
        }
    }
    if let Some(files) = binds.get("files").filter(|f| !f.is_null()) {
        let Some(files) = files.as_object() else {
            return wrong("`binds.files` is not an object of path and SHA-256");
        };
        for (path, want) in files {
            let Some(want) = want.as_str() else {
                return wrong(&format!("the digest of {path} is not a text"));
            };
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

/// Why evidence for `commit` no longer describes the checkout in `dir`. A
/// directory that is not on this machine is no reason (docs/INTEGRATION_SPEC.md
/// §5); one that is here and cannot be compared is.
fn commit_moved(what: &str, dir: &Path, commit: &str) -> Option<String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::metadata(dir) {
        Ok(m) if !m.is_dir() => return None,
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => return None,
        _ => {}
    }
    match codeproof::git_head(dir) {
        Some(head) if head == commit => None,
        Some(head) => Some(format!(
            "{what} is for commit {}, HEAD is now {}",
            short(commit),
            short(&head)
        )),
        None => Some(format!(
            "{what} is for commit {}, and git cannot read HEAD of {}",
            short(commit),
            dir.display()
        )),
    }
}

fn short(c: &str) -> &str {
    c.get(..12).unwrap_or(c)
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
/// the operational verdict: simulation evidence is reported but never decides
/// it. A requirement matches entries by source (and subject) in any group, so
/// `-r chronos` gates on Chronos's simulations explicitly.
pub fn gate(p: &Posture, reqs: &[Requirement]) -> GateResult {
    if reqs.is_empty() {
        let op = &p.groups.operational;
        let sim = &p.groups.simulation;
        let mut reason = if op.subjects == 0 {
            "no operational evidence in the ledger".to_string()
        } else {
            format!(
                "operational: {} pass, {} fail, {} inconclusive",
                op.pass, op.fail, op.inconclusive
            )
        };
        if op.contract_errors > 0 {
            reason.push_str(&format!(
                "; {} with a contract error (never a pass)",
                op.contract_errors
            ));
        }
        if sim.subjects > 0 {
            reason.push_str(&format!(
                "; {} simulation subject(s) ({}) not counted: simulations never establish operational correctness, require chronos to gate on them",
                sim.subjects, sim.verdict
            ));
        }
        return GateResult {
            verdict: op.verdict,
            checks: vec![Check {
                requirement: "*".into(),
                verdict: op.verdict,
                reason,
                evidence: p
                    .entries
                    .iter()
                    .filter(|e| e.group == Group::Operational)
                    .map(|e| e.seq)
                    .collect(),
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
                .map(|e| e.counted())
                .fold(Status::Info, Status::combine);
            let bad: Vec<String> = matched
                .iter()
                .filter(|e| e.counted() != Status::Pass)
                .map(|e| match (&e.stale, &e.contract_error) {
                    (Some(why), _) => format!("{} is stale ({why})", e.subject),
                    (None, Some(why)) => format!("{} is {} ({why})", e.subject, e.counted()),
                    (None, None) => format!("{} is {}", e.subject, e.counted()),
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
    fn a_binding_that_cannot_be_checked_is_stale() {
        let stale = |b: Value| binds_stale(&b, true);
        for b in [
            json!("text"),
            json!([]),
            json!({"git": "/repo"}),
            json!({"git": {"repo": "/repo"}}),
            json!({"git": {"repo": "/repo", "commit": 1}}),
            json!({"files": ["/f"]}),
            json!({"files": {"/f": null}}),
        ] {
            let why = stale(b.clone()).unwrap_or_else(|| panic!("{b}"));
            assert!(why.contains("cannot be checked"), "{why}");
        }
        for b in [
            json!(null),
            json!({}),
            json!({"git": null, "files": null}),
            json!({"files": {}}),
            json!({"note": "other names are the source's own"}),
            json!({"git": {"repo": "/not/on/this/machine", "commit": "abc"}}),
        ] {
            assert_eq!(stale(b.clone()), None, "{b}");
        }
        // A short commit that is not ASCII must not end the program.
        let dir = tempfile::tempdir().unwrap();
        let b = json!({"git": {"repo": dir.path(), "commit": "aaaaaaaaaaaé"}});
        assert!(stale(b).is_some());
    }

    #[test]
    fn a_codeproof_report_whose_commit_cannot_be_read_is_stale() {
        let dir = tempfile::tempdir().unwrap(); // not a repository
        let mut l = Ledger::open_in_memory().unwrap();
        let mut r = |root: &Path, n: u8| {
            l.append_at(
                NewRecord {
                    source: "codeproof".into(),
                    subject: format!("p{n}"),
                    kind: "verification".into(),
                    status: Status::Pass,
                    title: "t".into(),
                    detail: json!({"git_commit": "abc", "root_path": root}),
                    payload_sha256: sha256_hex(&[n]),
                },
                "2026-12-08T10:00:00Z",
            )
            .unwrap();
        };
        r(dir.path(), 1);
        r(Path::new("/not/on/this/machine"), 2);
        let mut o = opts("2026-12-08T11:00:00Z", None);
        o.check_git = true;
        let p = compute(&l, &o).unwrap();
        let of = |s: &str| p.entries.iter().find(|e| e.subject == s).unwrap();
        assert!(of("p1").stale.as_deref().unwrap().contains("cannot read"));
        assert_eq!(of("p2").stale, None);
    }

    #[test]
    fn a_time_in_the_future_is_only_a_little_ahead_or_stale() {
        let mut l = Ledger::open_in_memory().unwrap();
        let at = "2026-12-08T10:05:00Z";
        add(&mut l, "s", "a", Status::Pass, at, 1);
        let verdict = |now: &str, max: Option<&str>| compute(&l, &opts(now, max)).unwrap().verdict;
        assert_eq!(verdict("2026-12-08T10:00:00Z", Some("1h")), Status::Pass);
        assert_eq!(
            verdict("2026-12-08T09:59:59Z", Some("1h")),
            Status::Inconclusive
        );
        // Without max_age no age is asked for.
        assert_eq!(verdict("2026-12-08T09:00:00Z", None), Status::Pass);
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

    const CONTRACT_DIR: &str = "contracts/chronos/simulation-evidence/1/fixtures";

    /// A Chronos envelope from the shared contract's fixtures, as ingested.
    fn fixture(kind: &str, name: &str) -> NewRecord {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(CONTRACT_DIR)
            .join(kind)
            .join(format!("{name}.json"));
        let raw = std::fs::read(&path).unwrap();
        serde_json::from_slice::<crate::evidence::Envelope>(&raw)
            .unwrap()
            .into_record(&raw)
            .unwrap()
    }

    /// The twelve-envelope ledger of Chronos EXP-0047 (here the nine valid
    /// fixtures: six runs, one of them failing, and three informational
    /// exploration and minimization records).
    const EXP_0047: [&str; 9] = [
        "computemesh-partition-scenario-envelope",
        "computemesh-power-normal-scenario-envelope",
        "computemesh-worker-crash-scenario-envelope",
        "power-later-torn-scenario-envelope",
        "prevote-lossy-scenario-envelope",
        "computemesh-worker-crash-r11-min-scenario-envelope",
        "computemesh-worker-crash-r11-min-minimize-envelope",
        "raft-power-loss-explore-envelope",
        "computemesh-worker-crash-explore-envelope",
    ];

    fn exp_0047() -> Ledger {
        let mut l = Ledger::open_in_memory().unwrap();
        for name in EXP_0047 {
            l.append_at(fixture("valid", name), "2026-12-20T10:00:00Z")
                .unwrap();
        }
        l
    }

    fn req(s: &str) -> Requirement {
        s.parse().unwrap()
    }

    const TORN: &str = "simulation:raft/power-later-torn";

    #[test]
    fn exp_0047_a_failing_simulation_does_not_fail_operational_posture() {
        let l = exp_0047();
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        // Six runs in the posture; the three informational records are not.
        assert_eq!(p.entries.len(), 6);
        assert!(p.entries.iter().all(|e| e.group == Group::Simulation));
        // The failure stays visible, in its own group, with its own status.
        let sim = &p.groups.simulation;
        assert_eq!(
            (sim.verdict, sim.pass, sim.fail, sim.subjects),
            (Status::Fail, 5, 1, 6)
        );
        let torn = p.entries.iter().find(|e| e.subject == TORN).unwrap();
        assert_eq!((torn.status, torn.effective), (Status::Fail, Status::Fail));
        // No operational evidence: inconclusive, neither fail nor pass.
        assert_eq!(p.groups.operational.subjects, 0);
        assert_eq!(p.verdict, Status::Inconclusive);
        assert_eq!(p.verdict_scope, "operational");
        let g = gate(&p, &[]);
        assert_eq!(g.verdict, Status::Inconclusive);
        assert!(g.checks[0].reason.contains("no operational evidence"));
        assert!(g.checks[0]
            .reason
            .contains("6 simulation subject(s) (fail) not counted"));
        assert!(g.checks[0].evidence.is_empty());
        // Explicit gates on Chronos are unchanged: EXP-0047's exits 1, 0, 1, 3.
        assert_eq!(gate(&p, &[req("chronos")]).verdict, Status::Fail);
        assert_eq!(
            gate(
                &p,
                &[req(
                    "chronos/simulation:computemesh-1.2.1/computemesh-partition"
                )]
            )
            .verdict,
            Status::Pass
        );
        let g = gate(&p, &[req(&format!("chronos/{TORN}"))]);
        assert_eq!(g.verdict, Status::Fail);
        assert_eq!(g.checks[0].reason, format!("{TORN} is fail"));
        assert_eq!(
            gate(&p, &[req("chronos/simulation:raft/raft-power-loss")]).verdict,
            Status::Inconclusive
        );
    }

    #[test]
    fn mixed_operational_pass_with_a_simulation_failure() {
        let mut l = exp_0047();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-12-20T10:30:00Z",
            1,
        );
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        assert_eq!(p.verdict, Status::Pass);
        assert_eq!(p.groups.operational.subjects, 1);
        assert_eq!(p.groups.simulation.verdict, Status::Fail);
        let g = gate(&p, &[]);
        assert_eq!(g.verdict, Status::Pass);
        assert_eq!(
            g.checks[0].evidence.len(),
            1,
            "only operational evidence decides it"
        );
        // A release that explicitly requires the simulations still fails.
        assert_eq!(
            gate(&p, &[req("codeproof"), req("chronos")]).verdict,
            Status::Fail
        );
    }

    #[test]
    fn an_operational_failure_is_not_rescued_by_passing_simulations() {
        let mut l = Ledger::open_in_memory().unwrap();
        for name in [
            "computemesh-partition-scenario-envelope",
            "prevote-lossy-scenario-envelope",
        ] {
            l.append_at(fixture("valid", name), "2026-12-20T10:00:00Z")
                .unwrap();
        }
        add(
            &mut l,
            "computemesh",
            "render",
            Status::Fail,
            "2026-12-20T10:00:00Z",
            1,
        );
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        assert_eq!(p.groups.simulation.verdict, Status::Pass);
        assert_eq!(p.verdict, Status::Fail);
        assert_eq!(gate(&p, &[]).verdict, Status::Fail);
    }

    #[test]
    fn passing_simulations_alone_never_establish_operational_correctness() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(
            fixture("valid", "computemesh-partition-scenario-envelope"),
            "2026-12-20T10:00:00Z",
        )
        .unwrap();
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        assert_eq!(p.groups.simulation.verdict, Status::Pass);
        assert_eq!(p.verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[]).verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[req("chronos")]).verdict, Status::Pass);
    }

    #[test]
    fn stale_evidence_keeps_its_group_and_status() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("bundle-evidence.json");
        std::fs::write(&f, b"v1").unwrap();
        let mut sim = fixture("valid", "computemesh-partition-scenario-envelope");
        sim.detail["binds"] = json!({"files": {f.to_str().unwrap(): sha256_hex(b"v1")}});
        sim.payload_sha256 = sha256_hex(b"bound");
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(sim, "2026-12-20T10:00:00Z").unwrap();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-11-01T00:00:00Z",
            1,
        );
        let o = opts("2026-12-20T11:00:00Z", Some("7d"));
        let p = compute(&l, &o).unwrap();
        assert_eq!(p.groups.simulation.verdict, Status::Pass);
        assert_eq!(
            p.verdict,
            Status::Inconclusive,
            "the operational pass is too old"
        );
        let op = p.entries.iter().find(|e| e.source == "codeproof").unwrap();
        assert_eq!(
            (op.status, op.effective, op.group),
            (Status::Pass, Status::Inconclusive, Group::Operational)
        );
        std::fs::write(&f, b"v2").unwrap();
        let p = compute(&l, &o).unwrap();
        let e = p.entries.iter().find(|e| e.source == "chronos").unwrap();
        assert_eq!(
            (e.status, e.effective, e.group),
            (Status::Pass, Status::Inconclusive, Group::Simulation)
        );
        assert!(e.stale.as_deref().unwrap().contains("changed"));
        assert_eq!(p.groups.simulation.verdict, Status::Inconclusive);
        assert!(gate(&p, &[req("chronos")]).checks[0]
            .reason
            .contains("is stale"));
    }

    #[test]
    fn informational_records_never_decide_a_group() {
        let mut l = Ledger::open_in_memory().unwrap();
        for name in [
            "raft-power-loss-explore-envelope",
            "computemesh-worker-crash-r11-min-minimize-envelope",
        ] {
            l.append_at(fixture("valid", name), "2026-12-20T10:00:00Z")
                .unwrap();
        }
        add(
            &mut l,
            "computemesh",
            "job-1",
            Status::Info,
            "2026-12-20T10:00:00Z",
            1,
        );
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        assert!(p.entries.is_empty());
        assert_eq!(p.groups.operational.verdict, Status::Inconclusive);
        assert_eq!(p.groups.simulation.verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[]).verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[req("chronos")]).checks[0].reason, "no evidence");
    }

    #[test]
    fn a_malformed_passing_simulation_counts_as_inconclusive_everywhere() {
        // A run that says pass but lacks its replay command: it keeps its
        // recorded and effective status for display, and counts as
        // inconclusive in the groups, the counts, and every gate.
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(
            fixture("invalid", "pass-without-replay"),
            "2026-12-20T10:00:00Z",
        )
        .unwrap();
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        let e = &p.entries[0];
        assert_eq!(
            (e.status, e.effective, e.counted_status, e.group),
            (
                Status::Pass,
                Status::Pass,
                Status::Inconclusive,
                Group::Operational
            )
        );
        assert!(e
            .contract_error
            .as_deref()
            .unwrap()
            .contains("detail.replay is missing"));
        let op = &p.groups.operational;
        assert_eq!(
            (op.subjects, op.pass, op.inconclusive, op.contract_errors),
            (1, 0, 1, 1)
        );
        assert_eq!(p.groups.simulation.subjects, 0);
        assert_eq!(p.verdict, Status::Inconclusive);
        assert_eq!(gate(&p, &[]).verdict, Status::Inconclusive);
        let r = gate(&p, &[req("chronos")]);
        assert_eq!(r.verdict, Status::Inconclusive);
        assert!(
            r.checks[0].reason.contains("is inconclusive"),
            "{}",
            r.checks[0].reason
        );
        // The JSON carries all three statuses.
        let v = serde_json::to_value(e).unwrap();
        assert_eq!(
            (
                v["status"].as_str(),
                v["effective"].as_str(),
                v["counted_status"].as_str()
            ),
            (Some("pass"), Some("pass"), Some("inconclusive"))
        );
        // A consistency error is handled the same way, and a fail stays a fail.
        l.append_at(
            fixture("invalid", "failing-list-disagrees-with-count"),
            "2026-12-20T10:00:00Z",
        )
        .unwrap();
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        let torn = p
            .entries
            .iter()
            .find(|e| e.subject.ends_with("power-later-torn"))
            .unwrap();
        assert_eq!(
            (torn.counted_status, torn.group),
            (Status::Fail, Group::Operational)
        );
        assert!(torn
            .contract_error
            .as_deref()
            .unwrap()
            .contains("inconsistent:"));
        assert_eq!(p.verdict, Status::Fail);
    }

    #[test]
    fn a_broken_contract_claim_stays_operational_and_cannot_pass() {
        // Claims a pass while an invariant failed: not a simulation, not a pass.
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(
            fixture("invalid", "pass-with-failed-invariant"),
            "2026-12-20T10:00:00Z",
        )
        .unwrap();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-12-20T10:00:00Z",
            1,
        );
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        let e = p.entries.iter().find(|e| e.source == "chronos").unwrap();
        assert_eq!(
            (e.status, e.effective, e.group),
            (Status::Pass, Status::Pass, Group::Operational)
        );
        assert_eq!(e.counted(), Status::Inconclusive);
        assert!(e
            .contract_error
            .as_deref()
            .unwrap()
            .contains("1 invariant(s) failed"));
        assert_eq!(p.groups.operational.contract_errors, 1);
        assert_eq!(p.verdict, Status::Inconclusive);
        assert!(gate(&p, &[req("chronos")]).checks[0]
            .reason
            .contains("claims chronos.simulation-evidence/1"));
        // PG-02: counts follow what is counted, not the displayed status.
        assert_eq!(e.counted_status, Status::Inconclusive);
        let op = &p.groups.operational;
        assert_eq!((op.pass, op.fail, op.inconclusive), (1, 0, 1));
        assert_eq!(p.counts(), (1, 0, 1));
        let g = gate(&p, &[]);
        assert_eq!(g.verdict, Status::Inconclusive);
        assert!(
            g.checks[0]
                .reason
                .contains("1 pass, 0 fail, 1 inconclusive"),
            "{}",
            g.checks[0].reason
        );
        // A failure labelled as a simulation from a foreign source still fails
        // operational posture: a label cannot hide it.
        let mut hidden = fixture("invalid", "foreign-source");
        hidden.status = Status::Fail;
        l.append_at(hidden, "2026-12-20T10:00:00Z").unwrap();
        let p = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        assert_eq!(p.verdict, Status::Fail);
        assert_eq!(gate(&p, &[]).verdict, Status::Fail);
    }

    #[test]
    fn showing_one_source_never_changes_a_verdict() {
        let mut l = exp_0047();
        add(
            &mut l,
            "codeproof",
            "api",
            Status::Pass,
            "2026-12-20T10:00:00Z",
            1,
        );
        let full = compute(&l, &opts("2026-12-20T11:00:00Z", None)).unwrap();
        let shown = full.clone().show_source("codeproof");
        assert_eq!(shown.entries.len(), 1);
        assert_eq!(shown.verdict, full.verdict);
        assert_eq!(shown.groups.simulation.verdict, Status::Fail);
        let s = shown.shown.as_ref().unwrap();
        assert_eq!((s.entries, s.of), (1, 7));
        let only_chronos = full.show_source("chronos");
        assert_eq!(
            only_chronos.verdict,
            Status::Pass,
            "still the operational verdict"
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
