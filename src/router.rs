//! The intelligence router: chooses the model and execution location for a
//! request, or refuses it.
//!
//! Hard constraints, never traded against cost or quality:
//! 1. **Data policy.** The request's data class must allow the provider's
//!    location (`[policy.classes]`). A restricted request can never reach an
//!    external API, however cheap or good it is.
//! 2. **Evidence.** For a request that names a task (and `require_evaluation`),
//!    the model's latest `model_evaluation` for that task must effectively
//!    pass: not failed, not inconclusive, not stale, and for the same pinned
//!    weights.
//!
//! Among eligible models the router prefers by cost, quality or latency
//! (`[policy] prefer`), using the evaluation's measured numbers. No eligible
//! model means the request is refused (fail closed).

use std::collections::BTreeMap;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::evidence::Status;
use crate::ledger::{Ledger, Query};
use crate::posture;
use crate::spec::{Location, Prefer};
use crate::workspace::Config;

pub const DEPLOYMENT_KIND: &str = "deployment";

/// What the ledger says about one model on one task.
#[derive(Debug, Clone, Serialize)]
pub struct EvalSummary {
    pub seq: i64,
    pub source: String,
    pub status: Status,
    pub stale: Option<String>,
    pub score: Option<f64>,
    pub ci_low: Option<f64>,
    pub usd_per_request: Option<f64>,
    pub p50_latency_ms: Option<f64>,
    pub model_sha256: Option<String>,
    /// The dataset it measured on.
    pub dataset_sha256: Option<String>,
    /// What the task's definition was then (`eval::recorded_definition`).
    #[serde(skip)]
    pub definition: Value,
    /// Set when it measured only a part of its dataset ("60 of 200 items").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Deployment {
    pub alias: String,
    pub model: String,
    pub task: Option<String>,
    pub seq: i64,
    pub recorded_at: String,
}

/// Evidence the router needs, read from the ledger. Cheap to clone; the
/// gateway refreshes it periodically.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Evidence {
    /// (task, model) → newest evaluation.
    pub evals: BTreeMap<(String, String), EvalSummary>,
    /// alias → current deployment.
    pub deployments: BTreeMap<String, Deployment>,
}

impl Evidence {
    pub fn load(ledger: &Ledger, opts: &posture::Options) -> Result<Self> {
        let p = posture::compute(ledger, opts)?;
        let mut evals: BTreeMap<(String, String), EvalSummary> = BTreeMap::new();
        for e in p.entries.iter().filter(|e| e.kind == crate::eval::KIND) {
            let Some((task, model)) = e.subject.split_once('/') else {
                continue;
            };
            let detail = ledger
                .get(e.seq)?
                .map(|r| r.record.detail)
                .unwrap_or_default();
            let f = |ptr: &str| detail.pointer(ptr).and_then(Value::as_f64);
            let s = EvalSummary {
                seq: e.seq,
                source: e.source.clone(),
                // What counts, not what was recorded: a contract error
                // never lets an evaluation pass a routing or deploy gate.
                status: e.counted(),
                stale: e.stale.clone(),
                score: f("/result/score"),
                ci_low: f("/result/ci/low"),
                usd_per_request: f("/cost/usd_per_request"),
                p50_latency_ms: f("/cost/p50_latency_ms"),
                model_sha256: detail
                    .pointer("/model/sha256")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                dataset_sha256: detail
                    .pointer("/dataset/sha256")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                definition: crate::eval::recorded_definition(&detail),
                partial: f("/result/n")
                    .zip(f("/dataset/n"))
                    .filter(|(n, of)| n < of)
                    .map(|(n, of)| format!("{n} of {of} items")),
            };
            // Several sources may evaluate the same pair; the newest wins.
            let key = (task.to_string(), model.to_string());
            match evals.get(&key) {
                Some(old) if old.seq > s.seq => {}
                _ => {
                    evals.insert(key, s);
                }
            }
        }
        Ok(Self {
            evals,
            deployments: load_deployments(ledger)?,
        })
    }
}

/// Why `e` is not an evaluation of the weights pinned now, if it is not.
/// Without a pin there is nothing to compare.
pub fn other_weights(pinned: Option<&str>, e: &EvalSummary) -> Option<String> {
    let pinned = pinned?;
    let Some(evaluated) = &e.model_sha256 else {
        return Some(format!(
            "evaluation #{} does not record which weights it measured",
            e.seq
        ));
    };
    let short = |s: &str| s.get(..12).unwrap_or(s).to_string();
    (!pinned.eq_ignore_ascii_case(evaluated)).then(|| {
        format!(
            "evaluation #{} was of different weights ({}…), pinned {}…",
            e.seq,
            short(evaluated),
            short(pinned)
        )
    })
}

pub fn load_deployments(ledger: &Ledger) -> Result<BTreeMap<String, Deployment>> {
    let mut out = BTreeMap::new();
    // Newest first: the first record seen per alias is the current one.
    for r in ledger.query(&Query {
        source: Some(crate::eval::SOURCE.into()),
        kind: Some(DEPLOYMENT_KIND.into()),
        limit: Some(100_000),
        ..Default::default()
    })? {
        let alias = r.record.subject.clone();
        if out.contains_key(&alias) {
            continue;
        }
        let Some(model) = r.record.detail.get("model").and_then(Value::as_str) else {
            continue;
        };
        out.insert(
            alias.clone(),
            Deployment {
                alias,
                model: model.to_string(),
                task: r
                    .record
                    .detail
                    .get("task")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                seq: r.seq,
                recorded_at: r.recorded_at,
            },
        );
    }
    Ok(out)
}

#[derive(Debug, Clone, Default)]
pub struct Request {
    /// `auto`/empty, a model name, or a deployment alias.
    pub model: Option<String>,
    pub task: Option<String>,
    pub data_class: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub model: String,
    pub provider: String,
    pub location: Location,
    pub eligible: bool,
    /// Why it is not eligible (empty when eligible).
    pub reasons: Vec<String>,
    pub evaluation: Option<EvalSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Decision {
    pub task: Option<String>,
    pub data_class: String,
    pub allowed_locations: Vec<Location>,
    /// Set when the request named a deployment alias.
    pub deployment: Option<Deployment>,
    pub selected: Option<String>,
    pub prefer: Prefer,
    pub candidates: Vec<Candidate>,
    /// Why nothing was selected.
    pub refusal: Option<String>,
}

/// A request that cannot even be considered (unknown class, task or model).
#[derive(Debug)]
pub struct BadRequest(pub String);

pub fn route(cfg: &Config, ev: &Evidence, req: &Request) -> Result<Decision, BadRequest> {
    let policy = &cfg.policy;
    let data_class = req
        .data_class
        .clone()
        .unwrap_or_else(|| policy.default_class.clone());
    let Some(allowed) = policy.classes.get(&data_class) else {
        return Err(BadRequest(format!(
            "unknown data class {data_class:?} (known: {})",
            policy
                .classes
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };

    let requested = req
        .model
        .as_deref()
        .filter(|m| !m.is_empty() && *m != "auto");
    let deployment = requested.and_then(|m| ev.deployments.get(m)).cloned();
    let task = req
        .task
        .clone()
        .or_else(|| deployment.as_ref().and_then(|d| d.task.clone()));
    if let Some(t) = &task {
        if cfg.task(t).is_none() {
            return Err(BadRequest(format!("unknown task {t:?}")));
        }
    }

    let names: Vec<String> = match (&deployment, requested) {
        (Some(d), _) => vec![d.model.clone()],
        (None, Some(m)) => {
            if cfg.model(m).is_none() {
                return Err(BadRequest(format!("unknown model or deployment {m:?}")));
            }
            vec![m.to_string()]
        }
        (None, None) => cfg.models.iter().map(|m| m.name.clone()).collect(),
    };

    let mut candidates = Vec::new();
    for name in names {
        let Some(m) = cfg.model(&name) else {
            // A deployment can outlive its model's config entry.
            candidates.push(Candidate {
                model: name.clone(),
                provider: String::new(),
                location: Location::External,
                eligible: false,
                reasons: vec!["model is no longer declared in intelos.toml".into()],
                evaluation: None,
            });
            continue;
        };
        let p = cfg.provider(&m.provider).expect("validated reference");
        let mut reasons = Vec::new();
        if !allowed.contains(&p.location) {
            reasons.push(format!(
                "data class {data_class} is not allowed at {} locations",
                p.location.as_str()
            ));
        }
        let evaluation = task
            .as_ref()
            .and_then(|t| ev.evals.get(&(t.clone(), name.clone())))
            .cloned();
        match (&task, &evaluation) {
            (None, _) => {
                if !policy.allow_untasked {
                    reasons.push("policy requires every request to name a task".into());
                }
            }
            (Some(t), None) if policy.require_evaluation => {
                reasons.push(format!("no evaluation of {name} on task {t}"));
            }
            (Some(t), Some(e)) if policy.require_evaluation => {
                if e.status != Status::Pass {
                    reasons.push(match &e.stale {
                        Some(why) => format!("evaluation #{} is stale: {why}", e.seq),
                        None => format!("evaluation #{} is {}", e.seq, e.status.as_str()),
                    });
                }
                // The verdict holds for the task as it was defined then. A
                // changed bar, metric, prompt or dataset needs a new evaluation.
                if let Some(spec) = cfg.task(t) {
                    let changed = crate::eval::definition_changes(spec, &e.definition);
                    if !changed.is_empty() {
                        reasons.push(format!(
                            "evaluation #{} was made under another definition of task {t} (changed: {})",
                            e.seq,
                            changed.join(", ")
                        ));
                    }
                    if let (Some(pinned), Some(measured)) =
                        (&spec.dataset_sha256, &e.dataset_sha256)
                    {
                        if !pinned.eq_ignore_ascii_case(measured) {
                            reasons.push(format!(
                                "evaluation #{} measured another dataset ({}…), task {t} pins {}…",
                                e.seq,
                                &measured[..12.min(measured.len())],
                                &pinned[..12.min(pinned.len())]
                            ));
                        }
                    }
                }
                reasons.extend(other_weights(m.sha256.as_deref(), e));
                if let Some(part) = &e.partial {
                    reasons.push(format!(
                        "evaluation #{} measured only {part}; run it in full",
                        e.seq
                    ));
                }
            }
            _ => {}
        }
        candidates.push(Candidate {
            model: name,
            provider: p.name.clone(),
            location: p.location,
            eligible: reasons.is_empty(),
            reasons,
            evaluation,
        });
    }

    let key = |c: &Candidate| -> (f64, f64) {
        let e = c.evaluation.as_ref();
        let cost = e.and_then(|e| e.usd_per_request).unwrap_or(f64::INFINITY);
        let quality = -e.and_then(|e| e.ci_low.or(e.score)).unwrap_or(0.0);
        let latency = e.and_then(|e| e.p50_latency_ms).unwrap_or(f64::INFINITY);
        match policy.prefer {
            Prefer::Cost => (cost, quality),
            Prefer::Quality => (quality, cost),
            Prefer::Latency => (latency, cost),
        }
    };
    let selected = candidates
        .iter()
        .filter(|c| c.eligible)
        .min_by(|a, b| {
            key(a)
                .partial_cmp(&key(b))
                .unwrap_or(std::cmp::Ordering::Equal)
                // Stable, explainable tie-break: owned before external, then name.
                .then(a.location.cmp(&b.location))
                .then(a.model.cmp(&b.model))
        })
        .map(|c| c.model.clone());
    let refusal = selected.is_none().then(|| {
        if candidates.is_empty() {
            "no models are declared".to_string()
        } else {
            format!(
                "no eligible model for data class {data_class}{}: {}",
                task.as_deref()
                    .map(|t| format!(" and task {t}"))
                    .unwrap_or_default(),
                candidates
                    .iter()
                    .map(|c| format!("{} ({})", c.model, c.reasons.join("; ")))
                    .collect::<Vec<_>>()
                    .join(" · ")
            )
        }
    });
    Ok(Decision {
        task,
        data_class,
        allowed_locations: allowed.clone(),
        deployment,
        selected,
        prefer: policy.prefer,
        candidates,
        refusal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        toml::from_str(
            r#"
            [[providers]]
            name = "local"
            base_url = "http://127.0.0.1:1/v1"
            location = "owned"
            [[providers]]
            name = "frontier"
            base_url = "https://api.example.com/v1"
            location = "external"
            cost_per_1k_input = 3.0
            [[models]]
            name = "small"
            provider = "local"
            [[models]]
            name = "big"
            provider = "frontier"
            [[tasks]]
            name = "extract"
            dataset = "d.jsonl"
            metric = "exact_match"
            min_score = 0.8
            min_samples = 10
            "#,
        )
        .unwrap()
    }

    fn eval(seq: i64, status: Status, usd: f64) -> EvalSummary {
        EvalSummary {
            seq,
            source: "intelos".into(),
            status,
            stale: None,
            score: Some(0.9),
            ci_low: Some(0.85),
            usd_per_request: Some(usd),
            p50_latency_ms: Some(100.0),
            model_sha256: None,
            dataset_sha256: None,
            definition: Value::Null,
            partial: None,
        }
    }

    fn req(task: Option<&str>, class: Option<&str>) -> Request {
        Request {
            model: None,
            task: task.map(str::to_string),
            data_class: class.map(str::to_string),
        }
    }

    #[test]
    fn restricted_data_never_goes_external_even_if_better() {
        let c = cfg();
        let mut ev = Evidence::default();
        ev.evals
            .insert(("extract".into(), "big".into()), eval(1, Status::Pass, 0.0));
        let d = route(&c, &ev, &req(Some("extract"), Some("restricted"))).unwrap();
        assert_eq!(d.selected, None);
        assert!(d
            .refusal
            .unwrap()
            .contains("is not allowed at external locations"));
        // Public data may use it.
        let d = route(&c, &ev, &req(Some("extract"), Some("public"))).unwrap();
        assert_eq!(d.selected.as_deref(), Some("big"));
    }

    #[test]
    fn unevaluated_or_failing_models_are_ineligible_for_a_task() {
        let c = cfg();
        let mut ev = Evidence::default();
        let d = route(&c, &ev, &req(Some("extract"), Some("public"))).unwrap();
        assert_eq!(d.selected, None, "no evidence, no route");
        ev.evals.insert(
            ("extract".into(), "small".into()),
            eval(2, Status::Inconclusive, 0.0),
        );
        ev.evals.insert(
            ("extract".into(), "big".into()),
            eval(3, Status::Pass, 0.02),
        );
        let d = route(&c, &ev, &req(Some("extract"), Some("public"))).unwrap();
        assert_eq!(d.selected.as_deref(), Some("big"));
        ev.evals.insert(
            ("extract".into(), "small".into()),
            eval(4, Status::Pass, 0.0),
        );
        let d = route(&c, &ev, &req(Some("extract"), Some("public"))).unwrap();
        assert_eq!(
            d.selected.as_deref(),
            Some("small"),
            "cheapest eligible wins"
        );
    }

    #[test]
    fn default_class_is_confidential_and_unknowns_are_rejected() {
        let c = cfg();
        let d = route(&c, &Evidence::default(), &req(None, None)).unwrap();
        assert_eq!(d.data_class, "confidential");
        assert_eq!(
            d.selected.as_deref(),
            Some("small"),
            "untasked: security only"
        );
        assert!(route(&c, &Evidence::default(), &req(None, Some("secret"))).is_err());
        assert!(route(&c, &Evidence::default(), &req(Some("nope"), None)).is_err());
    }

    #[test]
    fn deployment_alias_pins_model_and_task() {
        let c = cfg();
        let mut ev = Evidence::default();
        ev.evals.insert(
            ("extract".into(), "small".into()),
            eval(1, Status::Pass, 0.0),
        );
        ev.deployments.insert(
            "orders".into(),
            Deployment {
                alias: "orders".into(),
                model: "small".into(),
                task: Some("extract".into()),
                seq: 2,
                recorded_at: String::new(),
            },
        );
        let d = route(
            &c,
            &ev,
            &Request {
                model: Some("orders".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.task.as_deref(), Some("extract"));
        assert_eq!(d.selected.as_deref(), Some("small"));
        assert_eq!(d.candidates.len(), 1);
    }

    #[test]
    fn evaluation_of_other_weights_does_not_count() {
        let mut c = cfg();
        c.models[0].sha256 = Some("a".repeat(64));
        let mut ev = Evidence::default();
        let mut e = eval(1, Status::Pass, 0.0);
        e.model_sha256 = Some("b".repeat(64));
        ev.evals.insert(("extract".into(), "small".into()), e);
        let d = route(&c, &ev, &req(Some("extract"), Some("restricted"))).unwrap();
        assert_eq!(d.selected, None);
        assert!(d.candidates[0].reasons[0].contains("different weights"));
    }
}
