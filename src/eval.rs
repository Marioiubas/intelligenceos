//! Held-out evaluation of a model on a task, producing a `model_evaluation`
//! record in the shape of docs/INTEGRATION_SPEC.md §7.1.
//!
//! Verdict (shared with every other evaluator):
//! * pass iff n ≥ min_samples and the lower confidence bound ≥ min_score;
//! * fail iff the upper confidence bound < min_score;
//! * otherwise inconclusive (too few samples, or the interval straddles it).
//!
//! Errored items (provider failure, timeout) count as failures and are also
//! reported separately.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use futures_util::stream::{self, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};

use crate::evidence::{sha256_hex, NewRecord, Status};
use crate::provider::{completion_text, cost_usd, usage, Clients};
use crate::spec::{z_for, Metric, ModelSpec, ProviderSpec, TaskSpec};

pub const SOURCE: &str = "intelos";
pub const KIND: &str = "model_evaluation";

#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub input: Value,
    pub expected: Value,
}

pub struct Dataset {
    pub path: PathBuf,
    pub sha256: String,
    pub items: Vec<Item>,
}

pub fn load_dataset(path: &Path, pinned: Option<&str>) -> Result<Dataset> {
    let raw = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let sha256 = sha256_hex(&raw);
    if let Some(pin) = pinned {
        if !pin.eq_ignore_ascii_case(&sha256) {
            bail!(
                "dataset {} does not match the pinned dataset_sha256 (pinned {}, file {}); \
                 an evaluation set cannot change silently",
                path.display(),
                &pin[..12.min(pin.len())],
                &sha256[..12]
            );
        }
    }
    let text = std::str::from_utf8(&raw).context("dataset is not UTF-8")?;
    let mut items = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(line)
            .with_context(|| format!("{}:{}: not JSON", path.display(), i + 1))?;
        let input = v
            .get("input")
            .or_else(|| v.get("messages"))
            .cloned()
            .with_context(|| {
                format!(
                    "{}:{}: needs \"input\" or \"messages\"",
                    path.display(),
                    i + 1
                )
            })?;
        let expected = v
            .get("expected")
            .cloned()
            .with_context(|| format!("{}:{}: needs \"expected\"", path.display(), i + 1))?;
        let id = match v.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => (i + 1).to_string(),
        };
        items.push(Item {
            id,
            input,
            expected,
        });
    }
    if items.is_empty() {
        bail!("dataset {} has no items", path.display());
    }
    Ok(Dataset {
        path: path.to_path_buf(),
        sha256,
        items,
    })
}

/// Chat messages for an item: the task's system prompt, then the input.
pub fn messages(task: &TaskSpec, input: &Value) -> Value {
    let mut msgs = Vec::new();
    if let Some(sys) = &task.system {
        msgs.push(json!({"role": "system", "content": sys}));
    }
    match input {
        Value::Array(m) => msgs.extend(m.iter().cloned()),
        Value::String(s) => msgs.push(json!({"role": "user", "content": s})),
        other => msgs.push(json!({"role": "user", "content": other.to_string()})),
    }
    Value::Array(msgs)
}

pub fn score(metric: Metric, fields: &[String], output: &str, expected: &Value) -> bool {
    match metric {
        Metric::ExactMatch => norm_str(output) == norm_str(&value_text(expected)),
        Metric::Contains => norm_str(output).contains(&norm_str(&value_text(expected))),
        Metric::JsonFields => {
            let Some(got) = first_json_object(output) else {
                return false;
            };
            fields.iter().all(|f| match (got.get(f), expected.get(f)) {
                (Some(a), Some(b)) => norm_value(a) == norm_value(b),
                _ => false,
            })
        }
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn norm_str(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Strings and numbers compare by meaning: "3" == 3, "AB-12 " == "ab-12".
fn norm_value(v: &Value) -> Value {
    match v {
        Value::String(s) => {
            let t = s.trim();
            match t.parse::<f64>() {
                Ok(n) => json!(n),
                Err(_) => json!(t.to_lowercase()),
            }
        }
        Value::Number(n) => json!(n.as_f64()),
        other => other.clone(),
    }
}

/// The first `{...}` object in a model's output, ignoring code fences and prose.
pub fn first_json_object(s: &str) -> Option<serde_json::Map<String, Value>> {
    for (start, _) in s.match_indices('{') {
        let mut de = serde_json::Deserializer::from_str(&s[start..]).into_iter::<Value>();
        if let Some(Ok(Value::Object(m))) = de.next() {
            return Some(m);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Interval {
    pub low: f64,
    pub high: f64,
}

/// Wilson score interval for `k` successes out of `n`.
pub fn wilson(k: u64, n: u64, z: f64) -> Interval {
    if n == 0 {
        return Interval {
            low: 0.0,
            high: 1.0,
        };
    }
    let n_f = n as f64;
    let p = k as f64 / n_f;
    let z2 = z * z;
    let denom = 1.0 + z2 / n_f;
    let centre = p + z2 / (2.0 * n_f);
    let half = z * (p * (1.0 - p) / n_f + z2 / (4.0 * n_f * n_f)).sqrt();
    Interval {
        low: ((centre - half) / denom).max(0.0),
        high: ((centre + half) / denom).min(1.0),
    }
}

pub fn verdict(n: u64, ci: Interval, min_score: f64, min_samples: u64) -> Status {
    if ci.high < min_score {
        Status::Fail
    } else if n >= min_samples && ci.low >= min_score {
        Status::Pass
    } else {
        Status::Inconclusive
    }
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct ItemResult {
    pub id: String,
    pub correct: bool,
    pub error: Option<String>,
    pub latency_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    /// The model's answer, for `eval --answers`. Never in the ledger, and
    /// never sent by a `--mesh` worker.
    #[serde(skip)]
    pub output: Option<String>,
}

pub struct Options {
    pub concurrency: usize,
    pub limit: Option<usize>,
}

pub struct Outcome {
    pub record: NewRecord,
    pub results: Vec<ItemResult>,
}

pub async fn run(
    task: &TaskSpec,
    model: &ModelSpec,
    provider: &ProviderSpec,
    clients: &Clients,
    dataset: &Dataset,
    opts: &Options,
) -> Result<Outcome> {
    let items: Vec<&Item> = dataset
        .items
        .iter()
        .take(opts.limit.unwrap_or(usize::MAX))
        .collect();
    let results = run_items(task, model, provider, clients, &items, opts.concurrency).await;
    let mut extra = Summary::default();
    if opts.limit.is_some_and(|l| l < dataset.items.len()) {
        // A part of the data is a partial run: it can show that a model fails,
        // never that it passes (docs/INTEGRATION_SPEC.md §3).
        extra.inconclusive = true;
        extra.limitations.push(format!(
            "Limited run: {} of {} items.",
            results.len(),
            dataset.items.len()
        ));
    }
    summarize(task, model, provider, dataset, results, extra)
}

/// What an evaluation's verdict depends on in the task's definition. It is
/// recorded with the evaluation, and the router counts the evaluation only
/// while the task still says the same.
pub fn task_definition(task: &TaskSpec) -> Value {
    json!({
        "metric": task.metric.as_str(),
        "fields": task.fields,
        "min_score": task.min_score,
        "min_samples": task.min_samples,
        "confidence": task.confidence,
        "max_tokens": task.max_tokens,
        "system_sha256": sha256_hex(task.system.as_deref().unwrap_or("").as_bytes()),
    })
}

/// The definition an evaluation record was made under. Records from before
/// `task_definition` existed hold only part of it: not the system prompt and
/// not `max_tokens`.
pub fn recorded_definition(detail: &Value) -> Value {
    if let Some(d) = detail.get("task_definition") {
        return d.clone();
    }
    let mut out = serde_json::Map::new();
    for (key, ptr) in [
        ("metric", "/metric/name"),
        ("fields", "/metric/fields"),
        ("min_score", "/threshold/min_score"),
        ("min_samples", "/threshold/min_samples"),
        ("confidence", "/result/ci/confidence"),
    ] {
        if let Some(v) = detail.pointer(ptr) {
            out.insert(key.into(), v.clone());
        }
    }
    Value::Object(out)
}

/// The parts of the task's definition that differ from what was recorded.
pub fn definition_changes(task: &TaskSpec, recorded: &Value) -> Vec<String> {
    let now = task_definition(task);
    recorded
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, v)| now.get(k.as_str()).is_some_and(|n| n != *v))
        .map(|(k, _)| k.trim_end_matches("_sha256").to_string())
        .collect()
}

/// Write each item's expected answer, the model's answer and its score, one
/// JSON object per line. Refuses to replace a file.
pub fn write_answers(
    path: &std::path::Path,
    dataset: &Dataset,
    results: &[ItemResult],
) -> Result<()> {
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    let mut w = std::io::BufWriter::new(file);
    for r in results {
        let item = dataset
            .items
            .iter()
            .find(|i| i.id == r.id)
            .with_context(|| format!("no dataset item {:?}", r.id))?;
        let line = json!({"id": r.id, "input": item.input, "expected": item.expected,
                          "output": r.output, "correct": r.correct, "error": r.error});
        writeln!(w, "{line}")?;
    }
    w.flush()?;
    Ok(())
}

/// Ask the provider about each item and score the answers.
pub async fn run_items(
    task: &TaskSpec,
    model: &ModelSpec,
    provider: &ProviderSpec,
    clients: &Clients,
    items: &[&Item],
    concurrency: usize,
) -> Vec<ItemResult> {
    let mut results: Vec<ItemResult> = stream::iter(items.iter().map(|item| async move {
        let body = json!({
            "model": model.upstream(),
            "messages": messages(task, &item.input),
            "temperature": 0,
            "max_tokens": task.max_tokens,
            "stream": false,
        });
        let t0 = Instant::now();
        let res = async {
            let resp = clients.chat(provider, &body).await?;
            let status = resp.status();
            let v: Value = resp.json().await.context("provider returned non-JSON")?;
            if !status.is_success() {
                bail!("provider answered HTTP {status}");
            }
            Ok(v)
        }
        .await;
        let latency_ms = t0.elapsed().as_millis() as u64;
        match res {
            Ok(v) => {
                let (pt, ct) = usage(&v);
                let output = completion_text(&v).map(str::to_string);
                let correct = output
                    .as_deref()
                    .is_some_and(|out| score(task.metric, &task.fields, out, &item.expected));
                ItemResult {
                    id: item.id.clone(),
                    correct,
                    error: None,
                    latency_ms,
                    prompt_tokens: pt,
                    completion_tokens: ct,
                    output,
                }
            }
            Err(e) => ItemResult {
                id: item.id.clone(),
                correct: false,
                error: Some(format!("{e:#}")),
                latency_ms,
                prompt_tokens: None,
                completion_tokens: None,
                output: None,
            },
        }
    }))
    .buffer_unordered(concurrency.max(1))
    .collect()
    .await;
    results.sort_by(|a, b| a.id.cmp(&b.id));
    results
}

/// What a caller adds to an evaluation record beyond the measured results.
#[derive(Default)]
pub struct Summary {
    pub limitations: Vec<String>,
    /// The run is not complete (a shard was lost, or `--limit` left items
    /// out): never better than inconclusive.
    pub inconclusive: bool,
    /// Merged into the record's detail (e.g. `execution`).
    pub detail: Option<Value>,
}

/// Turn scored items into a `model_evaluation` record.
pub fn summarize(
    task: &TaskSpec,
    model: &ModelSpec,
    provider: &ProviderSpec,
    dataset: &Dataset,
    results: Vec<ItemResult>,
    extra: Summary,
) -> Result<Outcome> {
    let z = z_for(task.confidence)?;

    let n = results.len() as u64;
    let successes = results.iter().filter(|r| r.correct).count() as u64;
    let errors = results.iter().filter(|r| r.error.is_some()).count() as u64;
    let score_v = if n == 0 {
        0.0
    } else {
        successes as f64 / n as f64
    };
    let ci = wilson(successes, n, z);
    let mut status = verdict(n, ci, task.min_score, task.min_samples);
    let mut limitations = vec![format!(
        "Measured on {n} held-out item(s) from one dataset; it does not show behaviour on other inputs."
    )];
    limitations.extend(extra.limitations);
    if extra.inconclusive {
        status = Status::combine(status, Status::Inconclusive);
    }
    if errors == n && n > 0 {
        // Nothing was actually measured.
        status = Status::Inconclusive;
        limitations.push("Every request failed; the model was not measured.".into());
    }

    let mut lat: Vec<u64> = results
        .iter()
        .filter(|r| r.error.is_none())
        .map(|r| r.latency_ms)
        .collect();
    lat.sort_unstable();
    let p50 = lat.get(lat.len() / 2).copied();
    let costs: Vec<f64> = results
        .iter()
        .filter_map(|r| cost_usd(provider, r.prompt_tokens, r.completion_tokens))
        .collect();
    let usd_per_request = if costs.is_empty() {
        None
    } else {
        Some(costs.iter().sum::<f64>() / costs.len() as f64)
    };
    let failed_ids: Vec<&str> = results
        .iter()
        .filter(|r| !r.correct)
        .map(|r| r.id.as_str())
        .collect();
    let first_error = results.iter().find_map(|r| r.error.clone());

    let title = format!(
        "{} · {} · {} {:.3} [{:.3}, {:.3}] vs ≥ {} · n={}{} · {}",
        task.name,
        model.name,
        task.metric.as_str(),
        score_v,
        ci.low,
        ci.high,
        task.min_score,
        n,
        if errors > 0 {
            format!(" ({errors} errors)")
        } else {
            String::new()
        },
        status.as_str().to_uppercase()
    );
    let abs_dataset = std::fs::canonicalize(&dataset.path).unwrap_or(dataset.path.clone());
    let detail = json!({
        "spec": "intelligence.os/evidence/v1alpha1",
        "task": task.name,
        "model": {
            "name": model.name,
            "upstream": model.upstream(),
            "sha256": model.sha256,
            "provider": provider.name,
            "location": provider.location,
        },
        "dataset": {
            "path": abs_dataset.display().to_string(),
            "sha256": dataset.sha256,
            "n": dataset.items.len(),
        },
        "metric": {"name": task.metric.as_str(), "fields": task.fields, "higher_is_better": true},
        "result": {
            "n": n, "successes": successes, "errors": errors, "score": score_v,
            "ci": {"method": "wilson", "confidence": task.confidence, "low": ci.low, "high": ci.high},
            "failed_ids": failed_ids,
            "first_error": first_error,
        },
        "threshold": {"min_score": task.min_score, "min_samples": task.min_samples},
        "task_definition": task_definition(task),
        "cost": {"usd_per_request": usd_per_request, "p50_latency_ms": p50},
        "binds": {"files": {abs_dataset.display().to_string(): dataset.sha256}},
        "limitations": limitations,
        "generated_at": humantime::format_rfc3339_nanos(std::time::SystemTime::now()).to_string(),
    });
    let mut detail = detail;
    if let (Value::Object(d), Some(Value::Object(x))) = (&mut detail, extra.detail) {
        d.extend(x);
    }
    // Each run is its own evidence: the key covers the measured results and
    // a nanosecond timestamp, so two runs can never be merged into one record.
    let measured = serde_json::to_vec(&results)?;
    let payload = format!(
        "{}\0{}\0{}\0{}\0{}",
        task.name,
        model.name,
        dataset.sha256,
        detail["generated_at"],
        sha256_hex(&measured)
    );
    Ok(Outcome {
        record: NewRecord {
            source: SOURCE.into(),
            subject: format!("{}/{}", task.name, model.name),
            kind: KIND.into(),
            status,
            title,
            detail,
            payload_sha256: sha256_hex(payload.as_bytes()),
        },
        results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wilson_matches_known_values() {
        // 81/100 at 95%: [0.7222, 0.8749] (Wilson, standard tables).
        let ci = wilson(81, 100, 1.959964);
        assert!((ci.low - 0.7222).abs() < 1e-3, "{ci:?}");
        assert!((ci.high - 0.8749).abs() < 1e-3, "{ci:?}");
        let all = wilson(10, 10, 1.959964);
        assert!(
            all.high <= 1.0 && all.low > 0.69 && all.low < 0.73,
            "{all:?}"
        );
        assert_eq!(
            wilson(0, 0, 1.96),
            Interval {
                low: 0.0,
                high: 1.0
            }
        );
    }

    #[test]
    fn verdict_needs_samples_and_a_clear_interval() {
        let z = 1.959964;
        // 100% on 10 items: lower bound 0.72 < 0.8, and n < min_samples.
        assert_eq!(
            verdict(10, wilson(10, 10, z), 0.8, 50),
            Status::Inconclusive
        );
        // 190/200 clearly above 0.8.
        assert_eq!(verdict(200, wilson(190, 200, z), 0.8, 50), Status::Pass);
        // 100/200 clearly below.
        assert_eq!(verdict(200, wilson(100, 200, z), 0.8, 50), Status::Fail);
        // 165/200 = 0.825 straddles 0.8.
        assert_eq!(
            verdict(200, wilson(165, 200, z), 0.8, 50),
            Status::Inconclusive
        );
        // Clearly below fails even with few samples.
        assert_eq!(verdict(10, wilson(0, 10, z), 0.8, 50), Status::Fail);
    }

    #[test]
    fn json_fields_scoring_tolerates_fences_and_types() {
        let f = vec!["sku".to_string(), "quantity".to_string()];
        let exp = json!({"sku": "AB-1234", "quantity": 3});
        assert!(score(
            Metric::JsonFields,
            &f,
            "Sure:\n```json\n{\"sku\": \"ab-1234\", \"quantity\": \"3\"}\n```",
            &exp
        ));
        assert!(!score(
            Metric::JsonFields,
            &f,
            "{\"sku\": \"AB-1234\"}",
            &exp
        ));
        assert!(!score(Metric::JsonFields, &f, "no json here", &exp));
        assert!(score(Metric::ExactMatch, &[], " Yes \n", &json!("yes")));
        assert!(score(
            Metric::Contains,
            &[],
            "The answer is PARIS.",
            &json!("paris")
        ));
    }

    #[test]
    fn dataset_pin_is_enforced() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("d.jsonl");
        std::fs::write(&p, "{\"input\":\"a\",\"expected\":\"b\"}\n").unwrap();
        let d = load_dataset(&p, None).unwrap();
        assert_eq!(d.items.len(), 1);
        assert!(load_dataset(&p, Some(&d.sha256)).is_ok());
        assert!(load_dataset(&p, Some(&"0".repeat(64))).is_err());
    }
}
