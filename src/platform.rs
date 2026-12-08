//! CLI commands for the platform: models, eval, route, serve, deploy, usage.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use intelligenceos::eval;
use intelligenceos::evidence::{sha256_hex, NewRecord, Status};
use intelligenceos::gateway::{self, Gateway, AUDIT_KIND};
use intelligenceos::ledger::Query;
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

pub fn deploy(ws: &Workspace, alias: &str, model: &str, task: Option<String>) -> Result<i32> {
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
    let previous = ev.deployments.get(alias);
    if previous.is_some_and(|p| p.model == model && p.task == task) {
        println!("{alias} already serves {model}");
        return Ok(0);
    }
    let a = ledger.append(deployment_record(
        alias,
        model,
        task.as_deref(),
        json!({"evaluation_seq": eval_seq, "policy": policy_detail(&pol),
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
