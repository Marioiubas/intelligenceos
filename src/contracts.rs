//! Integration contracts that place evidence in a posture group.
//!
//! Posture has two groups ([`Group`]): *operational* evidence about the real
//! system, and *simulation* evidence about a model of it (research results
//! such as Chronos's seeded runs). Only operational evidence decides the
//! operational verdict; a passing simulation never makes it pass, and a failing
//! simulation never makes it fail. Simulation evidence keeps its own verdict.
//!
//! A record is placed in the simulation group **only** when it satisfies a
//! contract listed in `contracts/MANIFEST.json`: the contract's owning source,
//! its kinds, its `detail.spec`, its structure and its status rules. There is
//! no configuration and no label a producer can set to opt out of the
//! operational verdict. A record that *claims* a contract (its source owns
//! one, its `detail.spec` names one, or its subject starts with
//! `simulation:`) but does not satisfy it stays operational and carries a
//! [`Classification::contract_error`]; such an entry can only make the
//! operational verdict fail or be inconclusive, never pass, so a malformed
//! claim cannot hide a failure or manufacture a pass.
//!
//! The rules below implement `contracts/chronos/simulation-evidence/1`
//! (schema digest pinned in [`CHRONOS_SIMULATION_EVIDENCE_V1_SCHEMA_SHA256`]).
//! Chronos owns the contract's meaning; this module is its consumer.

use serde::Serialize;
use serde_json::Value;

use crate::evidence::{source, Status};

/// The posture group an entry counts toward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Evidence about the real system. Decides the operational verdict.
    Operational,
    /// Simulated or research evidence satisfying a registered contract.
    /// Visible with its own verdict; never part of the operational verdict.
    Simulation,
}

impl Group {
    pub fn as_str(self) -> &'static str {
        match self {
            Group::Operational => "operational",
            Group::Simulation => "simulation",
        }
    }
}

impl std::fmt::Display for Group {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Contract id of Chronos's simulation evidence (`detail.spec`).
pub const CHRONOS_SIMULATION_EVIDENCE_V1: &str = "chronos.simulation-evidence/1";

/// SHA-256 of `contracts/chronos/simulation-evidence/1/envelope.schema.json`,
/// the schema these rules implement. A test fails when the file and this pin
/// disagree, so the schema cannot change without a reviewed change here.
pub const CHRONOS_SIMULATION_EVIDENCE_V1_SCHEMA_SHA256: &str =
    "e207f64bf9f094981e9e3906f1a519fef099279d774408c2d55d438e25328cfe";

/// Every contract this build recognises: (contract id, owning source).
pub const CONTRACTS: &[(&str, &str)] = &[(CHRONOS_SIMULATION_EVIDENCE_V1, source::CHRONOS)];

const RUN: &str = "simulation_run";
const EXPLORATION: &str = "simulation_exploration";
const MINIMIZATION: &str = "simulation_minimization";

/// Where a record counts, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Classification {
    pub group: Group,
    /// The contract the record satisfies (simulation) or claims (operational
    /// with an error).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<&'static str>,
    /// Set when the record claims a contract it does not satisfy. The record
    /// then stays operational and can never count as a pass there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_error: Option<String>,
}

impl Classification {
    fn operational() -> Self {
        Self {
            group: Group::Operational,
            contract: None,
            contract_error: None,
        }
    }

    /// The status this entry contributes to its group's verdict: the
    /// effective status, except that a contract error turns a pass into
    /// inconclusive (a fail stays a fail).
    pub fn counted(&self, effective: Status) -> Status {
        if self.contract_error.is_some() {
            Status::combine(effective, Status::Inconclusive)
        } else {
            effective
        }
    }
}

/// Place one record in a group. `status` is the status as recorded.
pub fn classify(
    source_name: &str,
    subject: &str,
    kind: &str,
    status: Status,
    detail: &Value,
) -> Classification {
    let spec = detail.get("spec").and_then(Value::as_str);
    let claims_chronos = source_name == source::CHRONOS
        || spec == Some(CHRONOS_SIMULATION_EVIDENCE_V1)
        || subject.starts_with("simulation:");
    let claims_unknown = spec
        .is_some_and(|s| s.starts_with("chronos.") && !CONTRACTS.iter().any(|(id, _)| *id == s));
    if !claims_chronos && !claims_unknown {
        return Classification::operational();
    }
    let checked = if claims_unknown && source_name == source::CHRONOS {
        Err(format!(
            "detail.spec {:?} is not a contract this intelos recognises",
            spec.unwrap_or_default()
        ))
    } else {
        chronos_v1(source_name, subject, kind, status, detail)
    };
    match checked {
        Ok(()) => Classification {
            group: Group::Simulation,
            contract: Some(CHRONOS_SIMULATION_EVIDENCE_V1),
            contract_error: None,
        },
        Err(why) => Classification {
            group: Group::Operational,
            contract: Some(CHRONOS_SIMULATION_EVIDENCE_V1),
            contract_error: Some(format!(
                "claims {CHRONOS_SIMULATION_EVIDENCE_V1} but {why}; counted as operational evidence that cannot pass"
            )),
        },
    }
}

/// The rules of `chronos.simulation-evidence/1`
/// (contracts/chronos/simulation-evidence/1/README.md, "Rules").
fn chronos_v1(
    source_name: &str,
    subject: &str,
    kind: &str,
    status: Status,
    d: &Value,
) -> Result<(), String> {
    if source_name != source::CHRONOS {
        return Err(format!(
            "its source is {source_name:?}; only source \"chronos\" may use this contract"
        ));
    }
    let Some(rest) = subject.strip_prefix("simulation:") else {
        return Err(format!(
            "subject {subject:?} does not start with \"simulation:\""
        ));
    };
    match rest.split_once('/') {
        Some((model, name)) if ident(model, 64) && ident(name, 128) => {}
        _ => return Err(format!("subject {subject:?} is not simulation:MODEL/NAME")),
    }
    let text = |path: &str| d.pointer(path).and_then(Value::as_str);
    if text("/spec") != Some(CHRONOS_SIMULATION_EVIDENCE_V1) {
        return Err(format!(
            "detail.spec is not {CHRONOS_SIMULATION_EVIDENCE_V1:?}"
        ));
    }
    if text("/evidence_class") != Some("simulated result") {
        return Err("detail.evidence_class is not \"simulated result\"".into());
    }
    for field in ["manifest_sha256", "identity_sha256", "results_sha256"] {
        if !text(&format!("/bundle/{field}")).is_some_and(sha256) {
            return Err(format!("detail.bundle.{field} is not a SHA-256 digest"));
        }
    }
    let manifest = text("/bundle/manifest").unwrap_or_default();
    if !manifest.ends_with("-evidence.json") || manifest.contains(['/', '\\']) {
        return Err("detail.bundle.manifest is not a bundle manifest file name".into());
    }
    for field in ["revision", "tree", "sources", "rust"] {
        if text(&format!("/build/{field}")).is_none() {
            return Err(format!("detail.build.{field} is missing"));
        }
    }
    if text("/model").is_none_or(str::is_empty) {
        return Err("detail.model is missing".into());
    }
    if text("/time").is_none() {
        return Err("detail.time is missing".into());
    }
    if !d
        .get("limitations")
        .and_then(Value::as_array)
        .is_some_and(|l| !l.is_empty() && l.iter().all(Value::is_string))
    {
        return Err("detail.limitations is missing or empty".into());
    }
    let command = text("/bundle/command").unwrap_or_default();
    match kind {
        RUN => {
            if command != "scenario" {
                return Err(format!(
                    "a {RUN} comes from a scenario bundle, not {command:?}"
                ));
            }
            run_rules(status, d)
        }
        EXPLORATION | MINIMIZATION => {
            let (want, fields): (&str, &[&str]) = if kind == EXPLORATION {
                ("explore", &["space", "explored", "cells", "kept"])
            } else {
                (
                    "minimize",
                    &["from", "to", "target", "seed", "candidates", "kept"],
                )
            };
            if command != want {
                return Err(format!(
                    "a {kind} comes from an {want} bundle, not {command:?}"
                ));
            }
            if let Some(f) = fields.iter().find(|f| d.get(**f).is_none()) {
                return Err(format!("detail.{f} is missing"));
            }
            if status != Status::Info {
                return Err(format!(
                    "a {kind} is informational, but its status is {status}"
                ));
            }
            Ok(())
        }
        other => Err(format!(
            "kind {other:?} is not one of {RUN}, {EXPLORATION}, {MINIMIZATION}"
        )),
    }
}

/// A run's status follows from its invariants and its build, as Chronos
/// computes it (Chronos ADR-0050): fail exactly when an invariant failed;
/// pass only with no failed and at least one exercised invariant from a
/// clean, rebuildable build.
fn run_rules(status: Status, d: &Value) -> Result<(), String> {
    let count = |f: &str| {
        d.pointer(&format!("/invariants/{f}"))
            .and_then(Value::as_u64)
    };
    let (Some(passed), Some(failed), Some(_), Some(_)) = (
        count("passed"),
        count("failed"),
        count("not_exercised"),
        count("hypotheses_failed"),
    ) else {
        return Err("detail.invariants is missing its counts".into());
    };
    if !d
        .pointer("/invariants/failing")
        .is_some_and(Value::is_array)
    {
        return Err("detail.invariants.failing is missing".into());
    }
    for (path, what) in [
        ("/scenario/sha256", "detail.scenario.sha256"),
        ("/trace/sha256", "detail.trace.sha256"),
    ] {
        if !d.pointer(path).and_then(Value::as_str).is_some_and(sha256) {
            return Err(format!("{what} is not a SHA-256 digest"));
        }
    }
    match status {
        Status::Info => return Err(format!("a {RUN} carries a verdict, but its status is info")),
        Status::Fail if failed == 0 => {
            return Err("its status is fail but no invariant failed".into())
        }
        Status::Pass | Status::Inconclusive if failed > 0 => {
            return Err(format!(
                "its status is {status} but {failed} invariant(s) failed"
            ))
        }
        Status::Pass if passed == 0 => {
            return Err("its status is pass but no invariant was exercised".into())
        }
        _ => {}
    }
    if status == Status::Pass {
        let rev = d
            .pointer("/build/revision")
            .and_then(Value::as_str)
            .unwrap_or("");
        let clean = d.pointer("/build/tree").and_then(Value::as_str) == Some("clean");
        let hex40 = rev.len() == 40 && rev.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !clean || !hex40 {
            return Err(
                "its status is pass but it was not built from a clean, known revision".into(),
            );
        }
    }
    Ok(())
}

fn ident(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::{sha256_hex, Envelope};
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn manifest() -> Value {
        let raw = std::fs::read(root().join("contracts/MANIFEST.json")).unwrap();
        serde_json::from_slice(&raw).unwrap()
    }

    fn chronos() -> Value {
        manifest()["contracts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == CHRONOS_SIMULATION_EVIDENCE_V1)
            .cloned()
            .expect("the Chronos contract is in contracts/MANIFEST.json")
    }

    fn digest(path: &Path) -> String {
        sha256_hex(&std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
    }

    fn classify_file(path: &Path) -> Result<Classification, String> {
        let raw = std::fs::read(path).unwrap();
        let env: Envelope = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let rec = env.into_record(&raw).map_err(|e| e.to_string())?;
        Ok(classify(
            &rec.source,
            &rec.subject,
            &rec.kind,
            rec.status,
            &rec.detail,
        ))
    }

    #[test]
    fn every_digest_in_the_manifest_matches_its_file() {
        let m = manifest();
        for c in m["contracts"].as_array().unwrap() {
            for section in ["files", "extends"] {
                for (path, want) in c[section].as_object().unwrap() {
                    assert_eq!(
                        digest(&root().join(path)),
                        want.as_str().unwrap(),
                        "{path} changed without its pin in contracts/MANIFEST.json"
                    );
                }
            }
            for (path, want) in c["fixtures"]["valid"].as_object().unwrap() {
                assert_eq!(digest(&root().join(path)), want.as_str().unwrap(), "{path}");
            }
            for (path, want) in c["fixtures"]["invalid"].as_object().unwrap() {
                assert_eq!(
                    digest(&root().join(path)),
                    want["sha256"].as_str().unwrap(),
                    "{path}"
                );
            }
        }
    }

    #[test]
    fn the_consumer_pins_the_schema_it_implements() {
        let c = chronos();
        let schema = c["schema"].as_str().unwrap();
        assert!(
            c["files"].get(schema).is_some(),
            "the schema is pinned in files"
        );
        assert_eq!(
            digest(&root().join(schema)),
            CHRONOS_SIMULATION_EVIDENCE_V1_SCHEMA_SHA256,
            "the schema changed: review the rules in src/contracts.rs, then update the pin"
        );
        assert_eq!(c["owner"], "chronos");
        assert_eq!(c["posture_group"], "simulation");
    }

    #[test]
    fn every_valid_fixture_is_simulation_evidence() {
        let c = chronos();
        let valid = c["fixtures"]["valid"].as_object().unwrap();
        assert!(valid.len() >= 3);
        for path in valid.keys() {
            let got = classify_file(&root().join(path)).unwrap();
            assert_eq!(got.group, Group::Simulation, "{path}: {got:?}");
            assert_eq!(got.contract, Some(CHRONOS_SIMULATION_EVIDENCE_V1));
            assert_eq!(got.contract_error, None, "{path}");
        }
    }

    #[test]
    fn every_invalid_fixture_is_refused_or_stays_operational_with_its_reason() {
        let c = chronos();
        let invalid = c["fixtures"]["invalid"].as_object().unwrap();
        assert!(invalid.len() >= 10);
        for (path, want) in invalid {
            let reason = want["reason"].as_str().unwrap();
            match (
                want["outcome"].as_str().unwrap(),
                classify_file(&root().join(path)),
            ) {
                ("refused", Err(e)) => assert!(e.contains(reason), "{path}: {e}"),
                ("operational", Ok(got)) => {
                    assert_eq!(got.group, Group::Operational, "{path}");
                    let err = got
                        .contract_error
                        .clone()
                        .unwrap_or_else(|| panic!("{path}: no error"));
                    assert!(err.contains(reason), "{path}: {err}");
                    assert_eq!(got.counted(Status::Pass), Status::Inconclusive);
                    assert_eq!(got.counted(Status::Fail), Status::Fail);
                }
                (outcome, got) => panic!("{path}: expected {outcome}, got {got:?}"),
            }
        }
    }

    #[test]
    fn records_that_claim_nothing_are_operational() {
        let got = classify(
            "codeproof",
            "api",
            "verification",
            Status::Fail,
            &serde_json::json!({"git_commit": "abc"}),
        );
        assert_eq!(got, Classification::operational());
        assert_eq!(got.counted(Status::Pass), Status::Pass);
    }

    #[test]
    fn an_unknown_chronos_contract_version_is_not_trusted() {
        let raw = std::fs::read(
            root().join(
                "contracts/chronos/simulation-evidence/1/fixtures/valid/computemesh-partition-scenario-envelope.json",
            ),
        )
        .unwrap();
        let mut v: Value = serde_json::from_slice(&raw).unwrap();
        v["detail"]["spec"] = "chronos.simulation-evidence/2".into();
        let got = classify(
            "chronos",
            v["subject"].as_str().unwrap(),
            "simulation_run",
            Status::Pass,
            &v["detail"],
        );
        assert_eq!(got.group, Group::Operational);
        assert!(got.contract_error.unwrap().contains("not a contract"));
    }
}
