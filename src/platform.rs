//! CLI commands for the platform: models, eval, route, serve, deploy, usage.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use intelligenceos::eval;
use intelligenceos::evidence::{sha256_hex, NewRecord, Status};
use intelligenceos::gateway::{self, Gateway, AUDIT_KIND};
use intelligenceos::ledger::{Ledger, Query};
use intelligenceos::policy;
use intelligenceos::posture;
use intelligenceos::provider::Clients;
use intelligenceos::router::{self, Evidence, DEPLOYMENT_KIND};
use intelligenceos::workspace::{parse_duration, Workspace};

fn posture_opts(ws: &Workspace) -> Result<posture::Options> {
    Ok(posture::Options {
        max_age: ws.config.max_age()?,
        ..Default::default()
    })
}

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

pub fn models(ws: &Workspace, hash: bool, as_json: bool) -> Result<i32> {
    let cfg = &ws.config;
    let ev = evidence(ws)?;
    let mut out = Vec::new();
    let mut mismatch = false;
    for m in &cfg.models {
        let p = cfg.provider(&m.provider).expect("validated");
        let weights = m.weights.as_ref().map(|w| ws.resolve(w));
        let digest = if hash {
            match &weights {
                Some(w) => Some(sha256_hex(
                    &std::fs::read(w).with_context(|| format!("reading {}", w.display()))?,
                )),
                None => None,
            }
        } else {
            None
        };
        let weights_ok = match (&digest, &m.sha256) {
            (Some(d), Some(pin)) => Some(d.eq_ignore_ascii_case(pin)),
            _ => None,
        };
        mismatch |= weights_ok == Some(false);
        let evals: Vec<Value> = cfg
            .tasks
            .iter()
            .map(|t| {
                let e = ev.evals.get(&(t.name.clone(), m.name.clone()));
                json!({"task": t.name, "status": e.map(|e| e.status), "seq": e.map(|e| e.seq),
                       "score": e.and_then(|e| e.score), "stale": e.and_then(|e| e.stale.clone())})
            })
            .collect();
        out.push(json!({
            "name": m.name, "provider": p.name, "location": p.location, "upstream": m.upstream(),
            "license": m.license, "weights": weights.map(|w| w.display().to_string()),
            "sha256": m.sha256, "weights_sha256": digest, "weights_match": weights_ok,
            "evaluations": evals,
        }));
    }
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

pub fn eval(
    ws: &Workspace,
    task: &str,
    model: &str,
    concurrency: usize,
    limit: Option<usize>,
    as_json: bool,
) -> Result<i32> {
    let cfg = &ws.config;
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
            _ => println!("  inconclusive: too few samples, or the interval straddles min_score"),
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

fn deployment_record(alias: &str, model: &str, task: Option<&str>, extra: Value) -> NewRecord {
    let now = humantime::format_rfc3339_nanos(SystemTime::now()).to_string();
    let mut detail = json!({"model": model, "task": task, "at": now});
    if let (Value::Object(d), Value::Object(x)) = (&mut detail, extra) {
        d.extend(x);
    }
    NewRecord {
        source: eval::SOURCE.into(),
        subject: alias.into(),
        kind: DEPLOYMENT_KIND.into(),
        status: Status::Info,
        title: format!(
            "deploy {alias} → {model}{}",
            task.map(|t| format!(" for {t}")).unwrap_or_default()
        ),
        payload_sha256: sha256_hex(format!("{alias}\0{model}\0{now}").as_bytes()),
        detail,
    }
}

/// The evidence that allows serving `model` on `task`, or why not.
fn check_deployable(
    ws: &Workspace,
    ev: &Evidence,
    model: &str,
    task: Option<&str>,
) -> Result<Option<i64>> {
    let cfg = &ws.config;
    if cfg.model(model).is_none() {
        bail!("unknown model {model:?}");
    }
    let Some(task) = task else {
        if cfg.policy.require_evaluation {
            bail!("deployments need --task: the policy requires evaluated models");
        }
        return Ok(None);
    };
    if cfg.task(task).is_none() {
        bail!("unknown task {task:?}");
    }
    // Ask the router, with the most permissive class, whether the evidence
    // alone allows this model: data-class checks happen per request.
    let open_class = cfg
        .policy
        .classes
        .iter()
        .max_by_key(|(_, locs)| locs.len())
        .map(|(c, _)| c.clone());
    let d = router::route(
        cfg,
        ev,
        &router::Request {
            model: Some(model.to_string()),
            task: Some(task.to_string()),
            data_class: open_class,
        },
    )
    .map_err(|e| anyhow::anyhow!(e.0))?;
    let c = &d.candidates[0];
    let evidence_reasons: Vec<&String> = c
        .reasons
        .iter()
        .filter(|r| !r.starts_with("data class"))
        .collect();
    if !evidence_reasons.is_empty() {
        bail!(
            "not deploying {model} for {task}: {}",
            evidence_reasons
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    Ok(c.evaluation.as_ref().map(|e| e.seq))
}

pub fn deploy(
    ws: &Workspace,
    alias: &str,
    model: &str,
    task: Option<String>,
    waiver: &Waiver,
) -> Result<i32> {
    intelligenceos::evidence::validate_name("deployment alias", alias)?;
    if ws.config.model(alias).is_some() {
        bail!("alias {alias:?} is also a model name; pick another");
    }
    let mut ledger = ws.open_ledger()?;
    let pol = match approved_policy(ws, &ledger) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("refused: {e:#}");
            return Ok(1);
        }
    };
    let ev = Evidence::load(&ledger, &posture_opts(ws)?)?;
    let eval_seq = match check_deployable(ws, &ev, model, task.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("refused: {e:#}");
            return Ok(1);
        }
    };
    let training = if ws.config.model(model).is_some_and(|m| m.base.is_some()) {
        let Some(t) = task.as_deref() else {
            eprintln!("refused: {model} is a fine-tune; deploy it for the task it was trained on (--task)");
            return Ok(1);
        };
        match lineage(ws, &ledger, model, t, waiver) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("refused: {e:#}");
                return Ok(1);
            }
        }
    } else {
        None
    };
    let previous = ev.deployments.get(alias);
    if previous.is_some_and(|p| p.model == model && p.task == task) {
        println!("{alias} already serves {model}");
        return Ok(0);
    }
    let a = ledger.append(deployment_record(
        alias,
        model,
        task.as_deref(),
        json!({"evaluation_seq": eval_seq, "policy": policy_detail(&pol), "training": training,
               "previous": previous.map(|p| json!({"model": p.model, "seq": p.seq}))}),
    ))?;
    println!(
        "recorded #{}: {}{}",
        a.record.seq,
        a.record.record.title,
        eval_seq
            .map(|s| format!(" (evidence #{s})"))
            .unwrap_or_default()
    );
    Ok(0)
}

pub fn rollback(ws: &Workspace, alias: &str) -> Result<i32> {
    let mut ledger = ws.open_ledger()?;
    let history = ledger.query(&Query {
        source: Some(eval::SOURCE.into()),
        subject: Some(alias.into()),
        kind: Some(DEPLOYMENT_KIND.into()),
        limit: Some(10_000),
        ..Default::default()
    })?;
    let Some(current) = history.first() else {
        bail!("no deployment named {alias:?}");
    };
    let cur_model = current.record.detail["model"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let Some(prev) = history
        .iter()
        .find(|r| r.record.detail["model"].as_str() != Some(cur_model.as_str()))
    else {
        bail!("{alias} has only ever served {cur_model}; nothing to roll back to");
    };
    let model = prev.record.detail["model"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let task = prev.record.detail["task"].as_str().map(str::to_string);
    let pol = match approved_policy(ws, &ledger) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("refused: {e:#}");
            return Ok(1);
        }
    };
    let ev = Evidence::load(&ledger, &posture_opts(ws)?)?;
    // The router would refuse to serve it anyway: say so now.
    let eval_seq = match check_deployable(ws, &ev, &model, task.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("refused: {e:#}");
            return Ok(1);
        }
    };
    let a = ledger.append(deployment_record(
        alias,
        &model,
        task.as_deref(),
        json!({"evaluation_seq": eval_seq, "policy": policy_detail(&pol), "rollback_of": current.seq, "previous": {"model": cur_model, "seq": current.seq}}),
    ))?;
    println!(
        "recorded #{}: {} (rollback from {cur_model}, #{})",
        a.record.seq, a.record.record.title, current.seq
    );
    Ok(0)
}

pub fn deployments(ws: &Workspace, as_json: bool) -> Result<i32> {
    let ledger = ws.open_ledger()?;
    let current = router::load_deployments(&ledger)?;
    let history = ledger.query(&Query {
        source: Some(eval::SOURCE.into()),
        kind: Some(DEPLOYMENT_KIND.into()),
        limit: Some(200),
        ..Default::default()
    })?;
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"current": current, "history": history}))?
        );
        return Ok(0);
    }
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
            println!("  #{:<5} {}  {}", r.seq, r.recorded_at, r.record.title);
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
    let rows = ws.open_ledger()?.query(&Query {
        source: Some(eval::SOURCE.into()),
        kind: Some(AUDIT_KIND.into()),
        limit: Some(1_000_000),
        ..Default::default()
    })?;
    let mut total = 0u64;
    let mut by_decision: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_location: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_class: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_model: BTreeMap<String, u64> = BTreeMap::new();
    let mut usd = 0.0;
    let mut usd_unknown = 0u64;
    for r in &rows {
        if let Some(c) = cutoff {
            if humantime::parse_rfc3339(&r.recorded_at).is_ok_and(|t| t < c) {
                continue;
            }
        }
        let d = &r.record.detail;
        total += 1;
        let s = |k: &str| d[k].as_str().unwrap_or("-").to_string();
        *by_decision.entry(s("decision")).or_default() += 1;
        *by_class.entry(s("data_class")).or_default() += 1;
        if d["decision"] == "routed" {
            *by_location.entry(s("location")).or_default() += 1;
            *by_model.entry(s("model")).or_default() += 1;
            match d["usd"].as_f64() {
                Some(x) => usd += x,
                None => usd_unknown += 1,
            }
        }
    }
    let routed: u64 = by_location.values().sum();
    let owned = by_location.get("owned").copied().unwrap_or(0);
    let report = json!({
        "requests": total, "by_decision": by_decision, "by_location": by_location,
        "by_class": by_class, "by_model": by_model,
        "owned_share": if routed > 0 { Some(owned as f64 / routed as f64) } else { None },
        "usd": usd, "usd_unknown_requests": usd_unknown,
    });
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(0);
    }
    println!(
        "{total} request(s){}",
        since
            .map(|s| format!(" in the last {s}"))
            .unwrap_or_default()
    );
    let line = |name: &str, m: &BTreeMap<String, u64>| {
        let parts: Vec<String> = m.iter().map(|(k, v)| format!("{k} {v}")).collect();
        println!(
            "  {name:<10} {}",
            if parts.is_empty() {
                "-".into()
            } else {
                parts.join(" · ")
            }
        );
    };
    line("decision", &by_decision);
    line("location", &by_location);
    line("class", &by_class);
    line("model", &by_model);
    if routed > 0 {
        println!(
            "  owned      {:.1}% of routed requests ran on owned hardware",
            100.0 * owned as f64 / routed as f64
        );
    }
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

fn policy_detail(c: &policy::Check) -> Value {
    json!({"sha256": c.policy_sha256, "approved": c.approved, "approval_seq": c.approval_seq,
           "signed_by": c.signed_by})
}

/// Deployments change what production serves, so they need the policy in
/// force to be the approved one (signed, when $INTELOS_POLICY_KEYS is set).
fn approved_policy(
    ws: &Workspace,
    ledger: &intelligenceos::ledger::Ledger,
) -> Result<policy::Check> {
    let c = policy::check(ledger, &ws.config, &policy::trusted_keys(&[])?)?;
    if !c.approved {
        bail!(
            "policy {}… is not approved: {}",
            &c.policy_sha256[..12],
            c.reason.as_deref().unwrap_or("")
        );
    }
    Ok(c)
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
            let a = ledger.append(rec)?;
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

/// The full evaluation detail behind an [`Evidence`] entry, if it covers the
/// whole dataset.
fn full_eval(ledger: &intelligenceos::ledger::Ledger, seq: i64) -> Result<Value> {
    let d = ledger
        .get(seq)?
        .with_context(|| format!("record #{seq} missing"))?
        .record
        .detail;
    if d.pointer("/result/n") != d.pointer("/dataset/n") {
        bail!("evaluation #{seq} covered only part of the dataset (--limit); re-run it in full");
    }
    Ok(d)
}

/// NeuralSurgeon warnings a person accepts for one deployment decision.
#[derive(Debug, Clone, Default)]
pub struct Waiver {
    pub detectors: Vec<String>,
    pub reason: String,
    pub by: String,
}

/// A fine-tuned model (one that declares `base`) may serve a task only if its
/// newest training run for that task produced exactly its pinned weights and
/// passed. A run that failed only on NeuralSurgeon *warnings* can be accepted
/// with a waiver naming each detector; errors, a failed command or missing
/// weights cannot. Returns what to record with the deployment.
fn lineage(
    ws: &Workspace,
    ledger: &Ledger,
    model: &str,
    task: &str,
    waiver: &Waiver,
) -> Result<Option<Value>> {
    use intelligenceos::train;
    let spec = ws.config.model(model).context("unknown model")?;
    let Some(base) = &spec.base else {
        if !waiver.detectors.is_empty() {
            bail!("--waive applies only to fine-tuned models (with `base`)");
        }
        return Ok(None);
    };
    let run = ledger
        .query(&Query {
            source: Some(eval::SOURCE.into()),
            subject: Some(format!("{task}/{model}")),
            kind: Some(train::KIND.into()),
            limit: Some(1),
            ..Default::default()
        })?
        .into_iter()
        .next()
        .with_context(|| {
            format!("{model} declares base {base:?} but has no training run for {task}")
        })?;
    let d = &run.record.detail;
    if d["weights_sha256"].as_str() != spec.sha256.as_deref() {
        bail!(
            "training run #{} produced different weights than {model}'s pinned sha256",
            run.seq
        );
    }
    let mut waived = Vec::new();
    if run.record.status != Status::Pass {
        let why = format!(
            "training run #{} is {}: {}",
            run.seq,
            run.record.status.as_str(),
            run.record.title
        );
        if waiver.detectors.is_empty() {
            bail!("{why}");
        }
        // Only NeuralSurgeon warnings on an otherwise good run can be waived.
        let ok_run = d["exit_code"].as_i64() == Some(0)
            && d["problems"].as_array().is_some_and(|p| p.is_empty());
        if !ok_run {
            bail!(
                "{why}; only NeuralSurgeon warnings can be waived, and this run has other problems"
            );
        }
        let ns_seq = d.pointer("/neuralsurgeon/seq").and_then(Value::as_i64);
        let ns = match ns_seq {
            Some(seq) => ledger.get(seq)?,
            None => None,
        }
        .with_context(|| format!("{why}; no NeuralSurgeon record to waive findings of"))?;
        let nd = &ns.record.detail;
        if nd["run_status"].as_str() != Some("ok")
            || nd["findings_omitted"].as_i64().unwrap_or(0) > 0
        {
            bail!(
                "{why}; the NeuralSurgeon run #{} did not complete cleanly",
                ns.seq
            );
        }
        for f in nd["findings"].as_array().into_iter().flatten() {
            let det = f["detector"].as_str().unwrap_or("?");
            match f["severity"].as_str() {
                Some("warning") if waiver.detectors.iter().any(|w| w == det) => {
                    waived.push(json!({"detector": det, "title": f["title"], "id": f["id"]}));
                }
                Some("warning") => bail!("{why}; warning {det:?} is not waived"),
                Some("error") | Some("critical") => {
                    bail!("{why}; {det:?} is an error, which cannot be waived")
                }
                _ => {}
            }
        }
        if waived.is_empty() {
            bail!("{why}; none of its findings match --waive");
        }
        eprintln!(
            "waived on training run #{}: {} ({} — {})",
            run.seq,
            waived
                .iter()
                .map(|w| w["title"].as_str().unwrap_or("?"))
                .collect::<Vec<_>>()
                .join("; "),
            waiver.by,
            waiver.reason
        );
    } else if !waiver.detectors.is_empty() {
        bail!(
            "training run #{} passed; there is nothing to waive",
            run.seq
        );
    }
    Ok(Some(json!({
        "seq": run.seq,
        "status": run.record.status,
        "weights_sha256": d["weights_sha256"],
        "waived": if waived.is_empty() { Value::Null } else {
            json!({"findings": waived, "reason": waiver.reason, "by": waiver.by})
        },
    })))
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
    use intelligenceos::train;
    use std::collections::BTreeSet;

    let mut ledger = ws.open_ledger()?;
    let refuse = |msg: String| -> Result<i32> {
        eprintln!("refused: {msg}");
        Ok(1)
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
        return Ok(0);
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
    let training = match lineage(ws, &ledger, candidate, task, waiver) {
        Ok(l) => l,
        Err(e) => return refuse(format!("{e:#}")),
    };
    let t = ws.config.task(task).expect("checked");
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
    if as_json {
        println!("{}", serde_json::to_string_pretty(&cmp)?);
    }
    if !cmp.better {
        eprintln!("{summary}");
        return refuse(format!(
            "{candidate} is not significantly better than {incumbent} (needs more wins than losses and p < {alpha})"
        ));
    }
    let a = ledger.append(deployment_record(
        alias,
        candidate,
        Some(task),
        json!({"evaluation_seq": cand_seq, "policy": policy_detail(&pol),
               "previous": {"model": incumbent, "seq": current.seq},
               "training": training,
               "promotion": {"incumbent_evaluation_seq": inc_eval.seq, "comparison": cmp}}),
    ))?;
    if !as_json {
        println!("{summary}");
        println!(
            "recorded #{}: {} (promoted)",
            a.record.seq, a.record.record.title
        );
    }
    Ok(0)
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
    let job: Value = serde_json::from_slice(&out.stdout).with_context(|| {
        format!(
            "{cmesh} submit --json printed no job (ComputeMesh with --json support is needed): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })?;
    let job_id = job["id"]
        .as_u64()
        .context("cmesh did not report a job id")?;
    let state = job["state"].as_str().unwrap_or("unknown").to_string();
    let f = std::process::Command::new(&cmesh)
        .args(["fetch", &job_id.to_string(), "--force", "--out"])
        .arg(&fetch_dir)
        .stdout(std::process::Stdio::null())
        .status()?;
    if !f.success() {
        eprintln!("warning: cmesh fetch failed; missing shards make the evaluation inconclusive");
    }

    let mut results = Vec::new();
    let mut shard_info = Vec::new();
    let mut extra = eval::Summary::default();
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
        if my_build["dirty"] == true {
            extra.limitations.push(
                "intelos was built from a source tree with uncommitted changes; the commit does not fully identify the code.".into(),
            );
        }
        match (doc["weights_sha256"].as_str(), &m.sha256) {
            (Some(w), Some(pin)) if !w.eq_ignore_ascii_case(pin) => bail!(
                "shard {i} on {} has different weights ({}…) than {model}'s pin; refusing to merge",
                doc["host"],
                &w[..12]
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
        shard_info.push(json!({
            "shard": i, "ok": true, "host": doc["host"], "platform": doc["platform"],
            "build": doc["build"], "provider_url": doc["provider_url"],
            "items": rs.len(), "correct": rs.iter().filter(|r| r.correct).count(),
            "weights_sha256": doc["weights_sha256"], "seconds": doc["seconds"],
        }));
        results.extend(rs);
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
        "computemesh": {"job": job_id, "state": state, "shards": shards,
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
