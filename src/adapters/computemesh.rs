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
        Some(other) => bail!("cmesh printed a {other:?} document where {kind:?} was expected"),
        None => bail!("cmesh printed a document with no \"kind\" where {kind:?} was expected"),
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
    /// The job's outcome is committed to the coordinator's database
    /// (`job.durable`); `None` without `--wait`.
    pub durable: Option<bool>,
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
        durable: doc["job"]["durable"].as_bool(),
    })
}

/// Read the stdout of `cmesh submit --json`: exactly one `submitted`
/// document. Empty, truncated or non-JSON output is refused with a message
/// that says what was printed; an older `cmesh` (before 1.3) rejects
/// `--json` as a usage error and prints nothing on stdout.
pub fn parse_submitted_stdout(stdout: &[u8]) -> Result<Submitted> {
    let text = String::from_utf8_lossy(stdout);
    let text = text.trim();
    if text.is_empty() {
        bail!(
            "cmesh submit --json printed nothing on stdout: ComputeMesh 1.3 or later is needed \
             (an older cmesh rejects --json; see its message above)"
        );
    }
    let doc: Value = serde_json::from_str(text).map_err(|e| {
        let shown: String = text.chars().take(200).collect();
        anyhow::anyhow!(
            "cmesh submit --json printed something that is not one JSON document ({e}): {shown}"
        )
    })?;
    read_submitted(&doc)
}

/// True only for the `state` of a job that finished with every task
/// succeeded. Any other value, including one added by a later ComputeMesh,
/// is not success.
pub fn state_is_success(state: &str) -> bool {
    state == "succeeded"
}

/// What one `--json` line of `cmesh submit` / `cmesh wait` said.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct JsonSeen {
    job: Option<(u64, u64)>,
    state: Option<String>,
    durable: Option<bool>,
    /// The document could not be used: another schema, `kind: "error"`, or
    /// an unexpected kind.
    problem: Option<String>,
}

/// Read one stdout line as a `cmesh --json` document, if it is one.
fn json_line(line: &str) -> Option<JsonSeen> {
    let doc: Value = serde_json::from_str(line.trim()).ok()?;
    if !doc.is_object() || doc.get("schema").is_none() {
        return None;
    }
    let mut seen = JsonSeen::default();
    match doc["kind"].as_str() {
        Some("job") => match check_json(&doc, "job") {
            Ok(()) => {
                seen.job = doc["job"]["id"].as_u64().map(|id| (id, 0));
                seen.state = doc["job"]["state"].as_str().map(str::to_string);
                seen.durable = doc["job"]["durable"].as_bool();
                if let (Some((id, _)), Some(total)) = (seen.job, doc["job"]["total"].as_u64()) {
                    seen.job = Some((id, total));
                }
            }
            Err(e) => seen.problem = Some(e.to_string()),
        },
        _ => match read_submitted(&doc) {
            Ok(s) => {
                seen.job = Some((s.job_id, s.tasks));
                seen.state = s.state;
                seen.durable = s.durable;
            }
            Err(e) => seen.problem = Some(e.to_string()),
        },
    }
    Some(seen)
}

/// The verdict for a run, from `cmesh`'s exit code and, with `--json`, the
/// job state it printed. A state other than `succeeded` is never a pass,
/// whatever the exit code; an unusable document turns a pass into
/// `inconclusive`. Returns the status and, when the JSON decided it, why.
fn decide(
    mode: &Mode,
    exit: Option<i32>,
    state: Option<&str>,
    problem: Option<&str>,
) -> (Status, Option<String>) {
    match mode {
        Mode::Passthrough => (Status::Info, None),
        Mode::Submitted => match (exit, problem) {
            (Some(0), None) => (Status::Info, None),
            (_, Some(p)) => (Status::Inconclusive, Some(p.to_string())),
            _ => (Status::Inconclusive, None),
        },
        Mode::Outcome => {
            let by_exit = status_for_exit(exit);
            if let Some(p) = problem {
                let s = if by_exit == Status::Pass {
                    Status::Inconclusive
                } else {
                    by_exit
                };
                return (s, Some(p.to_string()));
            }
            match state {
                None => (by_exit, None),
                Some(st) if state_is_success(st) => match by_exit {
                    Status::Fail => (
                        Status::Inconclusive,
                        Some(format!("cmesh exited 2 but reported job state {st:?}")),
                    ),
                    s => (s, None),
                },
                Some(st @ ("failed" | "cancelled")) => match by_exit {
                    Status::Inconclusive => (Status::Inconclusive, None),
                    _ => (Status::Fail, Some(format!("job {st}"))),
                },
                Some(st) => match by_exit {
                    Status::Fail => (Status::Fail, Some(format!("job state {st:?}"))),
                    _ => (
                        Status::Inconclusive,
                        Some(format!(
                            "job state {st:?} is not known to this intelos; not counted as success"
                        )),
                    ),
                },
            }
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
    let mut seen = JsonSeen::default();
    let mut tail: Vec<String> = Vec::new();
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut out = std::io::stdout();
    for line in BufReader::new(stdout).lines() {
        let line = line?;
        writeln!(out, "{line}")?;
        if job.is_none() {
            job = parse_submitted(&line);
        }
        if let Some(j) = json_line(&line) {
            if let Some(p) = &j.problem {
                eprintln!("intelos: {p}");
            }
            if j.job.is_some() {
                job = j.job;
            }
            seen = j;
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

    if mode == Mode::Passthrough {
        return Ok(MeshRun {
            exit_code: exit,
            record: None,
        });
    }
    let (status, why) = decide(&mode, exit, seen.state.as_deref(), seen.problem.as_deref());
    let subject = subject
        .map(str::to_string)
        .or_else(|| job_id.map(|id| format!("job-{id}")))
        .unwrap_or_else(|| "unknown-job".into());
    let what = match (mode.clone(), status, why) {
        (_, _, Some(why)) => why,
        (Mode::Submitted, Status::Info, _) => "submitted".to_string(),
        (_, Status::Pass, _) => "all tasks succeeded".to_string(),
        (_, Status::Fail, _) => "a task failed or the job was cancelled".to_string(),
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
        // From `--json` output only; null in text mode.
        "job_state": seen.state,
        "job_durable": seen.durable,
        "json_problem": seen.problem,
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
                state: Some("failed".into()),
                durable: None
            }
        );
        let no_wait = json!({"schema": "computemesh.cli/v1", "kind": "submitted",
                             "job_id": 3, "tasks": 1, "job": null});
        assert_eq!(read_submitted(&no_wait).unwrap().state, None);
        assert_eq!(
            json_line(&no_wait.to_string()).unwrap().job,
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
        let seen = json_line(&v2.to_string()).unwrap();
        assert_eq!(seen.job, None, "another schema's job id is not recorded");
        assert!(seen.problem.is_some());
        let err = json!({"schema": "computemesh.cli/v1", "kind": "error",
                         "error": "cannot reach coordinator"});
        assert!(read_submitted(&err)
            .unwrap_err()
            .to_string()
            .contains("cannot reach coordinator"));
        let job = json!({"schema": "computemesh.cli/v1", "kind": "job", "job": {"id": 3}});
        assert!(read_submitted(&job).is_err());
    }

    fn v1_job(state: &str) -> Value {
        json!({"schema": "computemesh.cli/v1", "kind": "submitted", "job_id": 5, "tasks": 3,
               "job": {"id": 5, "state": state, "durable": true, "total": 3}})
    }

    #[test]
    fn cancelled_jobs_never_pass() {
        let w = Mode::Outcome;
        // submit --wait and wait: 1.3 exits 2 for a cancelled job.
        assert_eq!(decide(&w, Some(2), Some("cancelled"), None).0, Status::Fail);
        // A cmesh that exits 0 for a cancelled job (1.2.0 did): still a failure.
        let (s, why) = decide(&w, Some(0), Some("cancelled"), None);
        assert_eq!(s, Status::Fail);
        assert_eq!(why.as_deref(), Some("job cancelled"));
        assert_eq!(decide(&w, Some(0), Some("failed"), None).0, Status::Fail);
        // Could not reach the coordinator: inconclusive, not fail.
        assert_eq!(
            decide(&w, Some(1), Some("cancelled"), None).0,
            Status::Inconclusive
        );
        let seen = json_line(&v1_job("cancelled").to_string()).unwrap();
        assert_eq!(seen.job, Some((5, 3)));
        assert_eq!(seen.state.as_deref(), Some("cancelled"));
        assert_eq!(seen.durable, Some(true));
        // `cmesh wait --json` prints a `job` document.
        let wait = json!({"schema": "computemesh.cli/v1", "kind": "job",
            "job": {"id": 5, "state": "cancelled", "total": 4, "durable": false},
            "tasks": [], "tasks_truncated": false});
        let seen = json_line(&wait.to_string()).unwrap();
        assert_eq!(
            (seen.job, seen.state.as_deref(), seen.durable),
            (Some((5, 4)), Some("cancelled"), Some(false))
        );
    }

    #[test]
    fn unknown_states_and_kinds_never_pass() {
        let w = Mode::Outcome;
        let (s, why) = decide(&w, Some(0), Some("paused"), None);
        assert_eq!(s, Status::Inconclusive);
        assert!(why.unwrap().contains("not known"));
        assert_eq!(decide(&w, Some(2), Some("paused"), None).0, Status::Fail);
        assert!(!state_is_success("Succeeded") && !state_is_success(""));
        // Exit 2 yet "succeeded": contradictory, so not a verdict either way.
        assert_eq!(
            decide(&w, Some(2), Some("succeeded"), None).0,
            Status::Inconclusive
        );
        assert_eq!(decide(&w, Some(0), Some("succeeded"), None).0, Status::Pass);
        let odd = json!({"schema": "computemesh.cli/v1", "kind": "progress"});
        let seen = json_line(&odd.to_string()).unwrap();
        assert!(seen.problem.is_some());
        let (s, _) = decide(&w, Some(0), None, seen.problem.as_deref());
        assert_eq!(s, Status::Inconclusive);
        let (s, _) = decide(&Mode::Submitted, Some(0), None, seen.problem.as_deref());
        assert_eq!(s, Status::Inconclusive);
        // The state field missing from a v1 job document: by exit code.
        let no_state = json!({"schema": "computemesh.cli/v1", "kind": "job", "job": {"id": 5}});
        assert_eq!(json_line(&no_state.to_string()).unwrap().state, None);
    }

    #[test]
    fn stdout_noise_and_bad_documents() {
        // Text and JSON that is not a cmesh document are not read.
        assert_eq!(json_line("warning: upload 50%"), None);
        assert_eq!(json_line(r#"{"x": 1}"#), None);
        assert_eq!(json_line("[1, 2]"), None);
        let err = json!({"schema": "computemesh.cli/v1", "kind": "error", "error": "no route"});
        let seen = json_line(&err.to_string()).unwrap();
        assert!(seen.problem.as_deref().unwrap().contains("no route"));
        assert_eq!(seen.job, None);
        let v2 = json!({"schema": "computemesh.cli/v2", "kind": "job", "job": {"id": 1}});
        assert!(json_line(&v2.to_string())
            .unwrap()
            .problem
            .unwrap()
            .contains("v2"));
    }

    #[test]
    fn submit_stdout_must_be_one_v1_document() {
        let msg = |b: &[u8]| parse_submitted_stdout(b).unwrap_err().to_string();
        // An older cmesh rejects --json: usage error, nothing on stdout.
        assert!(msg(b"").contains("ComputeMesh 1.3 or later"));
        assert!(msg(b" \n").contains("ComputeMesh 1.3 or later"));
        assert!(msg(br#"{"schema":"computemesh.cli/v1","kind":"subm"#).contains("not one JSON"));
        assert!(msg(b"submitted job 7 (3 tasks)").contains("not one JSON"));
        assert!(msg(br#"{"id": 7, "state": "succeeded"}"#).contains("schema"));
        let err =
            br#"{"schema":"computemesh.cli/v1","kind":"error","error":"connecting: refused"}"#;
        assert!(msg(err).contains("connecting: refused"));
        let two = format!("{}\n{}", v1_job("succeeded"), v1_job("failed"));
        assert!(msg(two.as_bytes()).contains("not one JSON"));
        let ok = parse_submitted_stdout(format!("{}\n", v1_job("failed")).as_bytes()).unwrap();
        assert_eq!(
            ok,
            Submitted {
                job_id: 5,
                tasks: 3,
                state: Some("failed".into()),
                durable: Some(true)
            }
        );
    }
}
