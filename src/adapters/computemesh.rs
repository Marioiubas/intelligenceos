//! ComputeMesh adapter: runs a `cmesh` command and records the job outcome.
//!
//! Only commands that wait for a job carry an outcome:
//! * `cmesh submit --wait ...` and `cmesh wait <id>`: exit 0 -> `pass`, exit 2
//!   (a task failed, or the job was cancelled) -> `fail`, anything else (could
//!   not connect, bad arguments) -> `inconclusive`;
//! * `cmesh submit ...` without `--wait`: recorded as `info` (accepted, outcome
//!   unknown). Record the outcome later with `intelos mesh -- wait <id>`.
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
use serde_json::json;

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
            job = parse_submitted(&line);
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
}
