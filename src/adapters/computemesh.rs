//! ComputeMesh adapter: runs a `cmesh` command and records the job outcome.
//!
//! Only commands that wait for a job carry an outcome:
//! * `cmesh submit --wait ...` and `cmesh wait <id>`: exit 0 -> `pass`, exit 2
//!   (a task failed, or the job was cancelled) -> `fail`, anything else (could
//!   not connect, bad arguments) -> `inconclusive`;
//! * `cmesh submit ...` without `--wait`: recorded as `info` (accepted, outcome
//!   unknown). Record the outcome later with `intelos mesh -- wait <id>`.
//!
//! The job id is read from the text line `submitted job 7 (300 tasks)` or,
//! with `--json`, from the versioned document (`computemesh.cli/v1`, see
//! [`read_submitted`]).
//!
//! Every other subcommand is passed through and not recorded.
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
    /// The command blocks until a job finishes; its exit code is the outcome.
    Outcome,
    /// `submit` without `--wait`.
    Submitted,
    /// Anything else: run, do not record.
    Passthrough,
}

pub fn classify(args: &[String]) -> Mode {
    let before_dashdash: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .take_while(|a| *a != "--")
        .collect();
    match before_dashdash.first().copied() {
        Some("wait") => Mode::Outcome,
        Some("submit") if before_dashdash.iter().any(|a| *a == "--wait" || *a == "-w") => {
            Mode::Outcome
        }
        Some("submit") => Mode::Submitted,
        _ => Mode::Passthrough,
    }
}

/// Map a `cmesh` exit code to a verdict, for commands that wait on a job.
pub fn status_for_exit(code: Option<i32>) -> Status {
    match code {
        Some(0) => Status::Pass,
        Some(2) => Status::Fail,
        _ => Status::Inconclusive,
    }
}

/// Parse `submitted job 7 (300 tasks)` from cmesh's output.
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
        other => bail!("cmesh printed a {other:?} document where {kind:?} was expected"),
    }
}

/// What `cmesh submit --json [--wait]` reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submitted {
    pub job_id: u64,
    pub tasks: u64,
    /// The finished job's `state` (`succeeded`, `failed`, `cancelled`, or a
    /// value added later) with `--wait`; `None` without it.
    pub state: Option<String>,
}

/// Read a `kind: "submitted"` document (`{schema, kind, job_id, tasks, job}`).
pub fn read_submitted(doc: &Value) -> Result<Submitted> {
    check_json(doc, "submitted")?;
    Ok(Submitted {
        job_id: doc["job_id"]
            .as_u64()
            .context("cmesh did not report a job id")?,
        tasks: doc["tasks"].as_u64().unwrap_or(0),
        state: doc["job"]["state"].as_str().map(str::to_string),
    })
}

/// The job id and task count from one line of `cmesh submit` output, text
/// or `--json`. JSON of another schema is refused with a warning.
fn submitted_from_line(line: &str) -> Option<(u64, u64)> {
    if let Some(found) = parse_submitted(line) {
        return Some(found);
    }
    let doc: Value = serde_json::from_str(line.trim()).ok()?;
    match read_submitted(&doc) {
        Ok(s) => Some((s.job_id, s.tasks)),
        Err(e) => {
            if doc["schema"].as_str() != Some(JSON_SCHEMA) {
                eprintln!("intelos: {e}; the job id is not recorded");
            }
            None
        }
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
        bail!("nothing to run: use `intelos mesh -- submit -r 1:10 --wait -- echo {{i}}`");
    }
    let mode = classify(args);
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

    let mut job: Option<(u64, u64)> = None;
    let mut tail: Vec<String> = Vec::new();
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut out = std::io::stdout();
    for line in BufReader::new(stdout).lines() {
        let line = line?;
        writeln!(out, "{line}")?;
        if job.is_none() {
            job = submitted_from_line(&line);
        }
        tail.push(line);
        if tail.len() > 20 {
            tail.remove(0);
        }
    }
    let exit = child.wait()?.code();
    let elapsed = started.elapsed().as_secs_f64();

    let job_id = job
        .map(|(id, _)| id)
        .or_else(|| match args.first().map(String::as_str) {
            Some("wait") => args.get(1).and_then(|a| a.parse().ok()),
            _ => None,
        });

    let status = match mode {
        Mode::Passthrough => {
            return Ok(MeshRun {
                exit_code: exit,
                record: None,
            })
        }
        Mode::Submitted if exit == Some(0) => Status::Info,
        Mode::Submitted => Status::Inconclusive,
        Mode::Outcome => status_for_exit(exit),
    };
    let subject = subject
        .map(str::to_string)
        .or_else(|| job_id.map(|id| format!("job-{id}")))
        .unwrap_or_else(|| "unknown-job".into());
    let what = match (mode.clone(), status) {
        (Mode::Submitted, Status::Info) => "submitted".to_string(),
        (_, Status::Pass) => "all tasks succeeded".to_string(),
        (_, Status::Fail) => "a task failed or the job was cancelled".to_string(),
        _ => format!(
            "cmesh exited {}",
            exit.map(|c| c.to_string())
                .unwrap_or_else(|| "by signal".into())
        ),
    };
    let title = format!(
        "ComputeMesh {} · {}{} · {}",
        status.as_str().to_ascii_uppercase(),
        subject,
        job.map(|(id, n)| format!(" (job {id}, {n} tasks)"))
            .unwrap_or_default(),
        what
    );
    let detail = json!({
        "args": args,
        "job_id": job_id,
        "tasks": job.map(|(_, n)| n),
        "exit_code": exit,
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
        tail.join("\n")
    );
    Ok(MeshRun {
        exit_code: exit,
        record: Some(NewRecord {
            source: source::COMPUTEMESH.into(),
            subject,
            kind: KIND.into(),
            status,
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
    }

    #[test]
    fn exit_codes_map_to_verdicts() {
        assert_eq!(status_for_exit(Some(0)), Status::Pass);
        assert_eq!(status_for_exit(Some(2)), Status::Fail);
        assert_eq!(status_for_exit(Some(1)), Status::Inconclusive);
        assert_eq!(status_for_exit(None), Status::Inconclusive);
    }

    #[test]
    fn parses_submitted_line() {
        assert_eq!(
            parse_submitted("submitted job 7 (300 tasks)"),
            Some((7, 300))
        );
        assert_eq!(parse_submitted("job 7 done"), None);
    }

    #[test]
    fn reads_the_v1_submitted_document() {
        let doc = json!({
            "schema": "computemesh.cli/v1", "kind": "submitted",
            "job_id": 12, "tasks": 4,
            "job": {"id": 12, "state": "failed", "failed": 1, "new_field": true}
        });
        assert_eq!(
            read_submitted(&doc).unwrap(),
            Submitted {
                job_id: 12,
                tasks: 4,
                state: Some("failed".into())
            }
        );
        let no_wait = json!({"schema": "computemesh.cli/v1", "kind": "submitted",
                             "job_id": 3, "tasks": 1, "job": null});
        assert_eq!(read_submitted(&no_wait).unwrap().state, None);
        assert_eq!(
            submitted_from_line(&no_wait.to_string()),
            Some((3, 1)),
            "intelos mesh -- submit --json records the job id"
        );
    }

    #[test]
    fn refuses_other_schemas_and_reports_errors() {
        // The unversioned shape of the pre-1.3 claude/intelos-integration branch.
        let old = json!({"id": 3, "state": "succeeded"});
        assert!(read_submitted(&old)
            .unwrap_err()
            .to_string()
            .contains("schema"));
        let v2 = json!({"schema": "computemesh.cli/v2", "kind": "submitted", "job_id": 3});
        assert!(read_submitted(&v2).unwrap_err().to_string().contains("v2"));
        assert_eq!(submitted_from_line(&v2.to_string()), None);
        let err = json!({"schema": "computemesh.cli/v1", "kind": "error",
                         "error": "cannot reach coordinator"});
        assert!(read_submitted(&err)
            .unwrap_err()
            .to_string()
            .contains("cannot reach coordinator"));
        let job = json!({"schema": "computemesh.cli/v1", "kind": "job", "job": {"id": 3}});
        assert!(read_submitted(&job).is_err());
    }
}
