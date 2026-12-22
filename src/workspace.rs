//! Workspace discovery and `intelos.toml`.
//!
//! A workspace is a directory with an `.intelos/` folder holding the ledger
//! (`.intelos/ledger.db`) and, optionally, an `intelos.toml` next to it.
//! `intelos` finds it from `--workspace`, `$INTELOS_WORKSPACE`, or by walking
//! up from the current directory, the same way git finds `.git`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::ledger::Ledger;
use crate::posture::Requirement;
use crate::spec::{GatewayConfig, ModelSpec, PolicySpec, ProviderSpec, TaskSpec};

pub const DIR: &str = ".intelos";
pub const LEDGER_FILE: &str = "ledger.db";
pub const CONFIG_FILE: &str = "intelos.toml";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub posture: PostureConfig,
    #[serde(default)]
    pub gate: GateConfig,
    #[serde(default)]
    pub codeproof: CodeproofConfig,
    #[serde(default)]
    pub providers: Vec<ProviderSpec>,
    #[serde(default)]
    pub models: Vec<ModelSpec>,
    #[serde(default)]
    pub tasks: Vec<TaskSpec>,
    #[serde(default)]
    pub policy: PolicySpec,
    #[serde(default)]
    pub gateway: GatewayConfig,
    /// Agents and the behavioural contracts their recorded runs must meet.
    #[serde(default)]
    pub agents: Vec<crate::agent::AgentSpec>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeproofConfig {
    /// Approved codeproof.toml kept outside the verified project (relative to
    /// the workspace root). Reports produced under any other config cannot pass.
    pub approved_config: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostureConfig {
    /// Evidence older than this is inconclusive, e.g. "7d".
    pub max_age: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateConfig {
    /// Requirements checked by `intelos gate` when none are given on the command line.
    #[serde(default)]
    pub require: Vec<String>,
}

impl Config {
    pub fn max_age(&self) -> Result<Option<Duration>> {
        self.posture
            .max_age
            .as_deref()
            .map(parse_duration)
            .transpose()
    }

    pub fn requirements(&self) -> Result<Vec<Requirement>> {
        self.gate.require.iter().map(|r| r.parse()).collect()
    }

    pub fn provider(&self, name: &str) -> Option<&ProviderSpec> {
        self.providers.iter().find(|p| p.name == name)
    }

    pub fn model(&self, name: &str) -> Option<&ModelSpec> {
        self.models.iter().find(|m| m.name == name)
    }

    pub fn task(&self, name: &str) -> Option<&TaskSpec> {
        self.tasks.iter().find(|t| t.name == name)
    }

    pub fn agent(&self, name: &str) -> Option<&crate::agent::AgentSpec> {
        self.agents.iter().find(|a| a.name == name)
    }
}

pub fn parse_duration(s: &str) -> Result<Duration> {
    humantime::parse_duration(s)
        .with_context(|| format!("invalid duration {s:?} (examples: 12h, 7d, 30m)"))
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub config: Config,
}

impl Workspace {
    pub fn ledger_path(&self) -> PathBuf {
        self.root.join(DIR).join(LEDGER_FILE)
    }

    /// `[codeproof] approved_config`, resolved against the workspace root.
    pub fn approved_codeproof_config(&self) -> Option<PathBuf> {
        self.config
            .codeproof
            .approved_config
            .as_ref()
            .map(|p| self.root.join(p))
    }

    /// Resolve a path from intelos.toml against the workspace root.
    pub fn resolve(&self, p: &Path) -> PathBuf {
        self.root.join(p)
    }

    pub fn open_ledger(&self) -> Result<Ledger> {
        Ledger::open(&self.ledger_path())
    }

    /// Locate the workspace: an explicit path, `$INTELOS_WORKSPACE`, or the
    /// nearest ancestor of `cwd` that contains `.intelos/`.
    pub fn find(explicit: Option<&Path>, cwd: &Path) -> Result<Self> {
        let root = match explicit
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("INTELOS_WORKSPACE").map(PathBuf::from))
        {
            Some(p) => {
                if !p.join(DIR).is_dir() {
                    bail!(
                        "{} is not an Intelligence OS workspace (no {DIR}/); run `intelos init {}`",
                        p.display(),
                        p.display()
                    );
                }
                p
            }
            None => cwd
                .ancestors()
                .find(|d| d.join(DIR).is_dir())
                .map(Path::to_path_buf)
                .with_context(|| {
                    format!(
                        "no Intelligence OS workspace in {} or its parents; run `intelos init`",
                        cwd.display()
                    )
                })?,
        };
        Self::load(root)
    }

    fn load(root: PathBuf) -> Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("resolving {}", root.display()))?;
        let cfg_path = root.join(CONFIG_FILE);
        let config = if cfg_path.is_file() {
            let text = std::fs::read_to_string(&cfg_path)?;
            toml::from_str(&text).with_context(|| format!("parsing {}", cfg_path.display()))?
        } else {
            Config::default()
        };
        // Validate eagerly so a typo fails every command, not just `gate`.
        config.max_age()?;
        config.requirements()?;
        crate::spec::validate(
            &config.providers,
            &config.models,
            &config.tasks,
            &config.policy,
        )
        .with_context(|| format!("in {}", cfg_path.display()))?;
        crate::agent::validate(&config.agents)
            .with_context(|| format!("in {}", cfg_path.display()))?;
        Ok(Self { root, config })
    }

    /// Create `.intelos/`, the ledger and a commented `intelos.toml` in `root`.
    /// Existing files are left alone.
    pub fn init(root: &Path) -> Result<(Self, bool)> {
        std::fs::create_dir_all(root.join(DIR))?;
        let ignore = root.join(DIR).join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "# SQLite write-ahead files\n*.db-wal\n*.db-shm\n")?;
        }
        let cfg = root.join(CONFIG_FILE);
        let created_config = !cfg.exists();
        if created_config {
            std::fs::write(&cfg, DEFAULT_CONFIG)?;
        }
        let ws = Self::load(root.to_path_buf())?;
        ws.open_ledger()?;
        Ok((ws, created_config))
    }
}

const DEFAULT_CONFIG: &str = r#"# Intelligence OS workspace configuration.

[posture]
# Evidence older than this counts as inconclusive. Comment out to disable.
max_age = "7d"

[gate]
# What `intelos gate` requires when no --require is given. Each entry is
# SOURCE or SOURCE/SUBJECT, and every matching subject's latest evidence must pass.
# With an empty list the gate is the operational posture: simulation evidence
# (Chronos) counts only when required here or with -r, e.g. "chronos".
require = []
# require = ["codeproof", "neuralsurgeon/gpt-small", "computemesh/nightly-render"]

[codeproof]
# An approved codeproof.toml kept OUTSIDE the project under test. When set,
# `intelos ingest codeproof` runs `codeproof check-proof --config <it>`, so a
# report produced after an agent edited the project's own codeproof.toml
# (its tests, thresholds or test_command) cannot pass.
# approved_config = "policies/codeproof.toml"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_then_find_from_a_subdirectory() {
        let dir = tempfile::tempdir().unwrap();
        let (ws, created) = Workspace::init(dir.path()).unwrap();
        assert!(created);
        assert!(ws.ledger_path().is_file());
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        let found = Workspace::find(None, &sub).unwrap();
        assert_eq!(found.root, ws.root);
        assert_eq!(
            found.config.max_age().unwrap(),
            Some(Duration::from_secs(7 * 86400))
        );
        // A second init keeps the existing config.
        assert!(!Workspace::init(dir.path()).unwrap().1);
    }

    #[test]
    fn bad_config_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        Workspace::init(dir.path()).unwrap();
        std::fs::write(
            dir.path().join(CONFIG_FILE),
            "[gate]\nrequire = [\"Bad Source\"]\n",
        )
        .unwrap();
        assert!(Workspace::find(Some(dir.path()), dir.path()).is_err());
        std::fs::write(dir.path().join(CONFIG_FILE), "[posture]\nmaxage = \"1d\"\n").unwrap();
        assert!(
            Workspace::find(Some(dir.path()), dir.path()).is_err(),
            "unknown keys are errors"
        );
    }
}
