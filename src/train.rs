//! The personalization loop: train a model on company data, record the run
//! with its lineage, and replace the deployed model only when the new one is
//! measurably better on the same held-out items.
//!
//! * [`overlap`] refuses training data that contains evaluation items: a model
//!   that has seen the test set proves nothing on it.
//! * [`training_record`] is the `training_run` evidence: base model, data
//!   digest, method, output weights digest and the NeuralSurgeon verdict.
//! * [`paired_comparison`] compares two evaluations of the same dataset item by
//!   item (exact McNemar test), so a promotion needs evidence of improvement,
//!   not two overlapping confidence intervals and hope.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{json, Value};

use crate::eval::{Dataset, Item};
use crate::evidence::{sha256_hex, NewRecord, Status};

pub const KIND: &str = "training_run";

fn norm(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Evaluation items whose input also appears in the training data (compared
/// after collapsing whitespace and case), and ids used in both.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Overlap {
    pub inputs: Vec<String>,
    pub ids: Vec<String>,
}

impl Overlap {
    pub fn is_empty(&self) -> bool {
        self.inputs.is_empty() && self.ids.is_empty()
    }
}

pub fn overlap(train: &[Item], eval: &Dataset) -> Overlap {
    let inputs: BTreeSet<String> = train.iter().map(|i| norm(&i.input)).collect();
    let ids: BTreeSet<&str> = train.iter().map(|i| i.id.as_str()).collect();
    Overlap {
        inputs: eval
            .items
            .iter()
            .filter(|i| inputs.contains(&norm(&i.input)))
            .map(|i| i.id.clone())
            .collect(),
        ids: eval
            .items
            .iter()
            .filter(|i| ids.contains(i.id.as_str()))
            .map(|i| i.id.clone())
            .collect(),
    }
}

pub struct TrainingRun<'a> {
    pub task: &'a str,
    pub name: &'a str,
    pub base_model: &'a str,
    pub base_sha256: Option<&'a str>,
    pub train_path: &'a str,
    pub train_sha256: &'a str,
    pub train_n: usize,
    pub eval_sha256: &'a str,
    pub command: &'a [String],
    pub exit_code: Option<i32>,
    pub seconds: f64,
    pub manifest: Option<Value>,
    pub weights_sha256: Option<String>,
    /// (seq, status) of the NeuralSurgeon record for this run.
    pub neuralsurgeon: Option<(i64, Status)>,
    pub problems: Vec<String>,
}

/// Pass only if the script succeeded, produced weights, and NeuralSurgeon saw
/// a healthy run. No NeuralSurgeon record makes the run inconclusive: the
/// weights may be fine, but nothing checked the training.
pub fn training_record(r: &TrainingRun) -> NewRecord {
    let mut status = Status::Pass;
    let mut problems = r.problems.clone();
    if r.exit_code != Some(0) {
        status = Status::Fail;
        if let Some(code) = r.exit_code {
            problems.push(format!("training command exited with {code}"));
        }
    }
    if r.weights_sha256.is_none() {
        status = Status::combine(status, Status::Fail);
        problems.push("no output weights".into());
    }
    match r.neuralsurgeon {
        Some((_, s)) => status = Status::combine(status, s),
        None => {
            status = Status::combine(status, Status::Inconclusive);
            problems.push("no NeuralSurgeon run recorded the training".into());
        }
    }
    let title = format!(
        "train {} from {} on {} ({} examples){} · {}",
        r.name,
        r.base_model,
        r.task,
        r.train_n,
        r.neuralsurgeon
            .map(|(seq, s)| format!(" · NeuralSurgeon #{seq} {}", s.as_str()))
            .unwrap_or_default(),
        status.as_str().to_uppercase()
    );
    let at = humantime::format_rfc3339_nanos(std::time::SystemTime::now()).to_string();
    NewRecord {
        source: crate::eval::SOURCE.into(),
        subject: format!("{}/{}", r.task, r.name),
        kind: KIND.into(),
        status,
        title,
        payload_sha256: sha256_hex(format!("{}\0{}\0{at}", r.task, r.name).as_bytes()),
        detail: json!({
            "spec": "intelligence.os/evidence/v1alpha1",
            "task": r.task,
            "model": r.name,
            "base": {"model": r.base_model, "sha256": r.base_sha256},
            "data": {"path": r.train_path, "sha256": r.train_sha256, "n": r.train_n},
            "contamination": {"eval_dataset_sha256": r.eval_sha256, "overlapping_items": 0},
            "command": r.command,
            "exit_code": r.exit_code,
            "seconds": r.seconds,
            "manifest": r.manifest,
            "weights_sha256": r.weights_sha256,
            "neuralsurgeon": r.neuralsurgeon.map(|(seq, s)| json!({"seq": seq, "status": s})),
            "problems": problems,
            "binds": {"files": {r.train_path: r.train_sha256}},
            "at": at,
        }),
    }
}

/// Item-by-item comparison of a candidate with an incumbent on the same items.
#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    pub n: usize,
    pub candidate_correct: usize,
    pub incumbent_correct: usize,
    /// Items only the candidate got right.
    pub wins: usize,
    /// Items only the incumbent got right.
    pub losses: usize,
    /// One-sided exact McNemar p-value for "the candidate is better".
    pub p_value: f64,
    pub alpha: f64,
    pub better: bool,
}

/// `ids`: every item of the dataset; `*_failed`: the ids each model got wrong.
pub fn paired_comparison(
    ids: &[String],
    candidate_failed: &BTreeSet<String>,
    incumbent_failed: &BTreeSet<String>,
    alpha: f64,
) -> Comparison {
    let (mut wins, mut losses, mut cand, mut inc) = (0, 0, 0, 0);
    for id in ids {
        let c = !candidate_failed.contains(id);
        let i = !incumbent_failed.contains(id);
        cand += c as usize;
        inc += i as usize;
        match (c, i) {
            (true, false) => wins += 1,
            (false, true) => losses += 1,
            _ => {}
        }
    }
    let p = binomial_upper_tail(wins + losses, wins);
    Comparison {
        n: ids.len(),
        candidate_correct: cand,
        incumbent_correct: inc,
        wins,
        losses,
        p_value: p,
        alpha,
        better: wins > losses && p < alpha,
    }
}

/// P(X ≥ k) for X ~ Binomial(n, 1/2), computed in log space.
fn binomial_upper_tail(n: usize, k: usize) -> f64 {
    if k == 0 {
        return 1.0;
    }
    if k > n {
        return 0.0;
    }
    let ln2 = std::f64::consts::LN_2;
    let mut lfact = vec![0.0f64; n + 1];
    for i in 1..=n {
        lfact[i] = lfact[i - 1] + (i as f64).ln();
    }
    (k..=n)
        .map(|x| (lfact[n] - lfact[x] - lfact[n - x] - n as f64 * ln2).exp())
        .sum::<f64>()
        .min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, input: &str) -> Item {
        Item {
            id: id.into(),
            input: json!(input),
            expected: json!("x"),
        }
    }

    #[test]
    fn overlap_ignores_case_and_whitespace() {
        let eval = Dataset {
            path: "e".into(),
            sha256: "0".repeat(64),
            items: vec![
                item("e1", "Where is  my order?"),
                item("e2", "Refund EUR 40"),
            ],
        };
        let train = vec![
            item("t1", "where is my ORDER?"),
            item("e2", "something else"),
        ];
        let o = overlap(&train, &eval);
        assert_eq!(o.inputs, vec!["e1"]);
        assert_eq!(o.ids, vec!["e2"]);
        assert!(overlap(&[item("t9", "new")], &eval).is_empty());
    }

    #[test]
    fn binomial_tail_matches_known_values() {
        // P(X >= 8 | n=10) = 56/1024
        assert!((binomial_upper_tail(10, 8) - 56.0 / 1024.0).abs() < 1e-12);
        assert!((binomial_upper_tail(10, 0) - 1.0).abs() < 1e-12);
        assert!((binomial_upper_tail(1, 1) - 0.5).abs() < 1e-12);
        // Large n stays finite and sensible.
        let p = binomial_upper_tail(400, 260);
        assert!(p > 0.0 && p < 1e-8, "{p}");
    }

    #[test]
    fn promotion_needs_significant_paired_improvement() {
        let ids: Vec<String> = (0..200).map(|i| format!("{i}")).collect();
        let set = |r: std::ops::Range<usize>| r.map(|i| format!("{i}")).collect::<BTreeSet<_>>();
        // Incumbent misses 0..60, candidate misses 50..70: 50 wins, 10 losses.
        let c = paired_comparison(&ids, &set(50..70), &set(0..60), 0.05);
        assert_eq!((c.wins, c.losses), (50, 10));
        assert!(c.better && c.p_value < 1e-6);
        // 3 wins and 1 loss is not evidence.
        let c = paired_comparison(&ids, &set(10..11), &set(0..3), 0.05);
        assert_eq!((c.wins, c.losses), (3, 1));
        assert!(!c.better);
        // Identical errors: no improvement.
        let c = paired_comparison(&ids, &set(0..5), &set(0..5), 0.05);
        assert!(!c.better && c.p_value == 1.0);
    }
}
