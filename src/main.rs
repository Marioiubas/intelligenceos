mod platform;

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};

use intelligenceos::adapters::{codeproof, computemesh, neuralsurgeon, sandbox};
use intelligenceos::evidence::{sha256_hex, validate_name, Envelope, NewRecord, Status};
use intelligenceos::ledger::{Ledger, Query, GENESIS};
use intelligenceos::mcp::{McpConfig, Server};
use intelligenceos::posture::{self, Requirement};
use intelligenceos::render;
use intelligenceos::workspace::{parse_duration, Workspace};

/// Intelligence OS: one tamper-evident ledger of what your agents, code and
/// training runs have actually proven.
#[derive(Parser)]
#[command(name = "intelos", version, about, long_about = None)]
struct Cli {
    /// Workspace directory (default: $INTELOS_WORKSPACE, or the nearest parent with .intelos/).
    #[arg(long, short = 'C', global = true)]
    workspace: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
    Markdown,
}

/// Accept named NeuralSurgeon warnings on a fine-tune's training run. Only
/// warnings, only on a run that otherwise succeeded; recorded with the
/// deployment.
#[derive(clap::Args, Debug, Clone, Default)]
struct WaiverArgs {
    /// NeuralSurgeon detector whose warning is accepted (repeatable).
    #[arg(long = "waive", value_name = "DETECTOR")]
    detectors: Vec<String>,
    /// Why the finding does not apply (required with --waive).
    #[arg(long, requires = "detectors")]
    reason: Option<String>,
    /// Who accepts it (required with --waive).
    #[arg(long = "waived-by", requires = "detectors")]
    by: Option<String>,
}

impl WaiverArgs {
    fn into_waiver(self) -> anyhow::Result<platform::Waiver> {
        if self.detectors.is_empty() {
            return Ok(platform::Waiver::default());
        }
        let (Some(reason), Some(by)) = (self.reason, self.by) else {
            anyhow::bail!("--waive needs --reason and --waived-by");
        };
        Ok(platform::Waiver {
            detectors: self.detectors,
            reason,
            by,
        })
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a workspace (.intelos/ with the ledger, and intelos.toml).
    Init { path: Option<PathBuf> },
    /// Record evidence produced by a tool.
    #[command(subcommand)]
    Ingest(Ingest),
    /// Record evidence by hand or from a script.
    Record {
        #[arg(long)]
        source: String,
        #[arg(long)]
        subject: String,
        #[arg(long)]
        kind: String,
        /// pass, fail, inconclusive or info.
        #[arg(long)]
        status: Status,
        #[arg(long)]
        title: String,
        /// Structured detail as a JSON object.
        #[arg(long)]
        detail: Option<String>,
    },
    /// Run a ComputeMesh command and record the job outcome, e.g.
    /// `intelos mesh --subject render -- submit -r 1:300 --wait --json -- blender ...`.
    ///
    /// Exit code of a recorded command: the verdict, as for `eval` (0 pass
    /// or info, 1 fail, 3 inconclusive), and 2 only for a usage or ledger
    /// error of intelos itself; cmesh's own exit code is kept in the record.
    /// Commands that are not recorded (e.g. `status`) return cmesh's exit
    /// code unchanged, which can be any code, 2 included.
    Mesh {
        /// Subject to record under (default: job-<id>).
        #[arg(long)]
        subject: Option<String>,
        /// Arguments for `cmesh`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
        args: Vec<String>,
    },
    /// Import the Sandbox broker's evidence (`broker evidence`, `broker
    /// capabilities --json`): one record for the host, one per session.
    /// Never a credential value, a body or tool arguments.
    Sandbox {
        /// Most recent broker sessions to import.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Current verdict for every subject: the operational verdict, and
    /// simulation evidence (contracts/) beside it with its own verdict.
    Status {
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        /// Show only this source's subjects. Display only: the verdicts still
        /// cover the whole ledger, and `gate` has no such filter.
        #[arg(long)]
        source: Option<String>,
        /// Evidence older than this is inconclusive (overrides intelos.toml), e.g. 7d.
        #[arg(long)]
        max_age: Option<String>,
        /// Do not compare CodeProof reports with the project's current git HEAD.
        #[arg(long)]
        no_git: bool,
    },
    /// Check requirements and exit 0 (pass), 1 (fail) or 3 (inconclusive), for CI.
    Gate {
        /// SOURCE or SOURCE/SUBJECT (repeatable). Default: [gate] require in intelos.toml, else the operational posture (simulation evidence only when required).
        #[arg(long = "require", short = 'r')]
        require: Vec<Requirement>,
        #[arg(long)]
        max_age: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        #[arg(long)]
        no_git: bool,
    },
    /// List evidence records, newest first.
    Log {
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        subject: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        status: Option<Status>,
        #[arg(long, short = 'n', default_value_t = 20)]
        limit: usize,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Show one record with its full detail.
    Show {
        seq: i64,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Recompute the ledger's hash chain; exit 1 if anything was tampered with.
    Verify {
        /// A head hash printed by an earlier `verify` and kept outside this
        /// machine. The ledger must still hold that record: exit 1 if the
        /// chain was rewritten or its newest records were dropped since.
        #[arg(long, value_name = "SHA256")]
        expect_head: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Declared models, their providers, locations and evaluations.
    Models {
        /// Hash each model's weights file and compare it with its pinned sha256.
        #[arg(long)]
        hash: bool,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Evaluate a model on a task's held-out dataset and record the result.
    /// Exits 0 (pass), 1 (fail) or 3 (inconclusive).
    Eval {
        #[arg(long)]
        task: String,
        #[arg(long)]
        model: String,
        /// Concurrent requests.
        #[arg(long, short = 'j', default_value_t = 4)]
        concurrency: usize,
        /// Only the first N items. Such a run can fail but never pass.
        #[arg(long, conflicts_with = "mesh")]
        limit: Option<usize>,
        /// Split the items across a ComputeMesh cluster (cmesh on PATH or
        /// $INTELOS_CMESH; CMESH_COORDINATOR, CMESH_FINGERPRINT, CMESH_ADMIN_TOKEN).
        /// Each worker queries its own model server.
        #[arg(long)]
        mesh: bool,
        /// Number of shards (ComputeMesh tasks) with --mesh.
        #[arg(long, default_value_t = 2, requires = "mesh")]
        shards: usize,
        /// With --mesh: `ship` sends this binary (same OS and CPU on every
        /// worker); `installed` runs each worker's own `intelos` from its PATH
        /// (mixed operating systems; same commit required).
        #[arg(long, value_enum, default_value = "ship", requires = "mesh")]
        worker_bin: platform::WorkerBin,
        /// Also write each item's expected answer, the model's answer and its
        /// score to this new file (JSONL), so the result can be recomputed.
        /// It holds the dataset's content: treat it like the dataset.
        #[arg(long, conflicts_with = "mesh")]
        answers: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Check an agent's recorded runs against its contracts in intelos.toml
    /// ([[agents]]) and record an `agent_contract` result.
    Agent {
        #[command(subcommand)]
        action: AgentCmd,
    },
    /// Run on a ComputeMesh worker by `eval --mesh`: evaluate one shard.
    #[command(hide = true)]
    EvalShard {
        #[arg(long)]
        task: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        shard: usize,
        #[arg(long)]
        of: usize,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, short = 'j', default_value_t = 4)]
        concurrency: usize,
    },
    /// Explain where a request would be routed, without sending it.
    Route {
        #[arg(long)]
        task: Option<String>,
        /// Data class (default: [policy] default_class).
        #[arg(long = "class")]
        data_class: Option<String>,
        /// Model name or deployment alias (default: any).
        #[arg(long)]
        model: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Run the policy-enforcing, OpenAI-compatible inference gateway.
    Serve {
        /// HOST:PORT (default: [gateway] listen, 127.0.0.1:8787).
        #[arg(long)]
        listen: Option<String>,
        /// Public key (from `intelos policy keygen`) whose signature the policy
        /// approval must carry. Repeatable; also read from $INTELOS_POLICY_KEYS.
        /// Keep these outside the workspace.
        #[arg(long = "policy-key")]
        policy_keys: Vec<PathBuf>,
    },
    /// Run the control-plane HTTP API (docs/CONTROL_API.md): ledger, registry,
    /// usage and policy reads, plus deploy and rollback with the same checks as
    /// the CLI. Writes need $INTELOS_API_TOKEN; without it the API is read-only.
    Api {
        /// HOST:PORT (default 127.0.0.1:8788). A non-loopback address needs the token.
        #[arg(long)]
        listen: Option<String>,
    },
    /// Approve the policy in intelos.toml (providers, models, tasks, data
    /// classes, gateway), or see whether it changed since the last approval.
    Policy {
        #[command(subcommand)]
        action: PolicyCmd,
    },
    /// Point a deployment alias at a model. Requires the model's current
    /// evaluation on the task to pass.
    Deploy {
        alias: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        task: Option<String>,
        #[command(flatten)]
        waiver: WaiverArgs,
    },
    /// Fine-tune a model on task data with your training command, and record
    /// the run: lineage, data digest, contamination check, NeuralSurgeon verdict.
    /// The command runs with INTELOS_TRAIN_DATA, INTELOS_SYSTEM and INTELOS_OUT
    /// set and must write INTELOS_OUT/manifest.json with "weights" (and
    /// "neuralsurgeon_run").
    Train {
        #[arg(long)]
        task: String,
        /// Model it starts from.
        #[arg(long)]
        base: String,
        /// Name for the new model.
        #[arg(long = "as")]
        name: String,
        /// Training JSONL ({"id","input","expected"}); must not overlap the task's evaluation set.
        #[arg(long)]
        data: PathBuf,
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// Replace an alias's model with a candidate only if, on the same evaluation
    /// items, the candidate is significantly better (exact McNemar test).
    Promote {
        alias: String,
        #[arg(long)]
        candidate: String,
        #[arg(long)]
        task: String,
        /// Significance level.
        #[arg(long, default_value_t = 0.05)]
        alpha: f64,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        #[command(flatten)]
        waiver: WaiverArgs,
    },
    /// Point a deployment alias back at the model it served before.
    Rollback {
        alias: String,
        /// The deployment to undo (its number in `intelos deployments`).
        /// Refused if another one is in force by now.
        #[arg(long, value_name = "SEQ")]
        undo: Option<i64>,
    },
    /// Current deployments and their history.
    Deployments {
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// What the gateway served: requests by location and class, refusals, cost.
    Usage {
        /// Only requests newer than this, e.g. 24h.
        #[arg(long)]
        since: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Serve the MCP protocol on stdio for coding agents.
    Mcp {
        /// Allow the ingest and record tools.
        #[arg(long)]
        allow_write: bool,
        /// Allow ingesting files outside the workspace.
        #[arg(long)]
        allow_any_path: bool,
    },
}

#[derive(Subcommand)]
enum AgentCmd {
    /// Check recorded runs (JSONL, one run per line:
    /// {"id", "tool_calls": [{"name"}], "output", "error"}) against the agent's
    /// contracts. Exits 0 (pass), 1 (fail) or 3 (inconclusive).
    Check {
        /// Agent name from [[agents]].
        name: String,
        /// Recorded runs.
        #[arg(long)]
        traces: PathBuf,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
}

#[derive(Subcommand)]
enum PolicyCmd {
    /// The current policy digest and whether it is approved.
    Status {
        /// Trusted public keys, as for `serve`.
        #[arg(long = "policy-key")]
        policy_keys: Vec<PathBuf>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
    },
    /// Record approval of the current policy in the ledger.
    Approve {
        /// Ed25519 signing key from `intelos policy keygen`.
        #[arg(long)]
        key: Option<PathBuf>,
        /// Who approves (recorded as given).
        #[arg(long)]
        by: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Create an Ed25519 key pair: PREFIX.key (secret) and PREFIX.pub.
    Keygen { prefix: PathBuf },
}

#[derive(Subcommand)]
enum Ingest {
    /// A CodeProof report: report.json, or a project with .codeproof/report.json.
    Codeproof {
        path: PathBuf,
        #[arg(long)]
        subject: Option<String>,
        /// Skip `codeproof check-proof` (digest, freshness, signature). The record
        /// is then marked "integrity not checked".
        #[arg(long, conflicts_with = "verify_key")]
        no_check_proof: bool,
        /// Public key: also require a valid Ed25519 signature on the report.
        #[arg(long)]
        verify_key: Option<PathBuf>,
        /// Approved codeproof.toml outside the project (default: [codeproof]
        /// approved_config in intelos.toml). The report must have been produced under it.
        #[arg(long, conflicts_with = "no_check_proof")]
        approved_config: Option<PathBuf>,
    },
    /// A NeuralSurgeon run directory, or a directory of runs.
    Neuralsurgeon {
        path: PathBuf,
        /// Findings at or above this severity fail the run (as in `neuralsurgeon check`).
        #[arg(long, default_value = "warning")]
        fail_on: String,
    },
    /// An evidence envelope (JSON file, or - for stdin) from any other tool, e.g. AegisQ.
    Envelope { file: String },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn workspace(cli_ws: &Option<PathBuf>) -> Result<Workspace> {
    Workspace::find(cli_ws.as_deref(), &std::env::current_dir()?)
}

fn print_appended(a: &intelligenceos::ledger::Appended) {
    let r = &a.record;
    if a.duplicate {
        println!("already recorded as #{} ({})", r.seq, r.record.title);
        if let Some(newer) = a.superseded_by {
            println!(
                "  it does not count: #{newer} is newer evidence about {}/{}",
                r.record.source, r.record.subject
            );
        }
    } else {
        println!("recorded #{}: {}", r.seq, r.record.title);
    }
}

fn run(cli: Cli) -> Result<i32> {
    match cli.cmd {
        Cmd::Init { path } => {
            let root = path.unwrap_or(std::env::current_dir()?);
            std::fs::create_dir_all(&root)?;
            let (ws, created) = Workspace::init(&root)?;
            println!("Intelligence OS workspace at {}", ws.root.display());
            println!("  ledger: {}", ws.ledger_path().display());
            if created {
                println!(
                    "  config: {} (created)",
                    ws.root.join("intelos.toml").display()
                );
            }
            println!("\nNext: intelos ingest codeproof <project>  ·  intelos status");
            Ok(0)
        }
        Cmd::Ingest(what) => {
            let ws = workspace(&cli.workspace)?;
            let mut ledger = ws.open_ledger()?;
            match what {
                Ingest::Codeproof {
                    path,
                    subject,
                    no_check_proof,
                    verify_key,
                    approved_config,
                } => {
                    let opts = codeproof::Options {
                        subject,
                        check_proof: !no_check_proof,
                        verify_key,
                        binary: None,
                        approved_config: approved_config.or_else(|| ws.approved_codeproof_config()),
                    };
                    let reading = codeproof::ingest(&path, &opts)?;
                    for a in ledger.append_readings(vec![reading], None)? {
                        print_appended(&a);
                    }
                }
                Ingest::Neuralsurgeon { path, fail_on } => {
                    let (runs, res) = neuralsurgeon::ingest(&mut ledger, &path, fail_on.parse()?)?;
                    runs.iter().for_each(print_appended);
                    res?;
                }
                Ingest::Envelope { file } => {
                    let raw = if file == "-" {
                        let mut b = Vec::new();
                        std::io::stdin().read_to_end(&mut b)?;
                        b
                    } else {
                        std::fs::read(&file).with_context(|| format!("reading {file}"))?
                    };
                    let env: Envelope =
                        serde_json::from_slice(&raw).context("not a valid evidence envelope")?;
                    print_appended(&ledger.append(env.into_record(&raw)?)?);
                }
            }
            Ok(0)
        }
        Cmd::Record {
            source,
            subject,
            kind,
            status,
            title,
            detail,
        } => {
            validate_name("source", &source)?;
            validate_name("kind", &kind)?;
            let detail: serde_json::Value = match detail {
                Some(d) => serde_json::from_str(&d).context("--detail must be JSON")?,
                None => serde_json::json!({}),
            };
            let payload = format!(
                "{source}\0{subject}\0{kind}\0{status}\0{title}\0{detail}\0{:?}",
                std::time::SystemTime::now()
            );
            let ws = workspace(&cli.workspace)?;
            let mut ledger = ws.open_ledger()?;
            print_appended(&ledger.append(NewRecord {
                source,
                subject,
                kind,
                status,
                title,
                detail,
                payload_sha256: sha256_hex(payload.as_bytes()),
            })?);
            Ok(0)
        }
        Cmd::Mesh { subject, args } => {
            let ws = workspace(&cli.workspace)?;
            let mut ledger = ws.open_ledger()?;
            let out = computemesh::run(&args, subject.as_deref())?;
            match out.record {
                // Exit with the verdict, as `eval --mesh` does: a recorded
                // fail or inconclusive never exits 0 (A-2). cmesh's own
                // exit code stays in the record's `exit_code`.
                Some(rec) => {
                    let status = rec.status;
                    let a = ledger.append(rec)?;
                    eprintln!(
                        "intelos: recorded #{}: {}",
                        a.record.seq, a.record.record.title
                    );
                    Ok(status.exit_code())
                }
                // Not recorded (e.g. `status`): cmesh's own exit code.
                None => Ok(out.exit_code.unwrap_or(1)),
            }
        }
        Cmd::Sandbox { limit } => {
            let ws = workspace(&cli.workspace)?;
            let mut ledger = ws.open_ledger()?;
            let (mut added, mut seen) = (0, 0);
            for a in ledger.append_readings(sandbox::import(limit)?, Some("session_id"))? {
                if a.duplicate {
                    seen += 1;
                } else {
                    added += 1;
                    eprintln!(
                        "intelos: recorded #{}: {}",
                        a.record.seq, a.record.record.title
                    );
                }
            }
            eprintln!("intelos: sandbox: {added} new, {seen} already recorded");
            Ok(0)
        }
        Cmd::Status {
            format,
            source,
            max_age,
            no_git,
        } => {
            let ws = workspace(&cli.workspace)?;
            let mut p = compute_posture(&ws, &ws.open_ledger()?, max_age, no_git)?;
            if let Some(src) = source {
                intelligenceos::evidence::validate_name("source", &src)?;
                p = p.show_source(&src);
            }
            match format {
                Format::Text => print!("{}", render::posture_text(&p)),
                Format::Markdown => print!("{}", render::posture_markdown(&p)),
                Format::Json => println!("{}", serde_json::to_string_pretty(&p)?),
            }
            Ok(0)
        }
        Cmd::Gate {
            require,
            max_age,
            format,
            no_git,
        } => {
            let ws = workspace(&cli.workspace)?;
            let p = compute_posture(&ws, &ws.open_ledger()?, max_age, no_git)?;
            let reqs = if require.is_empty() {
                ws.config.requirements()?
            } else {
                require
            };
            let g = posture::gate(&p, &reqs);
            match format {
                Format::Json => println!("{}", serde_json::to_string_pretty(&g)?),
                _ => print!("{}", render::gate_text(&g)),
            }
            Ok(g.verdict.exit_code())
        }
        Cmd::Log {
            source,
            subject,
            kind,
            status,
            limit,
            format,
        } => {
            let ws = workspace(&cli.workspace)?;
            let rows = ws.open_ledger()?.query(&Query {
                source,
                subject,
                kind,
                status,
                limit: Some(limit),
            })?;
            match format {
                Format::Json => println!("{}", serde_json::to_string_pretty(&rows)?),
                _ => {
                    if rows.is_empty() {
                        println!("no records");
                    }
                    for r in &rows {
                        println!("{}", render::log_line(r));
                    }
                }
            }
            Ok(0)
        }
        Cmd::Show { seq, format } => {
            let ws = workspace(&cli.workspace)?;
            let Some(r) = ws.open_ledger()?.get(seq)? else {
                bail!("no record #{seq}")
            };
            match format {
                Format::Json => println!("{}", serde_json::to_string_pretty(&r)?),
                _ => print!("{}", render::record_text(&r)),
            }
            Ok(0)
        }
        Cmd::Verify {
            expect_head,
            format,
        } => {
            let ws = workspace(&cli.workspace)?;
            let ledger = ws.open_ledger()?;
            let mut v = ledger.verify()?;
            if let Some(want) = expect_head {
                let want = want.trim().to_ascii_lowercase();
                if want.len() != 64 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
                    bail!("--expect-head needs the 64 hex digits that `intelos verify` printed");
                }
                if want == GENESIS {
                    bail!("--expect-head: the head of an empty ledger proves nothing");
                }
                if v.ok && !ledger.has_hash(&want)? {
                    v.ok = false;
                    v.error = Some(format!(
                        "no record has the expected head {want}: the chain was rewritten, or its newest records were dropped"
                    ));
                }
            }
            match format {
                Format::Json => println!("{}", serde_json::to_string_pretty(&v)?),
                _ => {
                    if v.ok {
                        println!("ledger OK: {} records, chain intact", v.records);
                    } else {
                        println!(
                            "ledger TAMPERED: {}",
                            v.error.as_deref().unwrap_or("unknown problem")
                        );
                    }
                    println!("head: {}", v.head);
                }
            }
            Ok(if v.ok { 0 } else { 1 })
        }
        Cmd::Models { hash, format } => {
            let ws = workspace(&cli.workspace)?;
            platform::models(&ws, hash, matches!(format, Format::Json))
        }
        Cmd::EvalShard {
            task,
            model,
            shard,
            of,
            out,
            concurrency,
        } => platform::eval_shard(&task, &model, shard, of, &out, concurrency),
        Cmd::Eval {
            task,
            model,
            concurrency,
            limit,
            mesh,
            shards,
            worker_bin,
            answers,
            format,
        } => {
            let ws = workspace(&cli.workspace)?;
            if mesh {
                return platform::eval_mesh(
                    &ws,
                    &task,
                    &model,
                    shards,
                    concurrency,
                    worker_bin,
                    matches!(format, Format::Json),
                );
            }
            platform::eval(
                &ws,
                &task,
                &model,
                concurrency,
                limit,
                answers.as_deref(),
                matches!(format, Format::Json),
            )
        }
        Cmd::Route {
            task,
            data_class,
            model,
            format,
        } => {
            let ws = workspace(&cli.workspace)?;
            platform::route(&ws, task, data_class, model, matches!(format, Format::Json))
        }
        Cmd::Serve {
            listen,
            policy_keys,
        } => {
            let ws = workspace(&cli.workspace)?;
            platform::serve(ws, listen, &policy_keys)
        }
        Cmd::Policy { action } => match action {
            PolicyCmd::Status {
                policy_keys,
                format,
            } => {
                let ws = workspace(&cli.workspace)?;
                platform::policy_status(&ws, &policy_keys, matches!(format, Format::Json))
            }
            PolicyCmd::Approve { key, by, note } => {
                let ws = workspace(&cli.workspace)?;
                platform::policy_approve(&ws, key.as_deref(), by.as_deref(), note.as_deref())
            }
            PolicyCmd::Keygen { prefix } => platform::policy_keygen(&prefix),
        },
        Cmd::Deploy {
            alias,
            model,
            task,
            waiver,
        } => {
            let ws = workspace(&cli.workspace)?;
            platform::deploy(&ws, &alias, &model, task, &waiver.into_waiver()?)
        }
        Cmd::Train {
            task,
            base,
            name,
            data,
            command,
        } => {
            let ws = workspace(&cli.workspace)?;
            platform::train(&ws, &task, &base, &name, &data, &command)
        }
        Cmd::Promote {
            alias,
            candidate,
            task,
            alpha,
            format,
            waiver,
        } => {
            let ws = workspace(&cli.workspace)?;
            platform::promote(
                &ws,
                &alias,
                &candidate,
                &task,
                alpha,
                matches!(format, Format::Json),
                &waiver.into_waiver()?,
            )
        }
        Cmd::Agent { action } => match action {
            AgentCmd::Check {
                name,
                traces,
                format,
            } => {
                let ws = workspace(&cli.workspace)?;
                platform::agent_check(&ws, &name, &traces, matches!(format, Format::Json))
            }
        },
        Cmd::Rollback { alias, undo } => {
            let ws = workspace(&cli.workspace)?;
            platform::rollback(&ws, &alias, undo)
        }
        Cmd::Deployments { format } => {
            let ws = workspace(&cli.workspace)?;
            platform::deployments(&ws, matches!(format, Format::Json))
        }
        Cmd::Api { listen } => {
            let ws = workspace(&cli.workspace)?;
            let token = std::env::var(intelligenceos::api::TOKEN_ENV)
                .ok()
                .filter(|t| !t.is_empty());
            let api = intelligenceos::api::Api::new(ws.root.clone(), token)?;
            let listen = listen.unwrap_or_else(|| intelligenceos::api::DEFAULT_LISTEN.into());
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?
                .block_on(intelligenceos::api::serve(api, &listen))?;
            Ok(0)
        }
        Cmd::Usage { since, format } => {
            let ws = workspace(&cli.workspace)?;
            platform::usage(&ws, since, matches!(format, Format::Json))
        }
        Cmd::Mcp {
            allow_write,
            allow_any_path,
        } => {
            let ws = workspace(&cli.workspace)?;
            let mut server = Server::new(
                ws,
                McpConfig {
                    allow_write,
                    allow_any_path,
                },
            )?;
            let stdin = std::io::stdin();
            server.serve(stdin.lock(), std::io::stdout().lock())?;
            Ok(0)
        }
    }
}

fn compute_posture(
    ws: &Workspace,
    ledger: &Ledger,
    max_age: Option<String>,
    no_git: bool,
) -> Result<posture::Posture> {
    let max_age = match max_age {
        Some(s) => Some(parse_duration(&s)?),
        None => ws.config.max_age()?,
    };
    posture::compute(
        ledger,
        &posture::Options {
            max_age,
            check_git: !no_git,
            ..Default::default()
        },
    )
}
