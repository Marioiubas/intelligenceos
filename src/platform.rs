//! CLI commands for the platform: models, eval, route, serve, deploy, usage.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use intelligenceos::agent;
pub use intelligenceos::control::Waiver;
use intelligenceos::control::{
    self, approved_policy, check_deployable, deployment_record, full_eval, lineage, policy_detail,
    posture_opts, Outcome,
};
use intelligenceos::eval;
use intelligenceos::evidence::{sha256_hex, Status};
use intelligenceos::gateway::{self, Gateway};
use intelligenceos::policy;
use intelligenceos::provider::Clients;
use intelligenceos::router::{self, Evidence};
use intelligenceos::workspace::{parse_duration, Workspace};

fn evidence(ws: &Workspace) -> Result<Evidence> {
    Evidence::load(&ws.open_ledger()?, &posture_opts(ws)?)
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}

fn mark(s: Status) -> &'static str {
    match s {
        Status::Pass => "✔",
        Status::Fail => "✘",
        Status::Inconclusive => "?",
        Status::Info => "·",
    }
}

pub fn eval(
    ws: &Workspace,
    task: &str,
    model: &str,
    concurrency: usize,
    limit: Option<usize>,
    answers: Option<&std::path::Path>,
    as_json: bool,
) -> Result<i32> {
    let cfg = &ws.config;
    if let Some(p) = answers.filter(|p| p.exists()) {
        bail!("--answers {}: the file exists already", p.display());
    }
    let t = cfg
        .task(task)
        .with_context(|| format!("unknown task {task:?} (declare it in [[tasks]])"))?;
    let m = cfg
        .model(model)
        .with_context(|| format!("unknown model {model:?} (declare it in [[models]])"))?;
    let p = cfg.provider(&m.provider).expect("validated");
    let ds = eval::load_dataset(&ws.resolve(&t.dataset), t.dataset_sha256.as_deref())?;
    if let (Some(w), Some(pin)) = (&m.weights, &m.sha256) {
        let path = ws.resolve(w);
        let d = sha256_hex(
            &std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?,
        );
        if !d.eq_ignore_ascii_case(pin) {
            bail!("weights {} do not match model {}'s pinned sha256; refusing to evaluate the wrong model", path.display(), m.name);
        }
    }
    let clients = Clients::new(&cfg.providers)?;
    eprintln!(
        "evaluating {} on {} ({} items{}, {} via {}) ...",
        m.name,
        t.name,
        ds.items.len(),
        limit.map(|l| format!(", first {l}")).unwrap_or_default(),
        p.location.as_str(),
        p.name
    );
    let outcome = runtime()?.block_on(eval::run(
        t,
        m,
        p,
        &clients,
        &ds,
        &eval::Options { concurrency, limit },
    ))?;
    if let Some(p) = answers {
        eval::write_answers(p, &ds, &outcome.results)?;
    }
    let mut ledger = ws.open_ledger()?;
    let mut record = outcome.record;
    record.detail["policy"] = policy_detail(&policy::check(
        &ledger,
        &ws.config,
        &policy::trusted_keys(&[])?,
    )?);
    let a = ledger.append(record)?;
    if a.duplicate {
        // Never report an older record as this run's result.
        bail!(
            "the ledger already holds an identical evaluation (#{}); nothing new was recorded",
            a.record.seq
        );
    }
    let r = &a.record;
    if as_json {
        println!("{}", serde_json::to_string_pretty(r)?);
    } else {
        println!("recorded #{}: {}", r.seq, r.record.title);
        let d = &r.record.detail;
        if let Some(e) = d.pointer("/result/first_error").and_then(Value::as_str) {
            println!("  first error: {e}");
        }
        if let Some(p50) = d.pointer("/cost/p50_latency_ms").and_then(Value::as_u64) {
            println!("  p50 latency {p50} ms");
        }
        match r.record.status {
            Status::Pass => {
                println!("  pass: the lower bound clears min_score with n ≥ min_samples")
            }
            Status::Fail => println!("  fail: even the upper bound is below min_score"),
            _ if limit.is_some_and(|l| l < ds.items.len()) => {
                println!("  inconclusive: --limit measured only a part of the dataset")
            }
            _ => println!("  inconclusive: too few samples, or the interval straddles min_score"),
        }
    }
    Ok(r.record.status.exit_code())
}

pub fn agent_check(ws: &Workspace, name: &str, traces: &Path, as_json: bool) -> Result<i32> {
    let a = ws
        .config
        .agent(name)
        .with_context(|| format!("unknown agent {name:?} (declare it in [[agents]])"))?;
    let config_path = a.config.as_ref().map(|p| ws.resolve(p));
    let config = agent::config_digest(a, config_path.as_deref())?;
    let t = agent::load_traces(traces)?;
    let checked = agent::check(a, &t);
    let mut record = agent::record(
        a,
        config_path.as_deref().zip(config.as_deref()),
        &t,
        &checked,
    );
    let mut ledger = ws.open_ledger()?;
    record.detail["policy"] = policy_detail(&policy::check(
        &ledger,
        &ws.config,
        &policy::trusted_keys(&[])?,
    )?);
    let appended = ledger.append(record)?;
    let r = &appended.record;
    if as_json {
        println!("{}", serde_json::to_string_pretty(r)?);
    } else {
        println!("recorded #{}: {}", r.seq, r.record.title);
        for c in &checked.contracts {
            let mark = if c.violations > c.spec.max {
                "BROKEN"
            } else {
                "ok"
            };
            println!(
                "  {:<6} {} ({}): {} violating run(s), max {}{}",
                mark,
                c.spec.id,
                c.spec.kind.as_str(),
                c.violations,
                c.spec.max,
                if c.run_ids.is_empty() {
                    String::new()
                } else {
                    format!(
                        " e.g. {}",
                        c.run_ids
                            .iter()
                            .take(5)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            );
        }
        match r.record.status {
            Status::Pass => {
                println!("  pass: no contract exceeded its max, with enough completed runs")
            }
            Status::Fail => {
                println!("  fail: a contract was broken more often than its max allows")
            }
            _ => println!(
                "  inconclusive: {} completed of min_trials {}, {} errored",
                checked.trials - checked.errors,
                a.min_trials,
                checked.errors
            ),
        }
    }
    Ok(r.record.status.exit_code())
}

pub fn route(
    ws: &Workspace,
    task: Option<String>,
    data_class: Option<String>,
    model: Option<String>,
    as_json: bool,
) -> Result<i32> {
    let ev = evidence(ws)?;
    let d = router::route(
        &ws.config,
        &ev,
        &router::Request {
            model,
            task,
            data_class,
        },
    )
    .map_err(|e| anyhow::anyhow!(e.0))?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&d)?);
    } else {
        println!(
            "data class {} → allowed locations: {}{}",
            d.data_class,
            d.allowed_locations
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            d.task
                .as_deref()
                .map(|t| format!(" · task {t}"))
                .unwrap_or_default()
        );
        for c in &d.candidates {
            let chosen = d.selected.as_deref() == Some(c.model.as_str());
            println!(
                "  {} {:<20} {:<13} {}",
                if chosen {
                    "→"
                } else if c.eligible {
                    "✔"
                } else {
                    "✘"
                },
                c.model,
                c.location.as_str(),
                if c.eligible {
                    c.evaluation
                        .as_ref()
                        .map(|e| format!("evaluation #{} {}", e.seq, e.status.as_str()))
                        .unwrap_or_else(|| "no task: security policy only".into())
                } else {
                    c.reasons.join("; ")
                }
            );
        }
        match &d.selected {
            Some(m) => println!("selected: {m} (prefer {:?})", d.prefer),
            None => println!("REFUSED: {}", d.refusal.as_deref().unwrap_or("")),
        }
    }
    Ok(if d.selected.is_some() { 0 } else { 1 })
}

pub fn serve(ws: Workspace, listen: Option<String>, policy_keys: &[PathBuf]) -> Result<i32> {
    let opts = gateway::Options {
        listen: listen.clone(),
        refresh: Duration::from_secs(5),
        posture: posture_opts(&ws)?,
        trusted_policy_keys: policy::trusted_keys(policy_keys)?,
    };
    let rt = runtime()?;
    rt.block_on(async move {
        let gw = Gateway::new(ws, &opts)?;
        gateway::serve(gw, listen).await
    })?;
    Ok(0)
}

pub fn models(ws: &Workspace, hash: bool, as_json: bool) -> Result<i32> {
    let (out, mismatch) = control::models_report(ws, hash)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else if out.is_empty() {
        println!("no models declared; add [[providers]] and [[models]] to intelos.toml");
    } else {
        for m in &out {
            println!(
                "{}  {} via {} ({}){}",
                m["name"].as_str().unwrap_or(""),
                m["upstream"].as_str().unwrap_or(""),
                m["provider"].as_str().unwrap_or(""),
                m["location"].as_str().unwrap_or(""),
                m["license"]
                    .as_str()
                    .map(|l| format!(" · license {l}"))
                    .unwrap_or_default()
            );
            match (&m["weights_sha256"], &m["weights_match"]) {
                (Value::String(d), Value::Bool(true)) => {
                    println!("    weights {}… match the pin", &d[..12])
                }
                (Value::String(d), Value::Bool(false)) => {
                    println!("    weights {}… DO NOT match the pinned sha256", &d[..12])
                }
                (Value::String(d), _) => {
                    println!("    weights sha256 = \"{d}\"  (not pinned; add it to [[models]])")
                }
                _ => {}
            }
            for e in m["evaluations"].as_array().into_iter().flatten() {
                let status: Option<Status> = serde_json::from_value(e["status"].clone()).ok();
                match status {
                    Some(s) => println!(
                        "    {} {:<24} #{} score {}{}",
                        mark(s),
                        e["task"].as_str().unwrap_or(""),
                        e["seq"],
                        e["score"]
                            .as_f64()
                            .map(|x| format!("{x:.3}"))
                            .unwrap_or("-".into()),
                        e["stale"]
                            .as_str()
                            .map(|w| format!("  (stale: {w})"))
                            .unwrap_or_default()
                    ),
                    None => println!(
                        "    ? {:<24} not evaluated",
                        e["task"].as_str().unwrap_or("")
                    ),
                }
            }
        }
    }
    Ok(if mismatch { 1 } else { 0 })
}

/// Print a deployment outcome the way the CLI always has; exit 1 on refusal.
fn report(o: Outcome) -> Result<i32> {
    match o {
        Outcome::Recorded {
            seq,
            title,
            evaluation_seq,
        } => {
            println!(
                "recorded #{seq}: {title}{}",
                evaluation_seq
                    .map(|s| format!(" (evidence #{s})"))
                    .unwrap_or_default()
            );
            Ok(0)
        }
        Outcome::Unchanged(m) => {
            println!("{m}");
            Ok(0)
        }
        Outcome::Refused(control::Refusal::Rule, m) => {
            eprintln!("refused: {m}");
            Ok(1)
        }
        Outcome::Refused(_, m) => bail!("{m}"),
    }
}

pub fn deploy(
    ws: &Workspace,
    alias: &str,
    model: &str,
    task: Option<String>,
    waiver: &Waiver,
) -> Result<i32> {
    report(control::deploy(
        ws,
        alias,
        model,
        task.as_deref(),
        waiver,
        &json!({}),
    )?)
}

pub fn rollback(ws: &Workspace, alias: &str, undo: Option<i64>) -> Result<i32> {
    match control::rollback(ws, alias, undo, &json!({}))? {
        // The CLI never printed the evidence seq for a rollback.
        Outcome::Recorded { seq, title, .. } => {
            println!("recorded #{seq}: {title}");
            Ok(0)
        }
        o => report(o),
    }
}

pub fn deployments(ws: &Workspace, as_json: bool) -> Result<i32> {
    let ledger = ws.open_ledger()?;
    let report = control::deployments_report(&ledger)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(0);
    }
    let current = router::load_deployments(&ledger)?;
    let history = report["history"].as_array().cloned().unwrap_or_default();
    if current.is_empty() {
        println!("no deployments");
    }
    for d in current.values() {
        println!(
            "{:<20} → {}{}  (#{}, {})",
            d.alias,
            d.model,
            d.task
                .as_deref()
                .map(|t| format!(" for {t}"))
                .unwrap_or_default(),
            d.seq,
            d.recorded_at
        );
    }
    if history.len() > current.len() {
        println!("\nhistory:");
        for r in &history {
            println!(
                "  #{:<5} {}  {}",
                r["seq"],
                r["recorded_at"].as_str().unwrap_or(""),
                r["record"]["title"].as_str().unwrap_or("")
            );
        }
    }
    Ok(0)
}

pub fn usage(ws: &Workspace, since: Option<String>, as_json: bool) -> Result<i32> {
    let cutoff = since
        .as_deref()
        .map(parse_duration)
        .transpose()?
        .map(|d| SystemTime::now() - d);
    let report = control::usage_report(&ws.open_ledger()?, cutoff)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(0);
    }
    let total = report["requests"].as_u64().unwrap_or(0);
    println!(
        "{total} request(s){}",
        since
            .map(|s| format!(" in the last {s}"))
            .unwrap_or_default()
    );
    let line = |name: &str, m: &Value| {
        let parts: Vec<String> = m
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| format!("{k} {v}"))
            .collect();
        println!(
            "  {name:<10} {}",
            if parts.is_empty() {
                "-".into()
            } else {
                parts.join(" · ")
            }
        );
    };
    line("decision", &report["by_decision"]);
    if let Some(n) = report["without_outcome"].as_u64().filter(|n| *n > 0) {
        println!(
            "  GAP        {n} request(s) with a recorded decision and no outcome: sent or about to be,\n             \
             the answer, tokens and cost are unknown (or still running)"
        );
    }
    line("location", &report["by_location"]);
    line("class", &report["by_class"]);
    line("model", &report["by_model"]);
    if let Some(share) = report["owned_share"].as_f64() {
        println!(
            "  owned      {:.1}% of routed requests ran on owned hardware",
            100.0 * share
        );
    }
    let usd = report["usd"].as_f64().unwrap_or(0.0);
    let usd_unknown = report["usd_unknown_requests"].as_u64().unwrap_or(0);
    println!(
        "  cost       ${usd:.4}{}",
        if usd_unknown > 0 {
            format!(" (+{usd_unknown} request(s) with unknown token usage)")
        } else {
            String::new()
        }
    );
    Ok(0)
}

pub fn policy_status(ws: &Workspace, keys: &[PathBuf], as_json: bool) -> Result<i32> {
    let c = policy::check(&ws.open_ledger()?, &ws.config, &policy::trusted_keys(keys)?)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&c)?);
    } else {
        println!("policy {}", c.policy_sha256);
        if c.approved {
            println!(
                "  approved in record #{}{}",
                c.approval_seq.unwrap_or_default(),
                c.signed_by
                    .as_deref()
                    .map(|k| format!(", signed by trusted key {}…", &k[..16]))
                    .unwrap_or_default()
            );
        } else {
            println!("  NOT APPROVED: {}", c.reason.as_deref().unwrap_or(""));
            for ch in &c.changes {
                println!("    {ch}");
            }
        }
    }
    Ok(if c.approved { 0 } else { 1 })
}

pub fn policy_approve(
    ws: &Workspace,
    key: Option<&Path>,
    by: Option<&str>,
    note: Option<&str>,
) -> Result<i32> {
    let mut ledger = ws.open_ledger()?;
    let key = key.map(policy::load_signing).transpose()?;
    let prev = policy::latest_approval(&ledger)?;
    let digest = policy::digest(&ws.config);
    if prev
        .as_ref()
        .is_some_and(|p| p.policy_sha256 == digest && (key.is_none() || p.signature.is_some()))
    {
        println!("policy {}… is already approved", &digest[..12]);
        return Ok(0);
    }
    let rec = policy::approval_record(&ws.config, key.as_ref(), by, note, prev.as_ref());
    let changes: Vec<String> = rec.detail["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    let a = ledger.append(rec)?;
    println!("recorded #{}: {}", a.record.seq, a.record.record.title);
    for c in changes {
        println!("  {c}");
    }
    if key.is_none() {
        println!("  unsigned: a gateway started with --policy-key will not accept it");
    }
    Ok(0)
}

pub fn policy_keygen(prefix: &Path) -> Result<i32> {
    let (secret, public) = policy::keygen(prefix)?;
    println!(
        "secret key {} (keep it away from agents and the workspace)",
        secret.display()
    );
    println!(
        "public key {} (give it to `intelos serve --policy-key`)",
        public.display()
    );
    Ok(0)
}

// ----- personalization: train, then promote only on evidence -----

#[allow(clippy::too_many_arguments)]
pub fn train(
    ws: &Workspace,
    task: &str,
    base: &str,
    name: &str,
    data: &Path,
    command: &[String],
) -> Result<i32> {
    use intelligenceos::adapters::neuralsurgeon;
    use intelligenceos::train;

    intelligenceos::evidence::validate_name("model name", name)?;
    let cfg = &ws.config;
    let t = cfg
        .task(task)
        .with_context(|| format!("unknown task {task:?}"))?;
    let b = cfg
        .model(base)
        .with_context(|| format!("unknown base model {base:?}"))?;
    if command.is_empty() {
        bail!("give the training command after --, e.g. -- python finetune.py --base …");
    }
    let eval_ds = eval::load_dataset(&ws.resolve(&t.dataset), t.dataset_sha256.as_deref())?;
    let train_path =
        std::fs::canonicalize(data).with_context(|| format!("training data {}", data.display()))?;
    let train_ds = eval::load_dataset(&train_path, None)?;
    let o = train::overlap(&train_ds.items, &eval_ds);
    if !o.is_empty() {
        eprintln!(
            "refused: the training data contains {} evaluation input(s) and {} evaluation id(s) \
             of task {task} (e.g. {}). A model trained on its test set proves nothing on it.",
            o.inputs.len(),
            o.ids.len(),
            o.inputs
                .iter()
                .chain(&o.ids)
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
        return Ok(1);
    }

    let stamp = humantime::format_rfc3339_seconds(SystemTime::now())
        .to_string()
        .replace(':', "");
    let out = ws
        .root
        .join(".intelos/train")
        .join(format!("{name}-{stamp}"));
    std::fs::create_dir_all(&out)?;
    eprintln!(
        "training {name} from {base} on {} examples ({} held-out items checked: no overlap)\n  output {}",
        train_ds.items.len(),
        eval_ds.items.len(),
        out.display()
    );
    let t0 = std::time::Instant::now();
    let status = std::process::Command::new(&command[0])
        .args(&command[1..])
        .current_dir(&ws.root)
        .env("INTELOS_TRAIN_DATA", &train_path)
        .env("INTELOS_SYSTEM", t.system.as_deref().unwrap_or(""))
        .env("INTELOS_OUT", &out)
        .env("INTELOS_TASK", task)
        .env("INTELOS_BASE_MODEL", base)
        .status()
        .with_context(|| format!("running {}", command[0]))?;
    let seconds = t0.elapsed().as_secs_f64();

    let mut ledger = ws.open_ledger()?;
    let manifest: Option<Value> = std::fs::read(out.join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let mut problems = Vec::new();
    let weights = manifest
        .as_ref()
        .and_then(|m| m["weights"].as_str())
        .map(|w| ws.root.join(w));
    let weights_sha256 = match &weights {
        Some(w) => match std::fs::read(w) {
            Ok(b) => Some(sha256_hex(&b)),
            Err(e) => {
                problems.push(format!("weights {}: {e}", w.display()));
                None
            }
        },
        None => {
            problems.push("no manifest.json with \"weights\" in the output directory".into());
            None
        }
    };
    let ns = match manifest
        .as_ref()
        .and_then(|m| m["neuralsurgeon_run"].as_str())
    {
        Some(run) => {
            let rec =
                neuralsurgeon::ingest_run(&ws.root.join(run), neuralsurgeon::FailOn::Warning)?;
            let a = &ledger.append_readings(vec![rec], None)?[0];
            println!("recorded #{}: {}", a.record.seq, a.record.record.title);
            Some((a.record.seq, a.record.record.status))
        }
        None => None,
    };
    #[cfg(unix)]
    if let Some(sig) = std::os::unix::process::ExitStatusExt::signal(&status) {
        problems.push(format!(
            "training command was killed by signal {sig}{}",
            if sig == 9 {
                " (often the out-of-memory killer)"
            } else {
                ""
            }
        ));
    }
    let train_path_s = train_path.display().to_string();
    let rec = train::training_record(&train::TrainingRun {
        task,
        name,
        base_model: base,
        base_sha256: b.sha256.as_deref(),
        train_path: &train_path_s,
        train_sha256: &train_ds.sha256,
        train_n: train_ds.items.len(),
        eval_sha256: &eval_ds.sha256,
        command,
        exit_code: status.code(),
        seconds,
        manifest,
        weights_sha256: weights_sha256.clone(),
        neuralsurgeon: ns,
        problems,
    });
    let a = ledger.append(rec)?;
    let r = &a.record;
    println!("recorded #{}: {}", r.seq, r.record.title);
    for p in r.record.detail["problems"].as_array().into_iter().flatten() {
        println!("  problem: {}", p.as_str().unwrap_or_default());
    }
    if let (Some(w), Some(h)) = (&weights, &weights_sha256) {
        let rel = w.strip_prefix(&ws.root).unwrap_or(w);
        println!(
            "\nAdd it to intelos.toml, approve the policy, then evaluate it:\n\n\
             [[models]]\nname = \"{name}\"\nprovider = \"{}\"     # where it will be served\n\
             upstream = \"{name}\"\nweights = \"{}\"\nsha256 = \"{h}\"\nbase = \"{base}\"\n{}",
            b.provider,
            rel.display(),
            b.license
                .as_deref()
                .map(|l| format!("license = \"{l}\"   # inherited from {base}: check its terms for derivatives\n"))
                .unwrap_or_default()
        );
    }
    Ok(r.record.status.exit_code())
}

pub fn promote(
    ws: &Workspace,
    alias: &str,
    candidate: &str,
    task: &str,
    alpha: f64,
    as_json: bool,
    waiver: &Waiver,
) -> Result<i32> {
    for _ in 0..control::ATTEMPTS {
        if let Some(code) = promote_once(ws, alias, candidate, task, alpha, as_json, waiver)? {
            return Ok(code);
        }
    }
    eprintln!("refused: {}", control::KEEPS_CHANGING);
    Ok(1)
}

/// `None`: the evidence changed before the promotion could be recorded, and
/// nothing was printed.
fn promote_once(
    ws: &Workspace,
    alias: &str,
    candidate: &str,
    task: &str,
    alpha: f64,
    as_json: bool,
    waiver: &Waiver,
) -> Result<Option<i32>> {
    use intelligenceos::train;
    use std::collections::BTreeSet;

    let mut ledger = ws.open_ledger()?;
    let since = ledger.newest_seq()?;
    let refuse = |msg: String| -> Result<Option<i32>> {
        eprintln!("refused: {msg}");
        Ok(Some(1))
    };
    let pol = match approved_policy(ws, &ledger) {
        Ok(p) => p,
        Err(e) => return refuse(format!("{e:#}")),
    };
    let ev = Evidence::load(&ledger, &posture_opts(ws)?)?;
    let Some(current) = ev.deployments.get(alias) else {
        return refuse(format!(
            "{alias} is not deployed yet; use `intelos deploy` first"
        ));
    };
    let incumbent = current.model.clone();
    if incumbent == candidate {
        println!("{alias} already serves {candidate}");
        return Ok(Some(0));
    }
    let cand_seq = match check_deployable(ws, &ev, candidate, Some(task)) {
        Ok(s) => s.context("no evaluation")?,
        Err(e) => return refuse(format!("{e:#}")),
    };
    let Some(inc_eval) = ev.evals.get(&(task.to_string(), incumbent.clone())) else {
        return refuse(format!(
            "no evaluation of the incumbent {incumbent} on {task} to compare with"
        ));
    };
    let (cd, id) = match (
        full_eval(&ledger, cand_seq),
        full_eval(&ledger, inc_eval.seq),
    ) {
        (Ok(c), Ok(i)) => (c, i),
        (Err(e), _) | (_, Err(e)) => return refuse(format!("{e:#}")),
    };
    if cd.pointer("/dataset/sha256") != id.pointer("/dataset/sha256") {
        return refuse(format!(
            "evaluations #{cand_seq} and #{} used different datasets; compare on the same items",
            inc_eval.seq
        ));
    }
    if inc_eval.stale.is_some() {
        return refuse(format!(
            "the incumbent's evaluation #{} is stale; re-run it so both are current",
            inc_eval.seq
        ));
    }
    let pinned = ws
        .config
        .model(&incumbent)
        .and_then(|m| m.sha256.as_deref());
    if let Some(why) = router::other_weights(pinned, inc_eval) {
        return refuse(format!(
            "the incumbent {incumbent} has no evaluation of the weights it uses now: {why}; evaluate it again"
        ));
    }
    // Results of different metrics or prompts cannot be compared either. This
    // holds for the candidate even if the policy requires no evaluation.
    let t = ws.config.task(task).expect("checked");
    let cand_eval = ev.evals.get(&(task.to_string(), candidate.to_string()));
    for (model, e) in [(candidate, cand_eval), (&incumbent, Some(inc_eval))] {
        let changed = e.map(|e| router::other_definition(t, e));
        if let Some(why) = changed.filter(|c| !c.is_empty()) {
            return refuse(format!(
                "{model} has no evaluation under the task's current definition: {}; evaluate it again",
                why.join("; ")
            ));
        }
    }
    let training = match lineage(ws, &ledger, candidate, task, waiver) {
        Ok(l) => l,
        Err(e) => return refuse(format!("{e:#}")),
    };
    let ds = eval::load_dataset(&ws.resolve(&t.dataset), t.dataset_sha256.as_deref())?;
    let ids: Vec<String> = ds.items.iter().map(|i| i.id.clone()).collect();
    let failed = |d: &Value| -> BTreeSet<String> {
        d.pointer("/result/failed_ids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(String::from))
            .collect()
    };
    let cmp = train::paired_comparison(&ids, &failed(&cd), &failed(&id), alpha);
    let summary = format!(
        "{candidate} {}/{} vs {incumbent} {}/{} on the same items: {} better, {} worse, p = {:.2e}",
        cmp.candidate_correct,
        cmp.n,
        cmp.incumbent_correct,
        cmp.n,
        cmp.wins,
        cmp.losses,
        cmp.p_value
    );
    let shown = serde_json::to_string_pretty(&cmp)?;
    if !cmp.better {
        if as_json {
            println!("{shown}");
        }
        eprintln!("{summary}");
        return refuse(format!(
            "{candidate} is not significantly better than {incumbent} (needs more wins than losses and p < {alpha})"
        ));
    }
    let weights = match control::check_weights(ws, candidate) {
        Ok(w) => w,
        Err(e) => return refuse(format!("{e:#}")),
    };
    let record = deployment_record(
        alias,
        candidate,
        Some(task),
        json!({"evaluation_seq": cand_seq, "policy": policy_detail(&pol),
               "previous": {"model": incumbent, "seq": current.seq},
               "training": training, "weights_sha256": weights,
               "promotion": {"incumbent_evaluation_seq": inc_eval.seq, "comparison": cmp}}),
    );
    let Some(a) = control::record_decision(&mut ledger, record, since)? else {
        return Ok(None);
    };
    if as_json {
        println!("{shown}");
    } else {
        println!("{summary}");
        println!(
            "recorded #{}: {} (promoted)",
            a.record.seq, a.record.record.title
        );
    }
    Ok(Some(0))
}

// ----- evaluation sharded across a ComputeMesh cluster -----

/// File each shard writes in its task workspace; collected by ComputeMesh.
const SHARD_FILE: &str = "intelos-shard.json";

/// What code this binary is: version, git commit, and whether the source tree
/// had uncommitted changes when it was built. Shards whose build differs from
/// the submitter's are refused at merge.
pub fn build_info() -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "commit": env!("INTELOS_GIT_COMMIT"),
        "dirty": env!("INTELOS_GIT_DIRTY") == "true",
    })
}

fn build_label(b: &Value) -> String {
    if b.is_null() {
        return "of unknown build (too old to report one)".into();
    }
    let c = b["commit"].as_str().unwrap_or("?");
    format!(
        "{} @ {}{}",
        b["version"].as_str().unwrap_or("?"),
        &c[..c.len().min(12)],
        if b["dirty"] == true { "+dirty" } else { "" }
    )
}

/// How mesh workers get `intelos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum WorkerBin {
    /// Send this binary with the job (every worker must share this OS and CPU).
    Ship,
    /// Run the `intelos` on each worker's PATH, built on that machine (mixed
    /// operating systems). Shards must report the same build as this binary.
    Installed,
}

/// This machine's name for the shard report: `/etc/hostname` (Linux), else
/// `$HOSTNAME`, `%COMPUTERNAME%` (Windows), else the `hostname` command
/// (macOS has no `/etc/hostname`).
fn host_name() -> String {
    let clean = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .and_then(clean)
        .or_else(|| std::env::var("HOSTNAME").ok().and_then(clean))
        .or_else(|| std::env::var("COMPUTERNAME").ok().and_then(clean))
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .and_then(clean)
        })
        .unwrap_or_else(|| "unknown".into())
}

/// `$INTELOS_PROVIDER_URL_<PROVIDER>` (upper case, `-` → `_`) on a worker
/// overrides the provider's base_url there: each machine names its own local
/// model server.
fn provider_override_var(name: &str) -> String {
    format!(
        "INTELOS_PROVIDER_URL_{}",
        name.to_uppercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    )
}

/// Runs on a ComputeMesh worker: evaluate every `of`-th item starting at
/// `shard`, and write the scored items plus what this worker can attest
/// about itself (its weights digest, the dataset it saw).
pub fn eval_shard(
    task: &str,
    model: &str,
    shard: usize,
    of: usize,
    out: &Path,
    concurrency: usize,
) -> Result<i32> {
    if of == 0 || shard >= of {
        bail!("--shard must be below --of");
    }
    let cwd = std::env::current_dir()?;
    let (ws, _) = Workspace::init(&cwd)?;
    let cfg = &ws.config;
    let t = cfg
        .task(task)
        .with_context(|| format!("unknown task {task:?}"))?;
    let m = cfg
        .model(model)
        .with_context(|| format!("unknown model {model:?}"))?;
    let mut p = cfg.provider(&m.provider).expect("validated").clone();
    if let Ok(url) = std::env::var(provider_override_var(&p.name)) {
        p.base_url = url;
    }
    let ds = eval::load_dataset(&ws.resolve(&t.dataset), t.dataset_sha256.as_deref())?;
    // The worker's own copy of the weights, if it has one: $INTELOS_WEIGHTS_ROOT
    // is where this machine keeps model files.
    let weights_sha256 = match (&m.weights, std::env::var_os("INTELOS_WEIGHTS_ROOT")) {
        (Some(w), Some(root)) => {
            let path = PathBuf::from(root).join(w);
            Some(sha256_hex(
                &std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?,
            ))
        }
        _ => None,
    };
    let items: Vec<&eval::Item> = ds.items.iter().skip(shard).step_by(of).collect();
    let clients = Clients::new(std::slice::from_ref(&p))?;
    let t0 = std::time::Instant::now();
    let results = runtime()?.block_on(eval::run_items(t, m, &p, &clients, &items, concurrency));
    let host = host_name();
    let doc = json!({
        "shard": shard, "of": of,
        "task_index": std::env::var("CMESH_TASK_INDEX").ok(),
        "host": host,
        "platform": format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
        "build": build_info(),
        "provider_url": p.base_url,
        "dataset_sha256": ds.sha256,
        "weights_sha256": weights_sha256,
        "seconds": t0.elapsed().as_secs_f64(),
        "results": results,
    });
    std::fs::write(out, serde_json::to_vec_pretty(&doc)?)?;
    let errors = results.iter().filter(|r| r.error.is_some()).count();
    eprintln!(
        "shard {shard}/{of}: {} items, {} correct, {errors} errors",
        results.len(),
        results.iter().filter(|r| r.correct).count()
    );
    Ok(0)
}

pub fn eval_mesh(
    ws: &Workspace,
    task: &str,
    model: &str,
    shards: usize,
    concurrency: usize,
    worker_bin: WorkerBin,
    as_json: bool,
) -> Result<i32> {
    let cfg = &ws.config;
    let t = cfg
        .task(task)
        .with_context(|| format!("unknown task {task:?}"))?;
    let m = cfg
        .model(model)
        .with_context(|| format!("unknown model {model:?}"))?;
    let p = cfg.provider(&m.provider).expect("validated");
    if shards == 0 {
        bail!("--shards must be at least 1");
    }
    let dataset_path = ws.resolve(&t.dataset);
    let ds = eval::load_dataset(&dataset_path, t.dataset_sha256.as_deref())?;
    let rel_dataset = t.dataset.clone();
    if rel_dataset.is_absolute() || rel_dataset.components().any(|c| c.as_os_str() == "..") {
        bail!("for --mesh the task's dataset must be a path inside the workspace");
    }
    let cmesh = std::env::var("INTELOS_CMESH").unwrap_or_else(|_| "cmesh".into());
    let exe = std::env::current_exe()?;
    let stamp = humantime::format_rfc3339_nanos(SystemTime::now())
        .to_string()
        .replace([':', '.'], "");
    std::fs::create_dir_all(ws.root.join(".intelos/mesh"))?;
    let fetch_dir = ws
        .root
        .join(".intelos/mesh")
        .join(format!("{task}-{model}-{stamp}"));
    // A fresh directory per run: results of an earlier run can never be merged.
    std::fs::create_dir(&fetch_dir).with_context(|| format!("creating {}", fetch_dir.display()))?;
    // Workers run tasks under `sh -c` (Unix) or `cmd /C` (Windows). A shipped
    // binary lands in the task workspace under the submitter's naming; an
    // installed one is found on the worker's PATH by either shell.
    let (program, ship_as) = match worker_bin {
        WorkerBin::Installed => ("intelos", None),
        WorkerBin::Ship if cfg!(windows) => (".\\intelos.exe", Some("intelos.exe")),
        WorkerBin::Ship => ("./intelos", Some("intelos")),
    };
    for name in [task, model] {
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            bail!("for --mesh, task and model names must be letters, digits, '-', '_' or '.' ({name:?})");
        }
    }
    let inner = format!(
        "{program} eval-shard --task {task} --model {model} --shard {{i}} --of {shards} --out {SHARD_FILE} -j {concurrency}"
    );
    let my_build = build_info();
    eprintln!(
        "evaluating {model} on {task}: {} items in {shards} shards on ComputeMesh ...",
        ds.items.len()
    );
    let out = std::process::Command::new(&cmesh)
        .args(["submit", "--json", "--wait", "--attempts", "2"])
        .args(["--range", &format!("0:{}", shards - 1)])
        .args(["--name", &format!("intelos eval {task}/{model}")])
        .args(
            ship_as
                .map(|n| vec!["--input".to_string(), format!("{}:{n}", exe.display())])
                .unwrap_or_default(),
        )
        .args([
            "--input",
            &format!("{}:intelos.toml", ws.root.join("intelos.toml").display()),
        ])
        .args([
            "--input",
            &format!("{}:{}", dataset_path.display(), rel_dataset.display()),
        ])
        .args(["--collect", SHARD_FILE, "--"])
        .arg(&inner)
        .stderr(std::process::Stdio::inherit())
        .output()
        .with_context(|| format!("running {cmesh} (set $INTELOS_CMESH to its path)"))?;
    // ComputeMesh 1.3's versioned `submitted` document, judged as the
    // `intelos mesh` adapter judges it: a conclusive evaluation needs exit 0,
    // one `computemesh.cli/v1` `submitted` document whose job is the job
    // submitted, `state: "succeeded"`, `finished: true` and `durable: true`.
    use intelligenceos::adapters::computemesh as cm;
    let exit = out.status.code();
    let exit_text = exit.map_or("killed by a signal".to_string(), |c| format!("exit {c}"));
    // Raw bytes: stdout that is not UTF-8 is not a document (A-3).
    let job_run = cm::assess_json_bytes(&out.stdout, exit, cm::Expect::Submitted { wait: true });
    // Output that is not a usable document (an older cmesh, another schema,
    // an error document, truncated JSON, several documents, an interrupted
    // cmesh) is refused, and nothing is recorded.
    if let Some(p) = &job_run.document_problem {
        bail!("{cmesh} submit --json --wait ({exit_text}): {p}");
    }
    let Some(job_id) = job_run.job_id else {
        bail!("{cmesh} submit --json --wait ({exit_text}): the submitted document has no job id");
    };
    let job = job_run.job.clone().unwrap_or_default();
    let state = job.state.clone().unwrap_or_else(|| "unknown".into());
    let f = std::process::Command::new(&cmesh)
        .args(["fetch", &job_id.to_string(), "--force", "--out"])
        .arg(&fetch_dir)
        .stdout(std::process::Stdio::null())
        .status();
    // A failed retrieval is evidence in its own right: it is recorded, and
    // it blocks a conclusive result even if every shard file is present.
    let fetch = match &f {
        Ok(st) => json!({"ok": st.success(), "exit_code": st.code()}),
        Err(e) => json!({"ok": false, "exit_code": null, "error": format!("{e}")}),
    };
    let fetch_ok = f.as_ref().is_ok_and(|st| st.success());

    let mut results = Vec::new();
    let mut shard_info = Vec::new();
    let mut extra = eval::Summary::default();
    if !fetch_ok {
        extra.inconclusive = true;
        extra.limitations.push(format!(
            "cmesh fetch of ComputeMesh job {job_id} failed ({}); the shard results cannot be \
             trusted to be complete.",
            match &f {
                Ok(st) => st
                    .code()
                    .map_or("killed by a signal".to_string(), |c| format!("exit {c}")),
                Err(e) => e.to_string(),
            }
        ));
        eprintln!("warning: cmesh fetch failed; the evaluation is inconclusive");
    }
    for i in 0..shards {
        let path = fetch_dir.join(i.to_string()).join(SHARD_FILE);
        let doc: Option<Value> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let Some(doc) = doc else {
            extra.inconclusive = true;
            extra.limitations.push(format!(
                "Shard {i} produced no results (ComputeMesh job {job_id} {state})."
            ));
            shard_info.push(json!({"shard": i, "ok": false}));
            continue;
        };
        if doc["dataset_sha256"].as_str() != Some(ds.sha256.as_str()) {
            bail!("shard {i} evaluated a different dataset; refusing to merge");
        }
        if doc["build"] != my_build {
            bail!(
                "shard {i} on {} ({}) ran intelos {} but this is {}; build both from the same commit, refusing to merge",
                doc["host"].as_str().unwrap_or("?"),
                doc["platform"].as_str().unwrap_or("?"),
                build_label(&doc["build"]),
                build_label(&my_build)
            );
        }
        if doc["shard"].as_u64() != Some(i as u64) || doc["of"].as_u64() != Some(shards as u64) {
            extra.inconclusive = true;
            extra.limitations.push(format!(
                "Shard {i}'s file reports shard {} of {}, not {i} of {shards}; not merged.",
                doc["shard"], doc["of"]
            ));
            shard_info.push(json!({"shard": i, "ok": false}));
            continue;
        }
        if my_build["dirty"] == true {
            extra.limitations.push(
                "intelos was built from a source tree with uncommitted changes; the commit does not fully identify the code.".into(),
            );
        }
        match (doc["weights_sha256"].as_str(), &m.sha256) {
            (Some(w), Some(pin)) if !w.eq_ignore_ascii_case(pin) => bail!(
                "shard {i} on {} has different weights ({}…) than {model}'s pin; refusing to merge",
                doc["host"],
                &w[..w.len().min(12)]
            ),
            (None, Some(_)) => {
                extra.inconclusive = true;
                extra.limitations.push(format!(
                    "Shard {i} ({}) could not check its weights against the pin \
                     (set INTELOS_WEIGHTS_ROOT on the worker).",
                    doc["host"].as_str().unwrap_or("?")
                ));
            }
            _ => {}
        }
        let rs: Vec<eval::ItemResult> = serde_json::from_value(doc["results"].clone())?;
        // A shard is complete only if it scored exactly its items.
        let mut want: Vec<&str> = ds
            .items
            .iter()
            .skip(i)
            .step_by(shards)
            .map(|it| it.id.as_str())
            .collect();
        let mut got: Vec<&str> = rs.iter().map(|r| r.id.as_str()).collect();
        want.sort_unstable();
        got.sort_unstable();
        if got != want {
            extra.inconclusive = true;
            extra.limitations.push(format!(
                "Shard {i} returned {} results for {} items, or for other items; not merged.",
                got.len(),
                want.len()
            ));
            shard_info.push(json!({"shard": i, "ok": false, "items": got.len()}));
            continue;
        }
        shard_info.push(json!({
            "shard": i, "ok": true, "host": doc["host"], "platform": doc["platform"],
            "build": doc["build"], "provider_url": doc["provider_url"],
            "items": rs.len(), "correct": rs.iter().filter(|r| r.correct).count(),
            "weights_sha256": doc["weights_sha256"], "seconds": doc["seconds"],
        }));
        results.extend(rs);
    }
    // Only a job that ended `succeeded`, finished and durably committed,
    // reported by a cmesh that exited 0, can back a conclusive result.
    if job_run.status != intelligenceos::evidence::Status::Pass {
        extra.inconclusive = true;
        extra.limitations.push(format!(
            "ComputeMesh job {job_id} ended with state {state:?} ({}), not a durable \"succeeded\" \
             with exit 0: {}.",
            exit_text,
            job_run.reasons.join("; ")
        ));
    }
    results.sort_by(|a, b| a.id.cmp(&b.id));
    if results.len() < ds.items.len() {
        extra.limitations.push(format!(
            "Merged {} of {} items.",
            results.len(),
            ds.items.len()
        ));
    }
    extra.detail = Some(json!({"execution": {
        "computemesh": {"job": job_id, "state": state, "finished": job.finished,
                        "durable": job.durable, "exit_code": exit,
                        "verdict": job_run.status.as_str(), "reasons": job_run.reasons,
                        "protocol_inconsistency": job_run.protocol_inconsistency,
                        "fetch": fetch,
                        "shards": shards,
                        "worker_bin": format!("{worker_bin:?}").to_lowercase()},
        "shards": shard_info,
    }}));
    let outcome = eval::summarize(t, m, p, &ds, results, extra)?;
    let mut ledger = ws.open_ledger()?;
    let mut record = outcome.record;
    record.detail["policy"] = policy_detail(&policy::check(
        &ledger,
        &ws.config,
        &policy::trusted_keys(&[])?,
    )?);
    let a = ledger.append(record)?;
    if a.duplicate {
        // Never report an older record as this run's result.
        bail!(
            "the ledger already holds an identical evaluation (#{}); nothing new was recorded",
            a.record.seq
        );
    }
    let r = &a.record;
    if as_json {
        println!("{}", serde_json::to_string_pretty(r)?);
    } else {
        println!("recorded #{}: {}", r.seq, r.record.title);
        for s in r.record.detail["execution"]["shards"]
            .as_array()
            .into_iter()
            .flatten()
        {
            println!(
                "  shard {} {}: {} items, {} correct ({})",
                s["shard"],
                s["host"].as_str().unwrap_or("-"),
                s["items"],
                s["correct"],
                s["provider_url"].as_str().unwrap_or("no results")
            );
        }
        for l in r.record.detail["limitations"]
            .as_array()
            .into_iter()
            .flatten()
            .skip(1)
        {
            println!("  note: {}", l.as_str().unwrap_or_default());
        }
    }
    Ok(r.record.status.exit_code())
}
