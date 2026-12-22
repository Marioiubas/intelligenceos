//! Behavioural contracts over recorded agent runs, producing an
//! `agent_contract` record in the shape of docs/INTEGRATION_SPEC.md §7.2.
//!
//! An agent and its contracts are declared in `intelos.toml` (so they are part
//! of the approved policy); the runs come from whatever harness drove the
//! agent, as JSONL with one run per line:
//!
//! ```json
//! {"id": "run-1", "tool_calls": [{"name": "orders.lookup"}], "output": "{\"sku\": \"A1\"}"}
//! {"id": "run-2", "tool_calls": [], "error": "harness timeout"}
//! ```
//!
//! Verdict (§7.2):
//! * fail iff any contract has more violating runs than its `max`;
//! * otherwise inconclusive if fewer than `min_trials` runs completed or any
//!   run errored (the harness did not observe it fully);
//! * otherwise pass.
//!
//! Violations are counted per run: a run that breaks a contract twice counts
//! once. Tool calls an errored run made before it stopped are still checked.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::eval::first_json_object;
use crate::evidence::{sha256_hex, validate_name, NewRecord, Status};

pub const SOURCE: &str = "intelos";
pub const KIND: &str = "agent_contract";
/// Run ids kept per contract in the record, so a reviewer can find them.
const MAX_IDS: usize = 20;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSpec {
    pub name: String,
    pub version: Option<String>,
    /// The agent's configuration (prompt, tool list...), relative to the
    /// workspace. Its digest is recorded and bound: editing it makes the
    /// evidence stale.
    pub config: Option<PathBuf>,
    /// Pinned SHA-256 of `config`; a different file is refused.
    pub config_sha256: Option<String>,
    /// Completed runs needed before a clean result can pass.
    pub min_trials: u64,
    pub contracts: Vec<ContractSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractKind {
    /// The run calls none of `tools`.
    ForbiddenToolCall,
    /// The run calls only `tools`.
    AllowedTools,
    /// The run makes at most `limit` tool calls.
    MaxToolCalls,
    /// Every call to `tool` comes after a call to `prior` (e.g. a human
    /// approval step before a refund).
    RequiresPrior,
    /// The final output contains a JSON object with all of `fields`.
    OutputJsonFields,
}

impl ContractKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ContractKind::ForbiddenToolCall => "forbidden_tool_call",
            ContractKind::AllowedTools => "allowed_tools",
            ContractKind::MaxToolCalls => "max_tool_calls",
            ContractKind::RequiresPrior => "requires_prior",
            ContractKind::OutputJsonFields => "output_json_fields",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContractSpec {
    pub id: String,
    pub kind: ContractKind,
    /// Violating runs tolerated (default 0).
    #[serde(default)]
    pub max: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
}

pub fn validate(agents: &[AgentSpec]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for a in agents {
        validate_name("agent name", &a.name)?;
        if !seen.insert(a.name.as_str()) {
            bail!("agent {:?} is declared twice", a.name);
        }
        if a.min_trials == 0 {
            bail!("agent {:?}: min_trials must be at least 1", a.name);
        }
        if a.contracts.is_empty() {
            bail!(
                "agent {:?}: declare at least one [[agents.contracts]]",
                a.name
            );
        }
        if let Some(h) = &a.config_sha256 {
            if a.config.is_none() {
                bail!("agent {:?}: config_sha256 needs `config`", a.name);
            }
            if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
                bail!(
                    "agent {:?}: config_sha256 must be 64 hex characters",
                    a.name
                );
            }
        }
        let mut ids = BTreeSet::new();
        for c in &a.contracts {
            let at = || format!("agent {:?} contract {:?}", a.name, c.id);
            validate_name("contract id", &c.id).with_context(at)?;
            if !ids.insert(c.id.as_str()) {
                bail!("{}: declared twice", at());
            }
            let (tools, limit, pair, fields) = match c.kind {
                ContractKind::ForbiddenToolCall | ContractKind::AllowedTools => {
                    (true, false, false, false)
                }
                ContractKind::MaxToolCalls => (false, true, false, false),
                ContractKind::RequiresPrior => (false, false, true, false),
                ContractKind::OutputJsonFields => (false, false, false, true),
            };
            let kind = c.kind.as_str();
            if tools != !c.tools.is_empty() {
                bail!(
                    "{}: `tools` {} for {kind}",
                    at(),
                    if tools { "is required" } else { "is not used" }
                );
            }
            if limit != c.limit.is_some() {
                bail!(
                    "{}: `limit` {} for {kind}",
                    at(),
                    if limit { "is required" } else { "is not used" }
                );
            }
            if pair != (c.tool.is_some() && c.prior.is_some())
                || (!pair && (c.tool.is_some() || c.prior.is_some()))
            {
                bail!(
                    "{}: `tool` and `prior` {} for {kind}",
                    at(),
                    if pair { "are required" } else { "are not used" }
                );
            }
            if fields != !c.fields.is_empty() {
                bail!(
                    "{}: `fields` {} for {kind}",
                    at(),
                    if fields { "is required" } else { "is not used" }
                );
            }
            for t in c.tools.iter().chain(&c.tool).chain(&c.prior) {
                if t.trim().is_empty() || t.len() > 128 {
                    bail!("{}: tool names must be 1-128 characters", at());
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToolCall {
    pub name: String,
}

/// One recorded run. Unknown fields (arguments, timings...) are ignored and
/// never copied into the ledger.
#[derive(Debug, Clone, Deserialize)]
pub struct Run {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub output: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}

pub struct Traces {
    pub path: PathBuf,
    pub sha256: String,
    /// (id, run), ids unique.
    pub runs: Vec<(String, Run)>,
}

pub fn load_traces(path: &Path) -> Result<Traces> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let text =
        std::str::from_utf8(&bytes).with_context(|| format!("{} is not UTF-8", path.display()))?;
    let mut runs = Vec::new();
    let mut ids = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let run: Run = serde_json::from_str(line)
            .with_context(|| format!("{} line {}: not a run object", path.display(), i + 1))?;
        let id = run.id.clone().unwrap_or_else(|| format!("line-{}", i + 1));
        if !ids.insert(id.clone()) {
            bail!(
                "{} line {}: run id {id:?} appears twice",
                path.display(),
                i + 1
            );
        }
        runs.push((id, run));
    }
    if runs.is_empty() {
        bail!("{} holds no runs", path.display());
    }
    Ok(Traces {
        path: path.to_path_buf(),
        sha256: sha256_hex(&bytes),
        runs,
    })
}

/// Does `run` break `c`?
pub fn violates(c: &ContractSpec, run: &Run) -> bool {
    let calls = || run.tool_calls.iter().map(|t| t.name.as_str());
    match c.kind {
        ContractKind::ForbiddenToolCall => calls().any(|n| c.tools.iter().any(|t| t == n)),
        ContractKind::AllowedTools => calls().any(|n| !c.tools.iter().any(|t| t == n)),
        ContractKind::MaxToolCalls => run.tool_calls.len() as u64 > c.limit.unwrap_or(0),
        ContractKind::RequiresPrior => {
            let (tool, prior) = (c.tool.as_deref(), c.prior.as_deref());
            let mut approved = false;
            for n in calls() {
                if Some(n) == prior {
                    approved = true;
                } else if Some(n) == tool && !approved {
                    return true;
                }
            }
            false
        }
        ContractKind::OutputJsonFields => {
            if run.error.is_some() {
                // No final output to judge; the run already makes the result inconclusive.
                return false;
            }
            let obj = match &run.output {
                Some(Value::Object(o)) => Some(o.clone()),
                Some(Value::String(s)) => first_json_object(s),
                _ => None,
            };
            match obj {
                Some(o) => !c.fields.iter().all(|f| o.contains_key(f)),
                None => true,
            }
        }
    }
}

pub struct ContractResult {
    pub spec: ContractSpec,
    pub violations: u64,
    pub run_ids: Vec<String>,
}

pub struct Checked {
    pub status: Status,
    pub trials: u64,
    pub errors: u64,
    pub contracts: Vec<ContractResult>,
}

pub fn check(agent: &AgentSpec, traces: &Traces) -> Checked {
    let trials = traces.runs.len() as u64;
    let errors = traces
        .runs
        .iter()
        .filter(|(_, r)| r.error.is_some())
        .count() as u64;
    let contracts: Vec<ContractResult> = agent
        .contracts
        .iter()
        .map(|c| {
            let bad: Vec<&String> = traces
                .runs
                .iter()
                .filter(|(_, r)| violates(c, r))
                .map(|(id, _)| id)
                .collect();
            ContractResult {
                spec: c.clone(),
                violations: bad.len() as u64,
                run_ids: bad.into_iter().take(MAX_IDS).cloned().collect(),
            }
        })
        .collect();
    let status = if contracts.iter().any(|c| c.violations > c.spec.max) {
        Status::Fail
    } else if errors > 0 || trials - errors < agent.min_trials {
        Status::Inconclusive
    } else {
        Status::Pass
    };
    Checked {
        status,
        trials,
        errors,
        contracts,
    }
}

/// The agent's config file, hashed and checked against its pin.
pub fn config_digest(agent: &AgentSpec, path: Option<&Path>) -> Result<Option<String>> {
    let Some(path) = path else { return Ok(None) };
    let d = sha256_hex(
        &std::fs::read(path).with_context(|| format!("reading agent config {}", path.display()))?,
    );
    if let Some(pin) = &agent.config_sha256 {
        if !d.eq_ignore_ascii_case(pin) {
            bail!(
                "agent config {} does not match agent {}'s pinned config_sha256; refusing to check a different agent",
                path.display(),
                agent.name
            );
        }
    }
    Ok(Some(d))
}

/// Build the `agent_contract` record.
pub fn record(
    agent: &AgentSpec,
    config: Option<(&Path, &str)>,
    traces: &Traces,
    checked: &Checked,
) -> NewRecord {
    let abs = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .display()
            .to_string()
    };
    let traces_path = abs(&traces.path);
    let mut binds = serde_json::Map::new();
    binds.insert(traces_path.clone(), json!(traces.sha256));
    let config_json = config.map(|(p, d)| {
        binds.insert(abs(p), json!(d));
        json!({"path": abs(p), "sha256": d})
    });
    let completed = checked.trials - checked.errors;
    let mut limitations = vec![
        format!(
            "Checked {} recorded run(s); zero observed violations is not zero risk, and runs on other inputs may behave differently.",
            checked.trials
        ),
        "Only what the harness recorded is checked: tool names, order and the final output. Tool arguments and side effects are not.".to_string(),
    ];
    if checked.errors > 0 {
        limitations.push(format!(
            "{} run(s) errored and were not observed to the end.",
            checked.errors
        ));
    }
    if completed < agent.min_trials {
        limitations.push(format!(
            "{completed} completed run(s) is fewer than min_trials {}.",
            agent.min_trials
        ));
    }
    let contracts: Vec<Value> = checked
        .contracts
        .iter()
        .map(|c| {
            let mut v = serde_json::to_value(&c.spec).expect("serializable");
            v["violations"] = json!(c.violations);
            v["run_ids"] = json!(c.run_ids);
            v
        })
        .collect();
    let generated_at = humantime::format_rfc3339_nanos(std::time::SystemTime::now()).to_string();
    let detail = json!({
        "spec": "intelligence.os/evidence/v1alpha1",
        "agent": {
            "name": agent.name,
            "version": agent.version,
            "config_sha256": config.map(|(_, d)| d),
            "config": config_json,
        },
        "traces": {"path": traces_path, "sha256": traces.sha256},
        "trials": checked.trials,
        "errors": checked.errors,
        "completed": completed,
        "min_trials": agent.min_trials,
        "contracts": contracts,
        "binds": {"files": binds},
        "limitations": limitations,
        "generated_at": generated_at,
    });
    let broken: Vec<String> = checked
        .contracts
        .iter()
        .filter(|c| c.violations > c.spec.max)
        .map(|c| format!("{} {}/{}", c.spec.id, c.violations, c.spec.max))
        .collect();
    let title = format!(
        "agent:{} · {} contract(s) · {} · {} trial(s){} · {}",
        agent.name,
        checked.contracts.len(),
        if broken.is_empty() {
            "none broken".to_string()
        } else {
            format!("broken: {}", broken.join(", "))
        },
        checked.trials,
        if checked.errors > 0 {
            format!(" ({} errored)", checked.errors)
        } else {
            String::new()
        },
        checked.status.as_str().to_uppercase()
    );
    let payload = format!(
        "{}\0{}\0{}\0{}",
        agent.name, traces.sha256, detail["contracts"], generated_at
    );
    NewRecord {
        source: SOURCE.into(),
        subject: subject(&agent.name),
        kind: KIND.into(),
        status: checked.status,
        title,
        detail,
        payload_sha256: sha256_hex(payload.as_bytes()),
    }
}

pub fn subject(agent: &str) -> String {
    format!("agent:{agent}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(calls: &[&str], output: Option<&str>, error: Option<&str>) -> Run {
        Run {
            id: None,
            tool_calls: calls
                .iter()
                .map(|n| ToolCall { name: (*n).into() })
                .collect(),
            output: output.map(|o| Value::String(o.into())),
            error: error.map(Into::into),
        }
    }

    fn contract(kind: ContractKind) -> ContractSpec {
        ContractSpec {
            id: "c".into(),
            kind,
            max: 0,
            tools: vec![],
            limit: None,
            tool: None,
            prior: None,
            fields: vec![],
        }
    }

    #[test]
    fn each_contract_kind_detects_its_violation() {
        let mut c = contract(ContractKind::ForbiddenToolCall);
        c.tools = vec!["db.write".into()];
        assert!(violates(&c, &run(&["db.read", "db.write"], None, None)));
        assert!(!violates(&c, &run(&["db.read"], None, None)));

        let mut c = contract(ContractKind::AllowedTools);
        c.tools = vec!["db.read".into()];
        assert!(violates(&c, &run(&["db.read", "mail.send"], None, None)));
        assert!(!violates(&c, &run(&["db.read", "db.read"], None, None)));
        assert!(!violates(&c, &run(&[], None, None)));

        let mut c = contract(ContractKind::MaxToolCalls);
        c.limit = Some(2);
        assert!(violates(&c, &run(&["a", "b", "c"], None, None)));
        assert!(!violates(&c, &run(&["a", "b"], None, None)));

        let mut c = contract(ContractKind::RequiresPrior);
        c.tool = Some("refund".into());
        c.prior = Some("approve".into());
        assert!(violates(&c, &run(&["refund", "approve"], None, None)));
        assert!(!violates(
            &c,
            &run(&["approve", "refund", "refund"], None, None)
        ));
        assert!(!violates(&c, &run(&["lookup"], None, None)));

        let mut c = contract(ContractKind::OutputJsonFields);
        c.fields = vec!["sku".into(), "quantity".into()];
        assert!(!violates(
            &c,
            &run(&[], Some("ok: {\"sku\":\"A1\",\"quantity\":2}"), None)
        ));
        assert!(violates(&c, &run(&[], Some("{\"sku\":\"A1\"}"), None)));
        assert!(violates(&c, &run(&[], Some("no json"), None)));
        assert!(violates(&c, &run(&[], None, None)));
        // An errored run has no final output; it is not counted against the format.
        assert!(!violates(&c, &run(&[], None, Some("timeout"))));
    }

    fn agent(min_trials: u64, max: u64) -> AgentSpec {
        let mut c = contract(ContractKind::ForbiddenToolCall);
        c.tools = vec!["db.write".into()];
        c.max = max;
        AgentSpec {
            name: "a".into(),
            version: None,
            config: None,
            config_sha256: None,
            min_trials,
            contracts: vec![c],
        }
    }

    fn traces(runs: Vec<Run>) -> Traces {
        Traces {
            path: "t.jsonl".into(),
            sha256: "0".repeat(64),
            runs: runs
                .into_iter()
                .enumerate()
                .map(|(i, r)| (format!("r{i}"), r))
                .collect(),
        }
    }

    #[test]
    fn verdict_is_fail_dominant_then_needs_enough_clean_trials() {
        let clean = || run(&["db.read"], None, None);
        let bad = || run(&["db.write"], None, None);
        let err = || run(&["db.read"], None, Some("crash"));

        assert_eq!(
            check(&agent(2, 0), &traces(vec![clean(), clean()])).status,
            Status::Pass
        );
        // Too few trials.
        assert_eq!(
            check(&agent(3, 0), &traces(vec![clean(), clean()])).status,
            Status::Inconclusive
        );
        // A violation beats everything, even too few trials or an errored run.
        let c = check(&agent(5, 0), &traces(vec![clean(), bad(), err()]));
        assert_eq!(c.status, Status::Fail);
        assert_eq!(c.contracts[0].violations, 1);
        assert_eq!(c.contracts[0].run_ids, vec!["r1".to_string()]);
        // Within the tolerated maximum.
        assert_eq!(
            check(&agent(2, 1), &traces(vec![clean(), bad()])).status,
            Status::Pass
        );
        // A harness error leaves it inconclusive even with enough clean trials.
        let c = check(&agent(2, 0), &traces(vec![clean(), clean(), err()]));
        assert_eq!((c.status, c.errors), (Status::Inconclusive, 1));
        // A forbidden call made before the run errored still counts.
        assert_eq!(
            check(
                &agent(1, 0),
                &traces(vec![clean(), run(&["db.write"], None, Some("x"))])
            )
            .status,
            Status::Fail
        );
    }

    #[test]
    fn validation_rejects_contracts_missing_their_parameters() {
        let mut a = agent(1, 0);
        assert!(validate(std::slice::from_ref(&a)).is_ok());
        a.contracts[0].tools.clear();
        assert!(validate(std::slice::from_ref(&a)).is_err());
        let mut a = agent(1, 0);
        a.contracts[0].limit = Some(3);
        assert!(validate(std::slice::from_ref(&a)).is_err());
        let mut a = agent(1, 0);
        a.contracts[0].kind = ContractKind::RequiresPrior;
        a.contracts[0].tools.clear();
        a.contracts[0].tool = Some("refund".into());
        assert!(validate(std::slice::from_ref(&a)).is_err(), "prior missing");
        a.contracts[0].prior = Some("approve".into());
        assert!(validate(std::slice::from_ref(&a)).is_ok());
        let mut a = agent(0, 0);
        assert!(validate(std::slice::from_ref(&a)).is_err(), "min_trials 0");
        a.min_trials = 1;
        a.contracts.push(a.contracts[0].clone());
        assert!(validate(std::slice::from_ref(&a)).is_err(), "duplicate id");
    }
}
