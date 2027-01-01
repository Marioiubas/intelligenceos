//! Control-plane operations shared by the CLI and the HTTP control API
//! (`intelos api`): reports that return data instead of printing it, and the
//! deployment changes with every safety check in one place.
//!
//! A deployment change is only recorded when the policy in force is the
//! approved one, the model has passing, fresh evidence for the task, and a
//! fine-tuned model has a passing training run that produced its pinned
//! weights. Everything else is a [`Outcome::Refused`] with the reason, and
//! nothing is written.
//!
//! Reading the evidence takes time, and another program may write meanwhile.
//! So the decision is checked again at the moment it is recorded
//! ([`record_decision`]): if newer evidence has arrived, it is made anew.

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::eval;
use crate::evidence::{sha256_hex, validate_name, NewRecord, Status};
use crate::gateway::{AUDIT_KIND, DECISION_KIND};
use crate::ledger::{Appended, Ledger, Query};
use crate::policy;
use crate::posture;
use crate::router::{self, Evidence, DEPLOYMENT_KIND};
use crate::workspace::Workspace;

pub fn posture_opts(ws: &Workspace) -> Result<posture::Options> {
    Ok(posture::Options {
        max_age: ws.config.max_age()?,
        ..Default::default()
    })
}

/// What a deployment change did.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Recorded {
        seq: i64,
        title: String,
        evaluation_seq: Option<i64>,
    },
    /// Nothing to do; the message says why.
    Unchanged(String),
    Refused(Refusal, String),
}

/// Why a change was refused, so an API can pick a status code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The request itself is malformed (bad alias name, alias clashes with a model).
    BadRequest,
    /// The alias does not exist.
    NotFound,
    /// A safety rule said no: policy, evidence or training lineage.
    Rule,
}

/// How often a decision is made before giving up on a ledger that keeps
/// changing meanwhile.
pub const ATTEMPTS: usize = 3;

pub const KEEPS_CHANGING: &str =
    "other programs kept writing new evidence while this was being checked; nothing was recorded, try again";

/// Record a deployment decided from the ledger as it was at `since`
/// ([`Ledger::newest_seq`], read before the evidence). `None`: an evaluation,
/// a deployment, a training run or a policy approval was recorded since, so
/// nothing was written and the decision must be made again.
pub fn record_decision(
    ledger: &mut Ledger,
    record: NewRecord,
    since: i64,
) -> Result<Option<Appended>> {
    let decided_from = [
        eval::KIND,
        DEPLOYMENT_KIND,
        crate::train::KIND,
        policy::KIND,
    ];
    Ok(ledger
        .append_unless_newer(record, since, &decided_from)?
        .ok())
}

/// NeuralSurgeon warnings a person accepts for one deployment decision.
#[derive(Debug, Clone, Default)]
pub struct Waiver {
    pub detectors: Vec<String>,
    pub reason: String,
    pub by: String,
}

pub fn deployment_record(alias: &str, model: &str, task: Option<&str>, extra: Value) -> NewRecord {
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

pub fn policy_detail(c: &policy::Check) -> Value {
    json!({"sha256": c.policy_sha256, "approved": c.approved, "approval_seq": c.approval_seq,
           "signed_by": c.signed_by})
}

/// Deployments change what production serves, so they need the policy in
/// force to be the approved one (signed, when $INTELOS_POLICY_KEYS is set).
pub fn approved_policy(ws: &Workspace, ledger: &Ledger) -> Result<policy::Check> {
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

/// The evidence that allows serving `model` on `task`, or why not.
pub fn check_deployable(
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

/// The weights on this machine must still be the pinned ones: the evaluation
/// checked them when it ran, and the file may have changed since. `Ok(None)`:
/// nothing to compare here (no pin, no file declared, or the file is on
/// another machine).
pub fn check_weights(ws: &Workspace, model: &str) -> Result<Option<String>> {
    let Some((w, pin)) = ws
        .config
        .model(model)
        .and_then(|m| m.weights.as_ref().zip(m.sha256.as_ref()))
    else {
        return Ok(None);
    };
    let path = ws.resolve(w);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let got = sha256_hex(&bytes);
    if !got.eq_ignore_ascii_case(pin) {
        bail!(
            "not deploying {model}: weights {} are {}…, pinned {}…",
            path.display(),
            &got[..12],
            &pin[..12.min(pin.len())]
        );
    }
    Ok(Some(got))
}

/// The full evaluation detail behind an [`Evidence`] entry, if it covers the
/// whole dataset.
pub fn full_eval(ledger: &Ledger, seq: i64) -> Result<Value> {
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

/// A fine-tuned model (one that declares `base`) may serve a task only if its
/// newest training run for that task produced exactly its pinned weights and
/// passed. A run that failed only on NeuralSurgeon *warnings* can be accepted
/// with a waiver naming each detector; errors, a failed command or missing
/// weights cannot. Returns what to record with the deployment.
pub fn lineage(
    ws: &Workspace,
    ledger: &Ledger,
    model: &str,
    task: &str,
    waiver: &Waiver,
) -> Result<Option<Value>> {
    use crate::train;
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

fn merge(mut base: Value, extra: &Value) -> Value {
    if let (Value::Object(b), Value::Object(x)) = (&mut base, extra) {
        for (k, v) in x {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

/// Point `alias` at `model`. `extra` is merged into the recorded detail (the
/// API adds `"via": "api"`).
pub fn deploy(
    ws: &Workspace,
    alias: &str,
    model: &str,
    task: Option<&str>,
    waiver: &Waiver,
    extra: &Value,
) -> Result<Outcome> {
    for _ in 0..ATTEMPTS {
        if let Some(o) = deploy_once(ws, alias, model, task, waiver, extra)? {
            return Ok(o);
        }
    }
    Ok(Outcome::Refused(Refusal::Rule, KEEPS_CHANGING.into()))
}

/// `None`: the evidence changed before the deployment could be recorded.
fn deploy_once(
    ws: &Workspace,
    alias: &str,
    model: &str,
    task: Option<&str>,
    waiver: &Waiver,
    extra: &Value,
) -> Result<Option<Outcome>> {
    let refused = |r: Refusal, m: String| Ok(Some(Outcome::Refused(r, m)));
    let rule = |e: anyhow::Error| refused(Refusal::Rule, format!("{e:#}"));
    if let Err(e) = validate_name("deployment alias", alias) {
        return refused(Refusal::BadRequest, format!("{e:#}"));
    }
    if ws.config.model(alias).is_some() {
        return refused(
            Refusal::BadRequest,
            format!("alias {alias:?} is also a model name; pick another"),
        );
    }
    let mut ledger = ws.open_ledger()?;
    let since = ledger.newest_seq()?;
    let pol = match approved_policy(ws, &ledger) {
        Ok(p) => p,
        Err(e) => return rule(e),
    };
    let ev = Evidence::load(&ledger, &posture_opts(ws)?)?;
    let eval_seq = match check_deployable(ws, &ev, model, task) {
        Ok(s) => s,
        Err(e) => return rule(e),
    };
    let training = match training(ws, &ledger, model, task, waiver) {
        Ok(t) => t,
        Err(e) => return rule(e),
    };
    let weights = match check_weights(ws, model) {
        Ok(w) => w,
        Err(e) => return rule(e),
    };
    let previous = ev.deployments.get(alias);
    if previous.is_some_and(|p| p.model == model && p.task.as_deref() == task) {
        return Ok(Some(Outcome::Unchanged(format!(
            "{alias} already serves {model}"
        ))));
    }
    let record = deployment_record(
        alias,
        model,
        task,
        merge(
            json!({"evaluation_seq": eval_seq, "policy": policy_detail(&pol), "training": training,
                   "weights_sha256": weights,
                   "previous": previous.map(|p| json!({"model": p.model, "seq": p.seq}))}),
            extra,
        ),
    );
    Ok(
        record_decision(&mut ledger, record, since)?.map(|a| Outcome::Recorded {
            seq: a.record.seq,
            title: a.record.record.title,
            evaluation_seq: eval_seq,
        }),
    )
}

/// [`lineage`] for a fine-tune, which needs a task; `None` for other models.
fn training(
    ws: &Workspace,
    ledger: &Ledger,
    model: &str,
    task: Option<&str>,
    waiver: &Waiver,
) -> Result<Option<Value>> {
    if ws.config.model(model).is_none_or(|m| m.base.is_none()) {
        return Ok(None);
    }
    let Some(t) = task else {
        bail!("{model} is a fine-tune; deploy it for the task it was trained on (--task)");
    };
    lineage(ws, ledger, model, t, waiver)
}

/// The waiver a person gave with an earlier deployment of this model, whose
/// recorded `training` this is, if the model's newest training run is still
/// the one it was given for. Going back repeats their decision; a later
/// training run needs a new one.
fn earlier_waiver(ledger: &Ledger, model: &str, task: &str, training: &Value) -> Result<Waiver> {
    let newest = ledger.query(&Query {
        source: Some(eval::SOURCE.into()),
        subject: Some(format!("{task}/{model}")),
        kind: Some(crate::train::KIND.into()),
        limit: Some(1),
        ..Default::default()
    })?;
    let same_run = newest
        .first()
        .is_some_and(|r| training["seq"].as_i64() == Some(r.seq));
    let waived = &training["waived"];
    if !same_run || !waived.is_object() {
        return Ok(Waiver::default());
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(Waiver {
        detectors: waived["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| text(&f["detector"]))
            .collect(),
        reason: text(&waived["reason"]),
        by: text(&waived["by"]),
    })
}

/// Point `alias` back at the model it served before its current one, if that
/// model may still serve the task. `undo` names the deployment the caller
/// wants to undo (its seq): if another one is in force by now, nothing is
/// rolled back. Without it, that is the one in force when this is called.
pub fn rollback(
    ws: &Workspace,
    alias: &str,
    mut undo: Option<i64>,
    extra: &Value,
) -> Result<Outcome> {
    for _ in 0..ATTEMPTS {
        if let Some(o) = rollback_once(ws, alias, &mut undo, extra)? {
            return Ok(o);
        }
    }
    Ok(Outcome::Refused(Refusal::Rule, KEEPS_CHANGING.into()))
}

/// `None`: the evidence changed before the rollback could be recorded. `undo`
/// then names the deployment this attempt was about, so that a repetition
/// never undoes another one.
fn rollback_once(
    ws: &Workspace,
    alias: &str,
    undo: &mut Option<i64>,
    extra: &Value,
) -> Result<Option<Outcome>> {
    let refused = |r: Refusal, m: String| Ok(Some(Outcome::Refused(r, m)));
    let mut ledger = ws.open_ledger()?;
    let since = ledger.newest_seq()?;
    let history = ledger.query(&Query {
        source: Some(eval::SOURCE.into()),
        subject: Some(alias.into()),
        kind: Some(DEPLOYMENT_KIND.into()),
        limit: Some(10_000),
        ..Default::default()
    })?;
    let Some(current) = history.first() else {
        return refused(Refusal::NotFound, format!("no deployment named {alias:?}"));
    };
    let cur_model = current.record.detail["model"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let undo = *undo.get_or_insert(current.seq);
    if undo != current.seq {
        return refused(
            Refusal::Rule,
            format!(
                "{alias} now serves {cur_model} (deployment #{}), not deployment #{undo}; nothing was rolled back",
                current.seq
            ),
        );
    }
    let Some(prev) = history
        .iter()
        .find(|r| r.record.detail["model"].as_str() != Some(cur_model.as_str()))
    else {
        return refused(
            Refusal::Rule,
            format!("{alias} has only ever served {cur_model}; nothing to roll back to"),
        );
    };
    let model = prev.record.detail["model"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let task = prev.record.detail["task"].as_str().map(str::to_string);
    let pol = match approved_policy(ws, &ledger) {
        Ok(p) => p,
        Err(e) => return refused(Refusal::Rule, format!("{e:#}")),
    };
    let ev = Evidence::load(&ledger, &posture_opts(ws)?)?;
    // The router would refuse to serve it anyway: say so now.
    let eval_seq = match check_deployable(ws, &ev, &model, task.as_deref()) {
        Ok(s) => s,
        Err(e) => return refused(Refusal::Rule, format!("{e:#}")),
    };
    // The router does not know about training runs, so this must be checked
    // here: the weights may have been replaced since that deployment.
    let earlier = history.iter().map(|r| &r.record.detail).find(|d| {
        d["model"] == prev.record.detail["model"]
            && d["task"] == prev.record.detail["task"]
            && d["training"].is_object()
    });
    let waiver = match (&task, earlier) {
        (Some(t), Some(d)) => earlier_waiver(&ledger, &model, t, &d["training"])?,
        _ => Waiver::default(),
    };
    let training = match training(ws, &ledger, &model, task.as_deref(), &waiver) {
        Ok(t) => t,
        Err(e) => {
            return refused(
                Refusal::Rule,
                format!("not rolling {alias} back to {model}: {e:#}"),
            )
        }
    };
    let weights = match check_weights(ws, &model) {
        Ok(w) => w,
        Err(e) => return refused(Refusal::Rule, format!("{e:#}")),
    };
    let record = deployment_record(
        alias,
        &model,
        task.as_deref(),
        merge(
            json!({"evaluation_seq": eval_seq, "policy": policy_detail(&pol), "training": training,
                   "rollback_of": current.seq, "weights_sha256": weights,
                   "previous": {"model": cur_model, "seq": current.seq}}),
            extra,
        ),
    );
    Ok(
        record_decision(&mut ledger, record, since)?.map(|a| Outcome::Recorded {
            seq: a.record.seq,
            title: format!(
                "{} (rollback from {cur_model}, #{})",
                a.record.record.title, current.seq
            ),
            evaluation_seq: eval_seq,
        }),
    )
}

/// Declared models with providers, locations and their evaluation per task.
/// With `hash`, each weights file is hashed and compared with its pin; the
/// second value is true if any pin does not match.
pub fn models_report(ws: &Workspace, hash: bool) -> Result<(Vec<Value>, bool)> {
    let cfg = &ws.config;
    let ev = Evidence::load(&ws.open_ledger()?, &posture_opts(ws)?)?;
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
    Ok((out, mismatch))
}

/// Current deployments and recent history.
pub fn deployments_report(ledger: &Ledger) -> Result<Value> {
    let current = router::load_deployments(ledger)?;
    let history = ledger.query(&Query {
        source: Some(eval::SOURCE.into()),
        kind: Some(DEPLOYMENT_KIND.into()),
        limit: Some(200),
        ..Default::default()
    })?;
    Ok(json!({"current": current, "history": history}))
}

#[derive(Default)]
struct Day {
    requests: u64,
    routed: u64,
    refused: u64,
    owned: u64,
    usd: f64,
}

/// What the gateway served since `cutoff` (all time if none): totals by
/// decision, location, class and model, the owned share, cost, and the same
/// per UTC day in `by_day`.
pub fn usage_report(ledger: &Ledger, cutoff: Option<SystemTime>) -> Result<Value> {
    let of_kind = |kind: &str| {
        ledger.query(&Query {
            source: Some(eval::SOURCE.into()),
            kind: Some(kind.into()),
            limit: Some(1_000_000),
            ..Default::default()
        })
    };
    // A routed request has a decision, written before it was sent, and then an
    // outcome of the same request_id. The outcome counts; the decision counts
    // only when there is none. Decisions are read first: an outcome written
    // meanwhile is then found.
    let decisions = of_kind(DECISION_KIND)?;
    let mut rows = of_kind(AUDIT_KIND)?;
    let finished: BTreeSet<String> = rows
        .iter()
        .filter_map(|r| r.record.detail["request_id"].as_str())
        .map(str::to_string)
        .collect();
    rows.extend(decisions.into_iter().filter(|r| {
        let id = r.record.detail["request_id"].as_str();
        !id.is_some_and(|id| finished.contains(id))
    }));
    let mut without_outcome = 0u64;
    let mut total = 0u64;
    let mut by_decision: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_location: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_class: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_model: BTreeMap<String, u64> = BTreeMap::new();
    let mut days: BTreeMap<String, Day> = BTreeMap::new();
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
        let decision = if r.record.kind == DECISION_KIND {
            without_outcome += 1;
            "outcome_unknown".to_string()
        } else {
            s("decision")
        };
        *by_decision.entry(decision).or_default() += 1;
        *by_class.entry(s("data_class")).or_default() += 1;
        // recorded_at is RFC 3339 in UTC, so its first ten characters are the day.
        let day = days
            .entry(r.recorded_at.get(..10).unwrap_or("unknown").to_string())
            .or_default();
        day.requests += 1;
        if d["decision"] == "routed" {
            day.routed += 1;
            *by_location.entry(s("location")).or_default() += 1;
            *by_model.entry(s("model")).or_default() += 1;
            if d["location"] == "owned" {
                day.owned += 1;
            }
            match d["usd"].as_f64() {
                Some(x) => {
                    usd += x;
                    day.usd += x;
                }
                None => usd_unknown += 1,
            }
        } else if d["decision"] == "refused" {
            day.refused += 1;
        }
    }
    let routed: u64 = by_location.values().sum();
    let owned = by_location.get("owned").copied().unwrap_or(0);
    let by_day: Vec<Value> = days
        .into_iter()
        .map(|(day, x)| {
            json!({"day": day, "requests": x.requests, "routed": x.routed,
                   "refused": x.refused, "owned": x.owned, "usd": x.usd})
        })
        .collect();
    Ok(json!({
        "requests": total, "without_outcome": without_outcome, "by_decision": by_decision, "by_location": by_location,
        "by_class": by_class, "by_model": by_model,
        "owned_share": if routed > 0 { Some(owned as f64 / routed as f64) } else { None },
        "usd": usd, "usd_unknown_requests": usd_unknown,
        "by_day": by_day,
    }))
}
