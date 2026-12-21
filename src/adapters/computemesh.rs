//! ComputeMesh adapter: runs a `cmesh` command and records the job outcome.
//!
//! Only commands that wait for a job carry an outcome (`cmesh submit --wait`
//! and `cmesh wait <id>`); `cmesh submit` without `--wait` is recorded as
//! `info` (accepted, outcome unknown). Every other subcommand is passed
//! through and not recorded.
//!
//! There are two separate paths, and neither accepts a job on its exit code
//! alone:
//!
//! * **`--json` (ComputeMesh 1.3+, schema `computemesh.cli/v1`)**: stdout
//!   must hold exactly one document of the kind the command prints
//!   (`submitted` for `submit`, `job` for `wait`), whose job id matches the
//!   command's. `pass` needs all of: exit 0, `state: "succeeded"`,
//!   `finished: true`, `durable: true` and task counts that agree. A
//!   `failed` or `cancelled` job is `fail` (exit 2, or exit 0 recorded as a
//!   protocol inconsistency). Anything else — no document, several,
//!   truncated JSON, another schema or kind, a missing id or state, an
//!   unknown state, a non-durable outcome, contradicting fields, exit 2
//!   without a document (a usage error) or an interrupted `cmesh` — is
//!   `inconclusive`. There is no fallback to text or to the exit code.
//! * **Text (ComputeMesh 1.2.3 and earlier)**: the job summary line
//!   `job 7 "name": 2 succeeded, 1 failed, … of 3 (finished in 4s)` is read.
//!   A summary showing failed or cancelled tasks is `fail`. Text output
//!   cannot show that an outcome is durable, so a successful summary is
//!   `inconclusive`, never `pass`; and exit 2 without a summary (a usage
//!   error) is not a failed job.
//!
//! Unknown extra fields in a document are ignored (`v1` may add fields);
//! unknown or invalid values of the fields a verdict rests on are not.
//!
//! Phase 1 replaces this wrapper with a native client for the ComputeMesh wire
//! protocol (docs/protocol.md in ComputeMesh), which also gives per-task detail.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::evidence::{sha256_hex, source, NewRecord, Status};

pub const KIND: &str = "mesh_job";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The command blocks until a job finishes and reports its outcome.
    Outcome,
    /// `submit` without `--wait`.
    Submitted,
    /// Anything else: run, do not record.
    Passthrough,
}

/// The arguments before a `--` (after it they belong to the task).
fn own_args(args: &[String]) -> Vec<&str> {
    args.iter()
        .map(String::as_str)
        .take_while(|a| *a != "--")
        .collect()
}

pub fn classify(args: &[String]) -> Mode {
    let own = own_args(args);
    match own.first().copied() {
        Some("wait") => Mode::Outcome,
        Some("submit") if own.iter().any(|a| *a == "--wait" || *a == "-w") => Mode::Outcome,
        Some("submit") => Mode::Submitted,
        _ => Mode::Passthrough,
    }
}

/// `--json` was asked for (before any `--`).
pub fn json_requested(args: &[String]) -> bool {
    own_args(args).contains(&"--json")
}

/// The job id of `cmesh wait [flags] <id>`.
pub fn wait_target(args: &[String]) -> Option<u64> {
    let own = own_args(args);
    if own.first() != Some(&"wait") {
        return None;
    }
    own.iter().skip(1).find_map(|a| a.parse().ok())
}

/// Parse `submitted job 7 (300 tasks)` from cmesh's text output.
pub fn parse_submitted(line: &str) -> Option<(u64, u64)> {
    let rest = line.trim().strip_prefix("submitted job ")?;
    let (id, rest) = rest.split_once(' ')?;
    let tasks = rest.trim_start_matches('(').split_whitespace().next()?;
    Some((id.parse().ok()?, tasks.parse().ok()?))
}

/// Schema of `cmesh … --json` output that this build reads: ComputeMesh 1.3
/// and later (docs/json-output.md in the ComputeMesh repository). Every 1.x
/// release prints `computemesh.cli/v1`; a breaking change gets a new id,
/// which is refused rather than guessed at.
pub const JSON_SCHEMA: &str = "computemesh.cli/v1";

/// Check that `doc` is a `cmesh --json` document of [`JSON_SCHEMA`] and of
/// `kind`. A `kind: "error"` document is returned as the error.
pub fn check_json(doc: &Value, kind: &str) -> Result<()> {
    if !doc.is_object() {
        bail!("cmesh printed JSON that is not an object where a {kind:?} document was expected");
    }
    let schema = doc["schema"].as_str().unwrap_or("none");
    if schema != JSON_SCHEMA {
        bail!(
            "cmesh printed JSON of schema {schema:?}; this intelos reads {JSON_SCHEMA:?} \
             (ComputeMesh 1.3 or later is needed)"
        );
    }
    match doc["kind"].as_str() {
        Some(k) if k == kind => Ok(()),
        Some("error") => bail!(
            "cmesh: {}",
            doc["error"].as_str().unwrap_or("unknown error")
        ),
        Some(other) => bail!("cmesh printed a {other:?} document where {kind:?} was expected"),
        None => bail!("cmesh printed a document with no \"kind\" where {kind:?} was expected"),
    }
}

/// Walks a JSON text and fails on the first object that repeats a key, at
/// any depth. `serde_json::Value` keeps the last of repeated keys, so
/// `"state":"failed","state":"succeeded"` would read as success (A-1).
struct NoDuplicateKeys;

impl<'de> serde::Deserialize<'de> for NoDuplicateKeys {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = NoDuplicateKeys;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut seen = std::collections::HashSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate key {key:?}")));
                    }
                    map.next_value::<NoDuplicateKeys>()?;
                }
                Ok(NoDuplicateKeys)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<NoDuplicateKeys>()?.is_some() {}
                Ok(NoDuplicateKeys)
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(NoDuplicateKeys)
            }
        }
        d.deserialize_any(V)
    }
}

/// Read stdout of a `cmesh … --json` command: exactly one non-blank line,
/// holding one `computemesh.cli/v1` document of `kind`. Empty stdout, text,
/// truncated JSON, several documents, another schema or kind, and `error`
/// documents are refused with a message that says what was printed.
pub fn read_one_document(stdout: &str, kind: &str) -> Result<Value> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    match lines.len() {
        0 => bail!(
            "cmesh printed nothing on stdout where one {kind:?} document was expected: \
             ComputeMesh 1.3 or later is needed (an older cmesh rejects --json as a usage \
             error; see its message above)"
        ),
        1 => {}
        n => {
            let docs = lines
                .iter()
                .filter(|l| serde_json::from_str::<Value>(l).is_ok_and(|v| v.is_object()))
                .count();
            bail!(
                "cmesh printed {n} lines on stdout ({docs} of them JSON documents) where exactly \
                 one {kind:?} document is expected; none of them is used"
            );
        }
    }
    let text = lines[0];
    let doc: Value = serde_json::from_str(text).map_err(|e| {
        let shown: String = text.chars().take(200).collect();
        anyhow::anyhow!("cmesh printed something that is not one JSON document ({e}): {shown}")
    })?;
    serde_json::from_str::<NoDuplicateKeys>(text).map_err(|e| {
        anyhow::anyhow!(
            "cmesh printed a JSON document that repeats a key ({e}); a document with \
             duplicate keys is ambiguous and is not used"
        )
    })?;
    check_json(&doc, kind)?;
    Ok(doc)
}

/// The fields of a ComputeMesh `Job` that a verdict rests on. A field that
/// is missing or of the wrong type is `None`, and never read as success.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JobView {
    pub id: Option<u64>,
    pub state: Option<String>,
    pub finished: Option<bool>,
    pub durable: Option<bool>,
    pub total: Option<u64>,
    pub succeeded: Option<u64>,
    pub failed: Option<u64>,
    pub cancelled: Option<u64>,
    pub pending: Option<u64>,
    pub running: Option<u64>,
    pub cancel_reason: Option<String>,
    /// Task counts that are missing, `null` or not a non-negative integer.
    /// A success needs every count (IOS-CM-07).
    pub count_problems: Vec<String>,
}

/// The task counts every v1 `Job` carries (docs/json-output.md, Job).
pub const TASK_COUNTS: [&str; 6] = [
    "total",
    "succeeded",
    "failed",
    "cancelled",
    "pending",
    "running",
];

/// `None` and a message unless `v` is a non-negative integer.
fn count(v: &Value, what: &str) -> (Option<u64>, Option<String>) {
    match v {
        Value::Null => (None, Some(format!("{what} is null"))),
        v => match v.as_u64() {
            Some(n) => (Some(n), None),
            None => (
                None,
                Some(format!("{what} is not a non-negative integer ({v})")),
            ),
        },
    }
}

impl JobView {
    pub fn from_json(job: &Value) -> Self {
        let mut counts = [None; 6];
        let mut count_problems = Vec::new();
        for (slot, name) in counts.iter_mut().zip(TASK_COUNTS) {
            if job.get(name).is_none() {
                count_problems.push(format!("the job document has no {name:?} task count"));
                continue;
            }
            let (n, problem) = count(&job[name], &format!("job.{name}"));
            *slot = n;
            count_problems.extend(problem);
        }
        let [total, succeeded, failed, cancelled, pending, running] = counts;
        JobView {
            id: job["id"].as_u64(),
            state: job["state"].as_str().map(str::to_string),
            finished: job["finished"].as_bool(),
            durable: job["durable"].as_bool(),
            total,
            succeeded,
            failed,
            cancelled,
            pending,
            running,
            cancel_reason: job["cancel_reason"].as_str().map(str::to_string),
            count_problems,
        }
    }
}

/// True only for the `state` of a job that finished with every task
/// succeeded. Any other value, including one added by a later ComputeMesh,
/// is not success.
pub fn state_is_success(state: &str) -> bool {
    state == "succeeded"
}

/// What a `cmesh` run showed, and the verdict it supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    pub status: Status,
    /// Why the verdict is what it is when it is not a clean pass, most
    /// important first. Empty for a pass.
    pub reasons: Vec<String>,
    /// The output could not be used as a document at all (`--json` only).
    pub document_problem: Option<String>,
    /// `cmesh` contradicted its own contract, e.g. exit 0 for a cancelled job.
    pub protocol_inconsistency: Option<String>,
    /// `json` or `text`.
    pub interface: &'static str,
    pub job_id: Option<u64>,
    pub tasks: Option<u64>,
    pub job: Option<JobView>,
}

impl Assessment {
    fn new(interface: &'static str) -> Self {
        Assessment {
            status: Status::Inconclusive,
            reasons: Vec::new(),
            document_problem: None,
            protocol_inconsistency: None,
            interface,
            job_id: None,
            tasks: None,
            job: None,
        }
    }

    fn inconclusive(mut self, why: impl Into<String>) -> Self {
        self.status = Status::Inconclusive;
        self.reasons.push(why.into());
        self
    }
}

fn exit_label(exit: Option<i32>) -> String {
    exit.map_or("was killed by a signal".to_string(), |c| {
        format!("exited {c}")
    })
}

const INTERRUPTED: &str =
    "cmesh was interrupted (killed by a signal) before it reported an outcome";

/// The verdict for a finished `job` as reported with `--json`, given the
/// job id the command was about and `cmesh`'s exit code.
fn judge_job(
    // `submit`: the document's `tasks` (`Some(None)` when absent).
    reported_tasks: Option<Option<&Value>>,
    mut a: Assessment,
    job: JobView,
    expected_id: Option<u64>,
    exit: Option<i32>,
) -> Assessment {
    a.job = Some(job.clone());
    let mut problems = Vec::new();
    match (job.id, expected_id) {
        (None, _) => problems.push("the job document has no job id".to_string()),
        (_, None) => problems.push("the job id this command is about is not known".to_string()),
        (Some(got), Some(want)) if got != want => problems.push(format!(
            "the job document is about job {got}, but the command is about job {want}"
        )),
        _ => {}
    }
    let Some(state) = job.state.clone() else {
        problems.push("the job document has no job state".to_string());
        a.reasons.extend(problems);
        return a;
    };
    if !problems.is_empty() {
        a.reasons.extend(problems);
        return a;
    }
    if exit.is_none() {
        return a.inconclusive(INTERRUPTED);
    }
    let n = |v: Option<u64>| v.map_or("missing".to_string(), |v| v.to_string());
    match state.as_str() {
        "succeeded" => {
            let mut why = Vec::new();
            if exit != Some(0) {
                why.push(format!(
                    "cmesh {} but reported job state \"succeeded\"",
                    exit_label(exit)
                ));
            }
            match job.finished {
                Some(true) => {}
                Some(false) => why.push("the job reports \"succeeded\" but finished: false".into()),
                None => why.push("the job document has no \"finished\" flag".into()),
            }
            match job.durable {
                Some(true) => {}
                Some(false) => why.push(
                    "the outcome is not durable (durable: false): it is not committed to the \
                     coordinator's database"
                        .into(),
                ),
                None => why.push(
                    "the job document has no \"durable\" flag: the outcome is not known to be \
                     committed"
                        .into(),
                ),
            }
            // IOS-CM-07: every task count must be there, well formed, and
            // agree with the state; a count that is absent is not zero.
            why.extend(job.count_problems.iter().cloned());
            for (name, v) in [
                ("failed", job.failed),
                ("cancelled", job.cancelled),
                ("pending", job.pending),
                ("running", job.running),
            ] {
                if v.is_some_and(|v| v > 0) {
                    why.push(format!(
                        "conflicting terminal state: \"succeeded\" with {} {name} task(s)",
                        n(v)
                    ));
                }
            }
            match (job.succeeded, job.total) {
                (Some(_), Some(0)) => why.push(
                    "conflicting terminal state: \"succeeded\" with a total of 0 tasks".into(),
                ),
                (Some(s), Some(t)) if s != t => why.push(format!(
                    "conflicting terminal state: \"succeeded\" with {s} of {t} tasks succeeded"
                )),
                _ => {}
            }
            match reported_tasks {
                None => {}
                Some(None) => why.push("the submitted document has no \"tasks\" count".into()),
                Some(Some(reported)) => match (
                    count(reported, "the submitted document's \"tasks\""),
                    job.total,
                ) {
                    ((_, Some(problem)), _) => why.push(problem),
                    ((Some(t), _), Some(total)) if t != total => why.push(format!(
                        "the submitted document reports {t} tasks but the job's total is {total}"
                    )),
                    _ => {}
                },
            }
            if let Some(r) = &job.cancel_reason {
                why.push(format!(
                    "conflicting terminal state: \"succeeded\" with a cancel reason ({r})"
                ));
            }
            if why.is_empty() {
                a.status = Status::Pass;
            } else {
                a.status = Status::Inconclusive;
                a.reasons.extend(why);
            }
            a
        }
        st @ ("failed" | "cancelled") => {
            if job.finished != Some(true) {
                return a.inconclusive(format!(
                    "conflicting terminal state: {st:?} but finished is {}",
                    job.finished.map_or("missing".into(), |f| f.to_string())
                ));
            }
            let counted = match st {
                "failed" => job.failed.is_none_or(|f| f > 0),
                _ => job.cancelled.is_none_or(|c| c > 0) || job.cancel_reason.is_some(),
            };
            if !counted {
                return a.inconclusive(format!(
                    "conflicting terminal state: {st:?} with 0 {st} tasks"
                ));
            }
            match exit {
                Some(2) => {
                    a.status = Status::Fail;
                    a.reasons.push(format!("job {st}"));
                }
                Some(0) => {
                    a.status = Status::Fail;
                    a.reasons.push(format!("job {st}"));
                    a.protocol_inconsistency = Some(format!(
                        "cmesh exited 0 for a {st} job; ComputeMesh 1.3 exits 2"
                    ));
                }
                other => {
                    return a.inconclusive(format!(
                        "cmesh {} with a {st:?} job document",
                        exit_label(other)
                    ))
                }
            }
            if job.durable != Some(true) {
                a.reasons
                    .push("the outcome is not reported durable".to_string());
            }
            a
        }
        other => a.inconclusive(format!(
            "job state {other:?} is not a terminal state known to this intelos; not counted as \
             success"
        )),
    }
}

/// What the stdout of a `--json` command must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// `cmesh submit --json [--wait]`: a `submitted` document.
    Submitted { wait: bool },
    /// `cmesh wait --json <id>`: a `job` document about job `id`.
    Job { id: Option<u64> },
}

/// [`assess_json`] on raw stdout bytes. Output that is not valid UTF-8 is
/// not a `computemesh.cli/v1` document (A-3).
pub fn assess_json_bytes(stdout: &[u8], exit: Option<i32>, expect: Expect) -> Assessment {
    match std::str::from_utf8(stdout) {
        Ok(text) => assess_json(text, exit, expect),
        Err(e) => {
            let problem = format!(
                "cmesh printed {} bytes on stdout that are not valid UTF-8 (first bad byte at \
                 offset {}); that is not a computemesh.cli/v1 document",
                stdout.len(),
                e.valid_up_to()
            );
            let mut a = Assessment::new("json");
            if exit.is_none() {
                a = a.inconclusive(INTERRUPTED);
            }
            a = a.inconclusive(problem.clone());
            a.document_problem = Some(problem);
            a
        }
    }
}

/// The verdict for a `cmesh … --json` run (ComputeMesh 1.3+).
pub fn assess_json(stdout: &str, exit: Option<i32>, expect: Expect) -> Assessment {
    let a = Assessment::new("json");
    // Killed before it printed anything: say so, not that an older cmesh
    // may have rejected --json (A-4).
    if exit.is_none() && stdout.trim().is_empty() {
        let mut a = a.inconclusive(INTERRUPTED);
        a.document_problem =
            Some("cmesh was interrupted (killed by a signal) before it printed a document".into());
        return a;
    }
    let kind = match expect {
        Expect::Submitted { .. } => "submitted",
        Expect::Job { .. } => "job",
    };
    let doc = match read_one_document(stdout, kind) {
        Ok(doc) => doc,
        Err(e) => {
            // An interrupted cmesh explains a missing document best.
            let mut a = if exit.is_none() {
                a.inconclusive(INTERRUPTED)
            } else {
                a
            };
            a = a.inconclusive(e.to_string());
            a.document_problem = Some(e.to_string());
            if exit == Some(2) && stdout.trim().is_empty() {
                a.reasons.push(
                    "exit 2 with no JSON document is a usage error (or a cmesh older than 1.3), \
                     not a failed or cancelled job"
                        .into(),
                );
            }
            return a;
        }
    };
    match expect {
        Expect::Submitted { wait } => {
            let mut a = a;
            a.job_id = doc["job_id"].as_u64();
            a.tasks = doc["tasks"].as_u64();
            let Some(job_id) = a.job_id else {
                return a.inconclusive("the submitted document has no job id");
            };
            if !wait {
                if exit == Some(0) {
                    a.status = Status::Info;
                    return a;
                }
                return a.inconclusive(format!("cmesh {}", exit_label(exit)));
            }
            if !doc["job"].is_object() {
                return a.inconclusive(
                    "submit --wait printed no finished job (\"job\" is not an object)",
                );
            }
            judge_job(
                Some(doc.get("tasks")),
                a,
                JobView::from_json(&doc["job"]),
                Some(job_id),
                exit,
            )
        }
        Expect::Job { id } => {
            let mut a = a;
            if !doc["job"].is_object() {
                a.job_id = id;
                return a.inconclusive("the job document has no \"job\" object");
            }
            let job = JobView::from_json(&doc["job"]);
            a.job_id = id.or(job.id);
            a.tasks = job.total;
            judge_job(None, a, job, id, exit)
        }
    }
}

/// One `job 7 "name": 2 succeeded, 1 failed, 1 cancelled, 0 running, 0
/// pending of 4 (finished in 3s)` summary line of ComputeMesh 1.2.x.
pub fn parse_text_summary(line: &str, id: u64) -> Option<JobView> {
    let line = line.rsplit('\r').next()?.trim();
    line.strip_prefix(&format!("job {id} \""))?;
    // The name may hold anything; the counts after it have a fixed shape.
    for (at, _) in line.rmatch_indices("\": ") {
        if let Some(mut j) = parse_counts(&line[at + 3..]) {
            j.id = Some(id);
            return Some(j);
        }
    }
    None
}

fn parse_counts(s: &str) -> Option<JobView> {
    let (counts, rest) = s.rsplit_once(" (")?;
    let rest = rest.strip_suffix(')')?;
    let (counts, total) = counts.rsplit_once(" of ")?;
    let mut j = JobView {
        total: Some(total.trim().parse().ok()?),
        finished: Some(rest.starts_with("finished")),
        cancelled: Some(0),
        ..JobView::default()
    };
    for part in counts.split(", ") {
        let (n, word) = part.trim().split_once(' ')?;
        let n: u64 = n.parse().ok()?;
        match word {
            "succeeded" => j.succeeded = Some(n),
            "failed" => j.failed = Some(n),
            "cancelled" => j.cancelled = Some(n),
            "running" => j.running = Some(n),
            "pending" => j.pending = Some(n),
            _ => return None,
        }
    }
    (j.succeeded.is_some() && j.failed.is_some() && j.running.is_some() && j.pending.is_some())
        .then_some(j)
}

/// The verdict for a text-mode run (ComputeMesh 1.2.3 and earlier). Never
/// `pass`: text output cannot show that an outcome is durable, and the exit
/// codes of older releases are ambiguous.
pub fn assess_text(
    stdout: &str,
    exit: Option<i32>,
    mode: &Mode,
    wait_id: Option<u64>,
) -> Assessment {
    let mut a = Assessment::new("text");
    let submitted = stdout.lines().find_map(parse_submitted);
    a.job_id = submitted.map(|(id, _)| id).or(wait_id);
    a.tasks = submitted.map(|(_, n)| n);
    if *mode == Mode::Submitted {
        return match (exit, submitted) {
            (Some(0), Some(_)) => {
                a.status = Status::Info;
                a
            }
            (Some(0), None) => {
                a.inconclusive("cmesh exited 0 but printed no \"submitted job\" line")
            }
            _ => a.inconclusive(format!("cmesh {}", exit_label(exit))),
        };
    }
    let mut summary = None;
    let mut cancel_line = false;
    if let Some(id) = a.job_id {
        for line in stdout.lines() {
            if let Some(j) = parse_text_summary(line, id) {
                summary = Some(j);
                cancel_line = false;
            } else if summary.is_some() && line.trim_start().starts_with("cancelled: ") {
                cancel_line = true;
            }
        }
    }
    if let Some(j) = &mut summary {
        if a.tasks.is_none() {
            a.tasks = j.total;
        }
        let failed = j.failed.unwrap_or(0) > 0;
        let cancelled = j.cancelled.unwrap_or(0) > 0 || cancel_line;
        j.state = Some(
            match (j.finished, failed, cancelled) {
                (Some(true), true, _) => "failed",
                (Some(true), false, true) => "cancelled",
                (Some(true), false, false) => "succeeded",
                _ => "running",
            }
            .to_string(),
        );
    }
    a.job = summary.clone();
    let state = summary.as_ref().and_then(|j| j.state.clone());
    match (exit, state.as_deref()) {
        (None, _) => a.inconclusive(INTERRUPTED),
        (Some(2), Some(st @ ("failed" | "cancelled"))) => {
            a.status = Status::Fail;
            a.reasons.push(format!("job {st}"));
            a
        }
        (Some(0), Some(st @ ("failed" | "cancelled"))) => {
            a.status = Status::Fail;
            a.reasons.push(format!("job {st}"));
            a.protocol_inconsistency = Some(format!(
                "cmesh exited 0 for a {st} job (ComputeMesh 1.2.1 and earlier did)"
            ));
            a
        }
        (Some(0), Some("succeeded")) => a.inconclusive(
            "cmesh's text output reports success, but text output cannot show the outcome is \
             durable; use --json (ComputeMesh 1.3+) for conclusive evidence",
        ),
        (Some(2), None) => match submitted {
            Some((id, _)) => a.inconclusive(format!(
                "cmesh exited 2 after submitting job {id} but printed no summary for it; the \
                 job's outcome is unknown (exit 2 alone is not evidence)"
            )),
            None => a.inconclusive(
                "cmesh exited 2 without a job summary: a usage error, not a failed or cancelled \
                 job",
            ),
        },
        (Some(c), None) => a.inconclusive(format!(
            "cmesh exited {c} without a job summary; an exit code alone is not evidence"
        )),
        (Some(c), Some(st)) => a.inconclusive(format!(
            "cmesh exited {c} with a job summary showing {st:?}"
        )),
    }
}

pub struct MeshRun {
    pub exit_code: Option<i32>,
    pub record: Option<NewRecord>,
}

fn binary() -> PathBuf {
    std::env::var_os("INTELOS_CMESH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cmesh"))
}

/// Run `cmesh <args>`, echoing its output, and build the record for it.
pub fn run(args: &[String], subject: Option<&str>) -> Result<MeshRun> {
    if args.is_empty() {
        bail!("nothing to run: use `intelos mesh -- submit -r 1:10 --wait --json -- echo {{i}}`");
    }
    let mode = classify(args);
    let json_mode = json_requested(args);
    let wait_id = wait_target(args);
    let bin = binary();
    let started = Instant::now();
    let started_at = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
    let mut child = Command::new(&bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| {
            format!(
                "running `{}` (is ComputeMesh installed? set INTELOS_CMESH)",
                bin.display()
            )
        })?;

    // Read stdout as bytes and echo it unchanged. Nothing here returns
    // early: the child is always reaped, and a read error or bytes that are
    // not UTF-8 become part of the evidence instead of an error (A-3).
    let mut raw: Vec<u8> = Vec::new();
    let mut read_error: Option<String> = None;
    {
        let stdout = child.stdout.take().expect("stdout is piped");
        let mut reader = BufReader::new(stdout);
        let mut out = std::io::stdout();
        let mut echo = true;
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    // A closed stdout (`intelos mesh … | head`) stops the
                    // echo, not the run.
                    if echo && out.write_all(&buf).is_err() {
                        echo = false;
                    }
                    raw.extend_from_slice(&buf);
                }
                Err(e) => {
                    read_error = Some(format!("reading cmesh's stdout failed: {e}"));
                    // Stop reading; make sure the child cannot block on a
                    // full pipe while we wait for it.
                    let _ = child.kill();
                    break;
                }
            }
        }
        let _ = out.flush();
    }
    let exit = child.wait()?.code();
    let all = String::from_utf8_lossy(&raw).into_owned();
    let tail: Vec<String> = {
        let lines: Vec<&str> = all.lines().collect();
        lines[lines.len().saturating_sub(20)..]
            .iter()
            .map(|l| l.to_string())
            .collect()
    };
    let elapsed = started.elapsed().as_secs_f64();

    if mode == Mode::Passthrough {
        return Ok(MeshRun {
            exit_code: exit,
            record: None,
        });
    }
    let a = if json_mode {
        let expect = match (&mode, args.first().map(String::as_str)) {
            (Mode::Outcome, Some("wait")) => Expect::Job { id: wait_id },
            (Mode::Outcome, _) => Expect::Submitted { wait: true },
            _ => Expect::Submitted { wait: false },
        };
        assess_json_bytes(&raw, exit, expect)
    } else {
        assess_text(&all, exit, &mode, wait_id)
    };
    let a = match read_error {
        // Whatever was read, the output is incomplete: never a verdict.
        Some(e) => {
            let mut a = a;
            if a.status != Status::Inconclusive {
                a.status = Status::Inconclusive;
                a.reasons.insert(0, e);
            } else {
                a.reasons.push(e);
            }
            a.protocol_inconsistency = None;
            a
        }
        None => a,
    };
    for r in &a.reasons {
        if a.status != Status::Pass {
            eprintln!("intelos: {r}");
        }
    }
    if let Some(p) = &a.protocol_inconsistency {
        eprintln!("intelos: protocol inconsistency: {p}");
    }
    let job_id = a.job_id.or(wait_id);
    let subject = subject
        .map(str::to_string)
        .or_else(|| job_id.map(|id| format!("job-{id}")))
        .unwrap_or_else(|| "unknown-job".into());
    let mut what = match (a.status, a.reasons.first()) {
        (_, Some(why)) => why.clone(),
        (Status::Info, None) => "submitted".to_string(),
        (Status::Pass, None) => "all tasks succeeded; outcome durable".to_string(),
        _ => format!("cmesh {}", exit_label(exit)),
    };
    if let Some(p) = &a.protocol_inconsistency {
        what = format!("{what}; protocol inconsistency: {p}");
    }
    let tasks = a.tasks.or(a.job.as_ref().and_then(|j| j.total));
    let title = format!(
        "ComputeMesh {} · {}{} · {}",
        a.status.as_str().to_ascii_uppercase(),
        subject,
        job_id
            .map(|id| match tasks {
                Some(n) => format!(" (job {id}, {n} tasks)"),
                None => format!(" (job {id})"),
            })
            .unwrap_or_default(),
        what
    );
    let job = a.job.clone().unwrap_or_default();
    let detail = json!({
        "args": args,
        "interface": a.interface,
        "job_id": job_id,
        "tasks": tasks,
        "exit_code": exit,
        "job_state": job.state,
        "job_finished": job.finished,
        "job_durable": job.durable,
        "json_problem": a.document_problem,
        "protocol_inconsistency": a.protocol_inconsistency,
        "reasons": a.reasons,
        "started_at": started_at,
        "elapsed_s": (elapsed * 1000.0).round() / 1000.0,
        "stdout_tail": tail,
    });
    // Every run is distinct evidence, even with identical arguments.
    let payload = format!(
        "{}\0{:?}\0{:?}\0{}",
        args.join("\u{1f}"),
        exit,
        SystemTime::now(),
        all
    );
    Ok(MeshRun {
        exit_code: exit,
        record: Some(NewRecord {
            source: source::COMPUTEMESH.into(),
            subject,
            kind: KIND.into(),
            status: a.status,
            title,
            detail,
            payload_sha256: sha256_hex(payload.as_bytes()),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A complete v1 `Job` as ComputeMesh 1.3 prints it.
    fn job(id: u64, state: &str) -> Value {
        let (succeeded, failed, cancelled) = match state {
            "succeeded" => (3, 0, 0),
            "failed" => (2, 1, 0),
            "cancelled" => (1, 0, 2),
            _ => (0, 0, 0),
        };
        json!({"id": id, "name": "t", "state": state, "finished": true, "durable": true,
               "service": false, "total": 3, "pending": 0, "running": 0,
               "succeeded": succeeded, "failed": failed, "cancelled": cancelled,
               "elapsed_ms": 5, "blocked_reasons": [], "depends_on": [],
               "cancel_reason": null, "endpoints": [], "restarts": 0})
    }

    fn submitted(job: Value) -> String {
        json!({"schema": JSON_SCHEMA, "kind": "submitted", "job_id": 5, "tasks": 3, "job": job})
            .to_string()
    }

    fn with(mut v: Value, key: &str, val: Value) -> Value {
        v[key] = val;
        v
    }

    fn without(mut v: Value, key: &str) -> Value {
        v.as_object_mut().unwrap().remove(key);
        v
    }

    const WAIT: Expect = Expect::Submitted { wait: true };

    fn verdict(stdout: &str, exit: Option<i32>) -> Assessment {
        assess_json(stdout, exit, WAIT)
    }

    #[test]
    fn classifies_commands() {
        assert_eq!(
            classify(&s(&["submit", "-r", "1:3", "--wait", "--", "echo"])),
            Mode::Outcome
        );
        assert_eq!(classify(&s(&["submit", "-w", "--", "echo"])), Mode::Outcome);
        assert_eq!(classify(&s(&["wait", "3"])), Mode::Outcome);
        assert_eq!(
            classify(&s(&["submit", "--", "sleep", "--wait"])),
            Mode::Submitted,
            "--wait after -- belongs to the task"
        );
        assert_eq!(classify(&s(&["status"])), Mode::Passthrough);
        assert!(json_requested(&s(&["wait", "--json", "3"])));
        assert!(!json_requested(&s(&["submit", "--", "tool", "--json"])));
        assert_eq!(wait_target(&s(&["wait", "--json", "12"])), Some(12));
        assert_eq!(wait_target(&s(&["submit", "--wait", "12"])), None);
    }

    #[test]
    fn parses_submitted_line() {
        assert_eq!(
            parse_submitted("submitted job 7 (300 tasks)"),
            Some((7, 300))
        );
        assert_eq!(parse_submitted("job 7 done"), None);
    }

    /// IOS-CM-01: with --json, no usable document is never a pass, whatever
    /// the exit code. There is no fallback to the exit code.
    #[test]
    fn ios_cm_01_missing_json_is_never_a_pass() {
        let ok = job(5, "succeeded");
        let cases: Vec<(&str, String)> = vec![
            ("empty stdout", String::new()),
            ("blank lines", " \n\n".into()),
            ("truncated JSON", submitted(ok.clone())[..40].to_string()),
            (
                "missing schema",
                without(
                    serde_json::from_str(&submitted(ok.clone())).unwrap(),
                    "schema",
                )
                .to_string(),
            ),
            ("missing job state", submitted(without(ok.clone(), "state"))),
            (
                "missing job id",
                without(
                    serde_json::from_str(&submitted(ok.clone())).unwrap(),
                    "job_id",
                )
                .to_string(),
            ),
            ("missing job.id", submitted(without(ok.clone(), "id"))),
            ("job null with --wait", submitted(Value::Null)),
            ("text instead of JSON", "submitted job 5 (3 tasks)\n".into()),
            ("not an object", "[1, 2]".into()),
        ];
        for (name, out) in cases {
            let a = verdict(&out, Some(0));
            assert_eq!(a.status, Status::Inconclusive, "{name}: {a:?}");
            assert!(!a.reasons.is_empty(), "{name} says why");
        }
        // Valid, completed, durable, successful job, exit 0: the one pass.
        let a = verdict(&submitted(ok), Some(0));
        assert_eq!(a.status, Status::Pass, "{a:?}");
        assert!(a.reasons.is_empty());
        assert_eq!((a.job_id, a.tasks), (Some(5), Some(3)));
    }

    /// IOS-CM-02: exactly one document, of the expected kind, about the
    /// expected job; a later document cannot replace an earlier one.
    #[test]
    fn ios_cm_02_exactly_one_document_of_the_expected_kind() {
        let ok = submitted(job(5, "succeeded"));
        let cancelled = submitted(job(5, "cancelled"));
        let err = json!({"schema": JSON_SCHEMA, "kind": "error", "error": "no route"}).to_string();
        for out in [
            format!("{cancelled}\n{ok}\n"),
            format!("{err}\n{ok}\n"),
            format!("{ok}\n{ok}\n"),
            format!("warning: upload 50%\n{ok}\n"),
            format!("{ok}\nsubmitted job 5 (3 tasks)\n"),
        ] {
            let a = verdict(&out, Some(0));
            assert_eq!(a.status, Status::Inconclusive, "{out}: {a:?}");
            assert!(a.document_problem.unwrap().contains("exactly one"));
        }
        // Wrong kind for the command.
        let job_doc = json!({"schema": JSON_SCHEMA, "kind": "job", "job": job(5, "succeeded"),
                             "tasks": [], "tasks_truncated": false})
        .to_string();
        assert_eq!(verdict(&job_doc, Some(0)).status, Status::Inconclusive);
        assert_eq!(
            assess_json(&ok, Some(0), Expect::Job { id: Some(5) }).status,
            Status::Inconclusive
        );
        let odd = json!({"schema": JSON_SCHEMA, "kind": "progress", "job_id": 5}).to_string();
        assert!(verdict(&odd, Some(0))
            .document_problem
            .unwrap()
            .contains("progress"));
        let v2 = json!({"schema": "computemesh.cli/v2", "kind": "submitted", "job_id": 5,
                        "tasks": 3, "job": job(5, "succeeded")})
        .to_string();
        assert!(verdict(&v2, Some(0))
            .document_problem
            .unwrap()
            .contains("v2"));
        let a = verdict(&err, Some(1));
        assert_eq!(a.status, Status::Inconclusive);
        assert!(a.reasons[0].contains("no route"));
        // Mismatched job identities.
        let a = verdict(&submitted(job(6, "succeeded")), Some(0));
        assert_eq!(a.status, Status::Inconclusive);
        assert!(a.reasons[0].contains("job 6"), "{a:?}");
        let a = assess_json(&job_doc, Some(0), Expect::Job { id: Some(9) });
        assert_eq!(a.status, Status::Inconclusive, "{a:?}");
        assert_eq!(
            assess_json(&job_doc, Some(0), Expect::Job { id: Some(5) }).status,
            Status::Pass
        );
        // Unknown extra fields are fine.
        let extra = with(job(5, "succeeded"), "new_field", json!({"x": 1}));
        let mut doc: Value = serde_json::from_str(&submitted(extra)).unwrap();
        doc["also_new"] = json!(true);
        assert_eq!(verdict(&doc.to_string(), Some(0)).status, Status::Pass);
        // Invalid values of required fields are not.
        for (k, v) in [
            ("state", json!(1)),
            ("durable", json!("true")),
            ("finished", json!(1)),
            ("id", json!("5")),
        ] {
            let a = verdict(&submitted(with(job(5, "succeeded"), k, v.clone())), Some(0));
            assert_eq!(a.status, Status::Inconclusive, "{k}={v}");
        }
    }

    /// IOS-CM-03/04: the exit code, `finished` and `durable` are all needed
    /// for a pass, and task counts must agree with the state.
    #[test]
    fn ios_cm_03_04_success_needs_exit_0_finished_and_durable() {
        let ok = job(5, "succeeded");
        for (name, j, exit) in [
            ("exit 2", ok.clone(), Some(2)),
            ("exit 1", ok.clone(), Some(1)),
            ("signal", ok.clone(), None),
            (
                "durable false",
                with(ok.clone(), "durable", json!(false)),
                Some(0),
            ),
            ("durable missing", without(ok.clone(), "durable"), Some(0)),
            (
                "durable null",
                with(ok.clone(), "durable", Value::Null),
                Some(0),
            ),
            (
                "finished false",
                with(ok.clone(), "finished", json!(false)),
                Some(0),
            ),
            ("finished missing", without(ok.clone(), "finished"), Some(0)),
            (
                "failed count",
                with(ok.clone(), "failed", json!(1)),
                Some(0),
            ),
            (
                "cancelled count",
                with(ok.clone(), "cancelled", json!(1)),
                Some(0),
            ),
            (
                "running count",
                with(ok.clone(), "running", json!(1)),
                Some(0),
            ),
            (
                "short count",
                with(ok.clone(), "succeeded", json!(2)),
                Some(0),
            ),
            (
                "cancel reason",
                with(ok.clone(), "cancel_reason", json!("dep failed")),
                Some(0),
            ),
        ] {
            let a = verdict(&submitted(j), exit);
            assert_eq!(a.status, Status::Inconclusive, "{name}: {a:?}");
            assert!(!a.reasons.is_empty(), "{name}");
        }
        let a = verdict(
            &submitted(with(ok.clone(), "durable", json!(false))),
            Some(0),
        );
        assert!(a.reasons[0].contains("not durable"), "{a:?}");
        let a = verdict(&submitted(ok), Some(2));
        assert!(a.reasons[0].contains("exited 2"), "{a:?}");
    }

    /// IOS-CM-07: a pass needs every task count, present, a non-negative
    /// integer, and consistent with "succeeded"; for `submit`, the
    /// document's `tasks` must equal the job's `total`.
    #[test]
    fn ios_cm_07_task_counts_are_required_for_a_pass() {
        let ok = job(5, "succeeded");
        let doc_with_tasks = |tasks: Option<Value>, j: Value| {
            let mut d: Value = serde_json::from_str(&submitted(j)).unwrap();
            match tasks {
                Some(t) => d["tasks"] = t,
                None => {
                    d.as_object_mut().unwrap().remove("tasks");
                }
            }
            d.to_string()
        };
        let wait_doc = |j: Value| {
            json!({"schema": JSON_SCHEMA, "kind": "job", "job": j, "tasks": [],
                   "tasks_truncated": false})
            .to_string()
        };
        let bad_values = [
            ("null", Value::Null),
            ("string", json!("3")),
            ("negative", json!(-1)),
            ("fraction", json!(2.5)),
            ("float", json!(3.0)),
            ("bool", json!(true)),
            ("array", json!([3])),
        ];
        for name in TASK_COUNTS {
            // Missing.
            let j = without(ok.clone(), name);
            let a = verdict(&submitted(j.clone()), Some(0));
            assert_eq!(a.status, Status::Inconclusive, "missing {name}: {a:?}");
            assert!(a.reasons.iter().any(|r| r.contains(name)), "{name}: {a:?}");
            let a = assess_json(&wait_doc(j), Some(0), Expect::Job { id: Some(5) });
            assert_eq!(a.status, Status::Inconclusive, "wait, missing {name}");
            // Null or malformed.
            for (what, v) in &bad_values {
                let j = with(ok.clone(), name, v.clone());
                let a = verdict(&submitted(j.clone()), Some(0));
                assert_eq!(a.status, Status::Inconclusive, "{name} {what}: {a:?}");
                assert!(
                    a.reasons.iter().any(|r| r.contains(&format!("job.{name}"))),
                    "{name} {what}: {a:?}"
                );
                let a = assess_json(&wait_doc(j), Some(0), Expect::Job { id: Some(5) });
                assert_eq!(a.status, Status::Inconclusive, "wait, {name} {what}");
            }
        }
        // Every count missing at once (the case the owner found).
        let mut bare = ok.clone();
        for name in TASK_COUNTS {
            bare = without(bare, name);
        }
        let a = verdict(&submitted(bare), Some(0));
        assert_eq!(a.status, Status::Inconclusive);
        assert_eq!(a.reasons.len(), 6, "one reason per count: {a:?}");
        // Contradictory counts.
        for (what, j) in [
            ("succeeded < total", with(ok.clone(), "succeeded", json!(2))),
            ("succeeded > total", with(ok.clone(), "succeeded", json!(4))),
            ("failed", with(ok.clone(), "failed", json!(1))),
            ("cancelled", with(ok.clone(), "cancelled", json!(1))),
            ("pending", with(ok.clone(), "pending", json!(1))),
            ("running", with(ok.clone(), "running", json!(1))),
            (
                "no tasks at all",
                with(with(ok.clone(), "total", json!(0)), "succeeded", json!(0)),
            ),
        ] {
            let a = verdict(&submitted(j.clone()), Some(0));
            assert_eq!(a.status, Status::Inconclusive, "{what}: {a:?}");
            assert!(a.reasons[0].contains("conflicting"), "{what}: {a:?}");
            let a = assess_json(&wait_doc(j), Some(0), Expect::Job { id: Some(5) });
            assert_eq!(a.status, Status::Inconclusive, "wait, {what}");
        }
        // The submitted document's `tasks` must match the job's total.
        for (what, tasks) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("string", Some(json!("3"))),
            ("negative", Some(json!(-3))),
            ("fraction", Some(json!(3.5))),
            ("smaller", Some(json!(2))),
            ("larger", Some(json!(4))),
        ] {
            let a = verdict(&doc_with_tasks(tasks, ok.clone()), Some(0));
            assert_eq!(a.status, Status::Inconclusive, "tasks {what}: {a:?}");
            assert!(
                a.reasons
                    .iter()
                    .any(|r| r.contains("\"tasks\"") || r.contains("reports")),
                "tasks {what}: {a:?}"
            );
        }
        assert_eq!(
            verdict(&doc_with_tasks(Some(json!(3)), ok.clone()), Some(0)).status,
            Status::Pass
        );
        // Counts are not needed to record a failure: negative evidence.
        let a = verdict(&submitted(without(job(5, "failed"), "total")), Some(2));
        assert_eq!(a.status, Status::Fail);
    }

    #[test]
    fn failed_and_cancelled_jobs_fail() {
        for st in ["failed", "cancelled"] {
            let a = verdict(&submitted(job(5, st)), Some(2));
            assert_eq!(
                (a.status, a.protocol_inconsistency.clone()),
                (Status::Fail, None),
                "{st}"
            );
            // A cmesh that exits 0 for it: still a failure, and recorded as
            // a protocol inconsistency.
            let a = verdict(&submitted(job(5, st)), Some(0));
            assert_eq!(a.status, Status::Fail, "{st}");
            assert!(a.protocol_inconsistency.unwrap().contains("exited 0"));
            // Exit 1 (cmesh's error exit) with a job document: contradictory.
            assert_eq!(
                verdict(&submitted(job(5, st)), Some(1)).status,
                Status::Inconclusive
            );
            assert_eq!(
                verdict(&submitted(job(5, st)), None).status,
                Status::Inconclusive
            );
            // A terminal state that is not finished, or has no such tasks.
            let a = verdict(
                &submitted(with(job(5, st), "finished", json!(false))),
                Some(2),
            );
            assert_eq!(a.status, Status::Inconclusive, "{st}");
            let a = verdict(&submitted(with(job(5, st), st, json!(0))), Some(2));
            assert_eq!(a.status, Status::Inconclusive, "{st}: {a:?}");
        }
        // Cancelled by the coordinator (a dependency failed): no task counted
        // as cancelled is fine when the reason is given.
        let dep = with(
            with(job(5, "cancelled"), "cancelled", json!(0)),
            "cancel_reason",
            json!("job 4 failed"),
        );
        assert_eq!(verdict(&submitted(dep), Some(2)).status, Status::Fail);
    }

    #[test]
    fn unknown_states_never_pass() {
        for st in ["paused", "running", "pending", "blocked", "Succeeded", ""] {
            for exit in [Some(0), Some(2)] {
                let a = verdict(&submitted(job(5, st)), exit);
                assert_eq!(a.status, Status::Inconclusive, "{st} {exit:?}");
            }
        }
        assert!(verdict(&submitted(job(5, "paused")), Some(0)).reasons[0]
            .contains("not a terminal state known"));
        assert!(!state_is_success("Succeeded") && state_is_success("succeeded"));
    }

    /// IOS-CM-06: exit 2 without a document is a usage error.
    #[test]
    fn ios_cm_06_usage_errors_are_not_failed_jobs() {
        let a = verdict("", Some(2));
        assert_eq!(a.status, Status::Inconclusive);
        assert!(a.reasons.iter().any(|r| r.contains("usage error")), "{a:?}");
        let a = assess_json("", Some(2), Expect::Job { id: Some(5) });
        assert_eq!(a.status, Status::Inconclusive);
    }

    #[test]
    fn submit_without_wait() {
        let nowait = Expect::Submitted { wait: false };
        let doc = submitted(Value::Null);
        let a = assess_json(&doc, Some(0), nowait);
        assert_eq!((a.status, a.job_id), (Status::Info, Some(5)));
        assert_eq!(
            assess_json(&doc, Some(1), nowait).status,
            Status::Inconclusive
        );
        assert_eq!(
            assess_json("", Some(0), nowait).status,
            Status::Inconclusive
        );
    }

    fn summary(id: u64, s: u64, f: u64, c: u64, finished: bool) -> String {
        format!(
            "\r[####] {s}/3 done, 0 running, {f} failed, 1s   \njob {id} \"a \\\": b\": {s} succeeded, {f} failed, {}0 running, 0 pending of 3 ({})\n",
            if c > 0 { format!("{c} cancelled, ") } else { String::new() },
            if finished { "finished in 1.0s" } else { "running for 1.0s" }
        )
    }

    #[test]
    fn reads_the_1_2_text_summary() {
        let j = parse_text_summary(
            "job 7 \"x\": 2 succeeded, 1 failed, 0 running, 0 pending of 3 (finished in 4s)",
            7,
        )
        .unwrap();
        assert_eq!(
            (j.succeeded, j.failed, j.cancelled, j.total, j.finished),
            (Some(2), Some(1), Some(0), Some(3), Some(true))
        );
        // A name holding `": ` does not confuse it.
        let j = parse_text_summary("job 7 \"a\": 9 succeeded\": 1 succeeded, 0 failed, 2 cancelled, 0 running, 0 pending of 3 (finished in 4s)", 7).unwrap();
        assert_eq!((j.succeeded, j.cancelled), (Some(1), Some(2)));
        assert_eq!(
            parse_text_summary(
                "job 8 \"x\": 2 succeeded, 1 failed, 0 running, 0 pending of 3 (finished in 4s)",
                7
            ),
            None
        );
        assert_eq!(parse_text_summary("job 7 done", 7), None);
    }

    /// IOS-CM-06: 1.2.3 text keeps working, but an exit code is never
    /// conclusive acceptance on its own, and text cannot show durability.
    #[test]
    fn ios_cm_06_legacy_text_is_bounded() {
        let o = Mode::Outcome;
        let sub = "submitted job 7 (3 tasks)\n";
        let ok = format!("{sub}{}", summary(7, 3, 0, 0, true));
        let a = assess_text(&ok, Some(0), &o, None);
        assert_eq!(a.status, Status::Inconclusive, "{a:?}");
        assert!(a.reasons[0].contains("durable"));
        assert_eq!(a.job.unwrap().state.as_deref(), Some("succeeded"));
        let failed = format!("{sub}{}", summary(7, 2, 1, 0, true));
        assert_eq!(assess_text(&failed, Some(2), &o, None).status, Status::Fail);
        let cancelled = format!("{sub}{}", summary(7, 1, 0, 2, true));
        assert_eq!(
            assess_text(&cancelled, Some(2), &o, None).status,
            Status::Fail
        );
        // 1.2.1 exited 0 for a cancelled job.
        let a = assess_text(&cancelled, Some(0), &o, None);
        assert_eq!(a.status, Status::Fail);
        assert!(a.protocol_inconsistency.is_some());
        // Cancelled by the coordinator: the `cancelled:` line.
        let dep = format!(
            "{sub}{}  cancelled: job 6 failed\n",
            summary(7, 0, 0, 0, true)
        );
        assert_eq!(assess_text(&dep, Some(2), &o, None).status, Status::Fail);
        // Exit codes alone: never a verdict.
        for exit in [Some(0), Some(2), Some(1), None] {
            assert_eq!(
                assess_text(sub, exit, &o, None).status,
                Status::Inconclusive,
                "{exit:?}"
            );
            assert_eq!(
                assess_text("", exit, &o, Some(7)).status,
                Status::Inconclusive,
                "{exit:?}"
            );
        }
        assert!(assess_text("", Some(2), &o, Some(7)).reasons[0].contains("usage error"));
        // `wait 7` prints the summary only.
        assert_eq!(
            assess_text(&summary(7, 2, 1, 0, true), Some(2), &o, Some(7)).status,
            Status::Fail
        );
        // A summary for another job is not this job's.
        assert_eq!(
            assess_text(&summary(8, 2, 1, 0, true), Some(2), &o, Some(7)).status,
            Status::Inconclusive
        );
        // Submit without --wait.
        assert_eq!(
            assess_text(sub, Some(0), &Mode::Submitted, None).status,
            Status::Info
        );
        assert_eq!(
            assess_text("", Some(0), &Mode::Submitted, None).status,
            Status::Inconclusive
        );
        assert_eq!(
            assess_text(sub, Some(1), &Mode::Submitted, None).status,
            Status::Inconclusive
        );
    }

    #[test]
    fn read_one_document_messages() {
        let msg = |t: &str| read_one_document(t, "submitted").unwrap_err().to_string();
        assert!(msg("").contains("ComputeMesh 1.3 or later"));
        assert!(msg(r#"{"schema":"computemesh.cli/v1","kind":"subm"#).contains("not one JSON"));
        assert!(msg(r#"{"id": 7, "state": "succeeded"}"#).contains("schema"));
        let two = format!(
            "{}\n{}",
            submitted(job(5, "succeeded")),
            submitted(job(5, "failed"))
        );
        assert!(msg(&two).contains("2 of them JSON documents"));
        assert!(
            read_one_document(&format!("{}\n", submitted(job(5, "failed"))), "submitted").is_ok()
        );
    }

    /// A-1: a document that repeats a key, at any depth, is not used.
    #[test]
    fn a1_repeated_keys_are_refused() {
        let good = submitted(job(5, "succeeded")).to_string();
        assert_eq!(verdict(&good, Some(0)).status, Status::Pass);
        let st = r#""state":"succeeded""#;
        assert!(good.contains(st));
        for (row, bad) in [
            (
                "state",
                good.replacen(st, r#""state":"failed","state":"succeeded""#, 1),
            ),
            (
                "durable",
                good.replacen(r#""durable":true"#, r#""durable":false,"durable":true"#, 1),
            ),
            (
                "top level",
                good.replacen(r#""job_id":5"#, r#""job_id":4,"job_id":5"#, 1),
            ),
            (
                "in an array",
                good.replacen(r#""job":{"#, r#""x":[{"a":1,"a":2}],"job":{"#, 1),
            ),
        ] {
            assert_ne!(bad, good, "{row}");
            let e = read_one_document(&bad, "submitted")
                .unwrap_err()
                .to_string();
            assert!(e.contains("repeats a key"), "{row}: {e}");
            let a = assess_json(&bad, Some(0), WAIT);
            assert_eq!(a.status, Status::Inconclusive, "{row}");
            assert!(a.document_problem.is_some(), "{row}");
        }
        // The same key in sibling objects is fine.
        let siblings = good.replacen(r#""job":{"#, r#""x":[{"a":1},{"a":2}],"job":{"#, 1);
        assert_eq!(verdict(&siblings, Some(0)).status, Status::Pass);
    }

    /// A-3: stdout that is not UTF-8 is not a document.
    #[test]
    fn a3_non_utf8_stdout_is_not_a_document() {
        let mut bytes = submitted(job(5, "succeeded")).to_string().into_bytes();
        assert_eq!(
            assess_json_bytes(&bytes, Some(0), WAIT).status,
            Status::Pass
        );
        bytes.insert(10, 0xff);
        let a = assess_json_bytes(&bytes, Some(0), WAIT);
        assert_eq!(a.status, Status::Inconclusive);
        assert!(a.document_problem.unwrap().contains("not valid UTF-8"));
        let a = assess_json_bytes(&bytes, None, WAIT);
        assert_eq!(a.reasons[0], INTERRUPTED);
    }

    /// A-4: the messages say what happened.
    #[test]
    fn a4_messages() {
        // Interrupted with nothing printed: no "ComputeMesh 1.3 or later".
        for out in ["", "  \n"] {
            let a = assess_json(out, None, WAIT);
            assert_eq!(a.status, Status::Inconclusive);
            let all = format!("{:?} {:?}", a.reasons, a.document_problem);
            assert!(all.contains("interrupted"), "{all}");
            assert!(!all.contains("1.3 or later"), "{all}");
        }
        // Not interrupted: the 1.3 hint stays.
        let a = assess_json("", Some(2), WAIT);
        assert!(a.reasons.iter().any(|r| r.contains("1.3 or later")));
        // Text, exit 2, a submitted job but no summary for it.
        let out = "submitted job 5 (3 tasks)\njob 6 \"t\": 3 succeeded, 0 failed, 0 running, 0 pending of 3 (finished in 1s)\n";
        let a = assess_text(out, Some(2), &Mode::Outcome, None);
        assert_eq!(a.status, Status::Inconclusive);
        assert!(
            a.reasons[0].contains("after submitting job 5"),
            "{:?}",
            a.reasons
        );
        assert!(!a.reasons[0].contains("usage error"));
        let a = assess_text("", Some(2), &Mode::Outcome, None);
        assert!(a.reasons[0].contains("usage error"));
    }
}
