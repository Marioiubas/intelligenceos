//! Platform resources declared in `intelos.toml`: inference providers, models,
//! evaluation tasks, the data policy and the gateway.
//!
//! ```toml
//! [[providers]]
//! name = "local"
//! base_url = "http://127.0.0.1:8081/v1"   # any OpenAI-compatible server
//! location = "owned"                      # owned | confidential | external
//!
//! [[models]]
//! name = "qwen-0.5b"
//! provider = "local"
//! upstream = "qwen2.5-0.5b-instruct"
//!
//! [[tasks]]
//! name = "order-extraction"
//! dataset = "evals/order-extraction.jsonl"
//! metric = "json_fields"
//! fields = ["sku", "quantity"]
//! min_score = 0.8
//! min_samples = 100
//!
//! [policy]
//! default_class = "confidential"
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Where a provider processes data. This is the trust boundary the data
/// policy is written against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// Hardware the organization controls.
    Owned,
    /// An attested confidential-computing environment the organization approved.
    Confidential,
    /// A conventional external API: the provider processes plaintext.
    External,
}

impl Location {
    pub fn as_str(self) -> &'static str {
        match self {
            Location::Owned => "owned",
            Location::Confidential => "confidential",
            Location::External => "external",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderSpec {
    pub name: String,
    /// Base URL of an OpenAI-compatible API, up to and including `/v1`.
    pub base_url: String,
    pub location: Location,
    /// Environment variable holding the provider's API key. The gateway holds
    /// the key; clients never see it, and their own Authorization header is
    /// never forwarded.
    pub api_key_env: Option<String>,
    /// USD per 1,000 input tokens (for cost reporting and routing).
    #[serde(default)]
    pub cost_per_1k_input: f64,
    /// USD per 1,000 output tokens.
    #[serde(default)]
    pub cost_per_1k_output: f64,
    /// Request timeout, e.g. "60s".
    pub timeout: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSpec {
    pub name: String,
    pub provider: String,
    /// Model id sent to the provider (default: `name`).
    pub upstream: Option<String>,
    /// Local weights file, for the registry.
    pub weights: Option<PathBuf>,
    /// Pinned SHA-256 of the weights (`intelos models pin`). Evaluations record
    /// it; an evaluation of different weights does not count for this model.
    pub sha256: Option<String>,
    pub license: Option<String>,
    /// The model this one was fine-tuned from (lineage, shown by `models`).
    pub base: Option<String>,
}

impl ModelSpec {
    pub fn upstream(&self) -> &str {
        self.upstream.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Output equals `expected` (trimmed; case-insensitive).
    ExactMatch,
    /// Output contains `expected` (case-insensitive).
    Contains,
    /// The first JSON object in the output has the `fields` of `expected`.
    JsonFields,
}

impl Metric {
    pub fn as_str(self) -> &'static str {
        match self {
            Metric::ExactMatch => "exact_match",
            Metric::Contains => "contains",
            Metric::JsonFields => "json_fields",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec {
    pub name: String,
    /// System prompt used both in evaluation and, when the client sends none,
    /// by the gateway.
    pub system: Option<String>,
    /// JSONL: one `{"input": "...", "expected": ...}` per line (`id` optional).
    pub dataset: PathBuf,
    /// Pinned SHA-256 of the dataset. When set, `intelos eval` refuses a
    /// dataset that does not match.
    pub dataset_sha256: Option<String>,
    pub metric: Metric,
    /// For `json_fields`: which fields of `expected` must match.
    #[serde(default)]
    pub fields: Vec<String>,
    /// Lower confidence bound the score must reach to pass.
    pub min_score: f64,
    pub min_samples: u64,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

fn default_confidence() -> f64 {
    0.95
}
fn default_max_tokens() -> u32 {
    256
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Prefer {
    /// Cheapest eligible model.
    #[default]
    Cost,
    /// Highest evaluated score.
    Quality,
    /// Lowest median latency in evaluation.
    Latency,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PolicySpec {
    /// Class assumed when a request does not say. Fail safe: confidential.
    #[serde(default = "default_class")]
    pub default_class: String,
    /// Data class → locations allowed to process it.
    #[serde(default = "default_classes")]
    pub classes: BTreeMap<String, Vec<Location>>,
    /// A request for a task may only go to a model whose latest evaluation on
    /// that task passes.
    #[serde(default = "yes")]
    pub require_evaluation: bool,
    #[serde(default)]
    pub prefer: Prefer,
    /// Requests that name no task: allowed (security policy still applies), or refused.
    #[serde(default = "yes")]
    pub allow_untasked: bool,
}

fn yes() -> bool {
    true
}
fn default_class() -> String {
    "confidential".into()
}
fn default_classes() -> BTreeMap<String, Vec<Location>> {
    use Location::*;
    BTreeMap::from([
        ("public".into(), vec![Owned, Confidential, External]),
        ("internal".into(), vec![Owned, Confidential, External]),
        ("confidential".into(), vec![Owned, Confidential]),
        ("restricted".into(), vec![Owned]),
    ])
}

impl Default for PolicySpec {
    fn default() -> Self {
        Self {
            default_class: default_class(),
            classes: default_classes(),
            require_evaluation: true,
            prefer: Prefer::Cost,
            allow_untasked: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GatewayConfig {
    #[serde(default = "default_listen")]
    pub listen: String,
    /// Environment variable holding the bearer token clients must send.
    /// Required when `listen` is not a loopback address.
    pub token_env: Option<String>,
}

fn default_listen() -> String {
    "127.0.0.1:8787".into()
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            token_env: None,
        }
    }
}

/// Check cross-references and value ranges.
pub fn validate(
    providers: &[ProviderSpec],
    models: &[ModelSpec],
    tasks: &[TaskSpec],
    policy: &PolicySpec,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for p in providers {
        crate::evidence::validate_name("provider name", &p.name)?;
        if !seen.insert(p.name.as_str()) {
            bail!("provider {:?} is declared twice", p.name);
        }
        if !(p.base_url.starts_with("http://") || p.base_url.starts_with("https://")) {
            bail!("provider {:?}: base_url must be http(s)://", p.name);
        }
        if p.cost_per_1k_input < 0.0 || p.cost_per_1k_output < 0.0 {
            bail!("provider {:?}: costs cannot be negative", p.name);
        }
        if let Some(t) = &p.timeout {
            crate::workspace::parse_duration(t)?;
        }
    }
    let mut seen = BTreeSet::new();
    for m in models {
        crate::evidence::validate_name("model name", &m.name)?;
        if !seen.insert(m.name.as_str()) {
            bail!("model {:?} is declared twice", m.name);
        }
        if !providers.iter().any(|p| p.name == m.provider) {
            bail!("model {:?} uses unknown provider {:?}", m.name, m.provider);
        }
        if let Some(h) = &m.sha256 {
            check_sha("model", &m.name, h)?;
        }
    }
    for m in models {
        if let Some(b) = &m.base {
            if b == &m.name || !models.iter().any(|x| &x.name == b) {
                bail!("model {:?} has unknown base model {:?}", m.name, b);
            }
        }
    }
    let mut seen = BTreeSet::new();
    for t in tasks {
        crate::evidence::validate_name("task name", &t.name)?;
        if !seen.insert(t.name.as_str()) {
            bail!("task {:?} is declared twice", t.name);
        }
        if !(0.0..=1.0).contains(&t.min_score) {
            bail!("task {:?}: min_score must be between 0 and 1", t.name);
        }
        if t.min_samples == 0 {
            bail!("task {:?}: min_samples must be at least 1", t.name);
        }
        z_for(t.confidence)?;
        if t.metric == Metric::JsonFields && t.fields.is_empty() {
            bail!("task {:?}: metric json_fields needs `fields`", t.name);
        }
        if let Some(h) = &t.dataset_sha256 {
            check_sha("task", &t.name, h)?;
        }
    }
    if !policy.classes.contains_key(&policy.default_class) {
        bail!(
            "policy default_class {:?} is not one of the classes {:?}",
            policy.default_class,
            policy.classes.keys().collect::<Vec<_>>()
        );
    }
    for c in policy.classes.keys() {
        crate::evidence::validate_name("data class", c)?;
    }
    Ok(())
}

fn check_sha(what: &str, name: &str, h: &str) -> Result<()> {
    if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("{what} {name:?}: sha256 must be 64 hex characters");
    }
    Ok(())
}

/// Two-sided normal quantile for the supported confidence levels.
pub fn z_for(confidence: f64) -> Result<f64> {
    const LEVELS: [(f64, f64); 3] = [(0.90, 1.644_853_6), (0.95, 1.959_964), (0.99, 2.575_829_3)];
    LEVELS
        .iter()
        .find(|(c, _)| (c - confidence).abs() < 1e-9)
        .map(|(_, z)| *z)
        .ok_or_else(|| anyhow::anyhow!("confidence must be 0.90, 0.95 or 0.99"))
}
