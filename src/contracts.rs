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
    "b1d3ac228ae4dd3769c44abeb454b43ff861d13cde1bc68221472f5cbeb05c27";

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
    title: &str,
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
        chronos_v1(source_name, subject, kind, status, title, detail)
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

type Check = Result<(), String>;

/// Typed access to one JSON object, with the path used in error messages.
/// Each method enforces the matching JSON Schema keyword of
/// `envelope.schema.json` (`required`, `type`, `const`, `enum`, `pattern`,
/// `minLength`, `minimum`).
#[derive(Clone, Copy)]
struct At<'a> {
    map: &'a serde_json::Map<String, Value>,
    path: &'a str,
}

impl<'a> At<'a> {
    fn of(v: &'a Value, path: &'a str) -> Result<Self, String> {
        v.as_object()
            .map(|map| At { map, path })
            .ok_or_else(|| format!("{path} is not an object"))
    }

    fn name(&self, field: &str) -> String {
        format!("{}.{field}", self.path)
    }

    fn get(&self, field: &str) -> Result<&'a Value, String> {
        self.map
            .get(field)
            .ok_or_else(|| format!("{} is missing", self.name(field)))
    }

    fn string(&self, field: &str) -> Result<&'a str, String> {
        self.get(field)?
            .as_str()
            .ok_or_else(|| format!("{} is not a string", self.name(field)))
    }

    fn nonempty(&self, field: &str) -> Result<&'a str, String> {
        let s = self.string(field)?;
        if s.is_empty() {
            return Err(format!("{} is empty", self.name(field)));
        }
        Ok(s)
    }

    fn opt_string(&self, field: &str) -> Check {
        match self.map.get(field) {
            Some(v) if !v.is_string() => Err(format!("{} is not a string", self.name(field))),
            _ => Ok(()),
        }
    }

    fn opt_object(&self, field: &str) -> Check {
        match self.map.get(field) {
            Some(v) if !v.is_object() => Err(format!("{} is not an object", self.name(field))),
            _ => Ok(()),
        }
    }

    fn konst(&self, field: &str, want: &str) -> Check {
        if self.get(field)?.as_str() != Some(want) {
            return Err(format!("{} is not {want:?}", self.name(field)));
        }
        Ok(())
    }

    fn one_of(&self, field: &str, allowed: &[&'static str]) -> Result<&'static str, String> {
        let v = self.get(field)?;
        allowed
            .iter()
            .find(|a| v.as_str() == Some(**a))
            .copied()
            .ok_or_else(|| format!("{} is not one of {allowed:?}", self.name(field)))
    }

    fn object(&self, field: &str) -> Result<At<'a>, String> {
        let v = self.get(field)?;
        v.as_object()
            .map(|map| At {
                map,
                path: self.path,
            })
            .ok_or_else(|| format!("{} is not an object", self.name(field)))
    }

    fn array(&self, field: &str) -> Result<&'a Vec<Value>, String> {
        self.get(field)?
            .as_array()
            .ok_or_else(|| format!("{} is not an array", self.name(field)))
    }

    fn integer(&self, field: &str) -> Result<i128, String> {
        integer(self.get(field)?).ok_or_else(|| format!("{} is not an integer", self.name(field)))
    }

    /// `#/$defs/count`: an integer, at least 0.
    fn count(&self, field: &str) -> Result<u64, String> {
        let n = self.integer(field)?;
        u64::try_from(n).map_err(|_| format!("{} is negative", self.name(field)))
    }

    /// `#/$defs/sha256`.
    fn sha256(&self, field: &str) -> Check {
        if !sha256(self.string(field)?) {
            return Err(format!("{} is not a SHA-256 digest", self.name(field)));
        }
        Ok(())
    }
}

/// A JSON Schema `integer`: any number with no fractional part.
fn integer(v: &Value) -> Option<i128> {
    if let Some(n) = v.as_i64() {
        return Some(n.into());
    }
    if let Some(n) = v.as_u64() {
        return Some(n.into());
    }
    v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i128) // saturates: still an integer, as JSON Schema says
}

/// Every rule of `chronos.simulation-evidence/1`: the schema
/// (`envelope.schema.json`, keyword by keyword), then the run status rules,
/// the title rules, and the cross-field consistency rules the README lists.
fn chronos_v1(
    source_name: &str,
    subject: &str,
    kind: &str,
    status: Status,
    title: &str,
    detail: &Value,
) -> Check {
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
    let (model, name) = match rest.split_once('/') {
        Some((m, n)) if ident(m, 64) && ident(n, 128) => (m, n),
        _ => return Err(format!("subject {subject:?} is not simulation:MODEL/NAME")),
    };
    let kind = match kind {
        RUN => RUN,
        EXPLORATION => EXPLORATION,
        MINIMIZATION => MINIMIZATION,
        other => {
            return Err(format!(
                "kind {other:?} is not one of {RUN}, {EXPLORATION}, {MINIMIZATION}"
            ))
        }
    };
    let d = At::of(detail, "detail")?;
    common(d)?;
    match kind {
        RUN => run(d, status)?,
        _ => info(d, kind, status)?,
    }
    title_rules(title, status)?;
    consistency(d, kind, model, name, title)
}

/// The `detail` properties every kind has.
fn common(d: At) -> Check {
    d.konst("spec", CHRONOS_SIMULATION_EVIDENCE_V1)?;
    d.konst("evidence_class", "simulated result")?;
    d.opt_string("follows")?;
    let b = At {
        path: "detail.bundle",
        ..d.object("bundle")?
    };
    b.one_of("command", &["scenario", "explore", "minimize"])?;
    if !manifest_name(b.string("manifest")?) {
        return Err("detail.bundle.manifest is not a bundle manifest file name".into());
    }
    for f in ["manifest_sha256", "identity_sha256", "results_sha256"] {
        b.sha256(f)?;
    }
    if !b
        .string("verify")?
        .strip_prefix("chronos verify-evidence ")
        .is_some_and(manifest_name)
    {
        return Err("detail.bundle.verify is not a chronos verify-evidence command".into());
    }
    let build = At {
        path: "detail.build",
        ..d.object("build")?
    };
    for f in ["revision", "tree", "sources", "rust"] {
        build.string(f)?;
    }
    build.opt_string("note")?;
    d.nonempty("time")?;
    if !ident(d.string("model")?, 64) {
        return Err("detail.model is not a model identifier".into());
    }
    let limitations = d.array("limitations")?;
    if limitations.is_empty()
        || !limitations
            .iter()
            .all(|l| l.as_str().is_some_and(|s| !s.is_empty()))
    {
        return Err("detail.limitations is empty or holds a non-text item".into());
    }
    d.opt_object("binds")
}

/// A run: its fields, then its status, which follows from its invariants and
/// its build exactly as Chronos computes it (Chronos ADR-0050).
fn run(d: At, status: Status) -> Check {
    if d.get("bundle")?.get("command").and_then(Value::as_str) != Some("scenario") {
        return Err(format!("a {RUN} comes from a scenario bundle"));
    }
    if status == Status::Info {
        return Err(format!("a {RUN} carries a verdict, but its status is info"));
    }
    let sc = At {
        path: "detail.scenario",
        ..d.object("scenario")?
    };
    if !ident(sc.string("name")?, 128) {
        return Err("detail.scenario.name is not a scenario identifier".into());
    }
    sc.opt_string("catalog")?;
    sc.nonempty("file")?;
    sc.sha256("sha256")?;
    sc.integer("seed")?;
    d.object("threshold")?;
    let inv = At {
        path: "detail.invariants",
        ..d.object("invariants")
            .map_err(|_| "detail.invariants is missing its counts")?
    };
    let verdict = inv.one_of("verdict", &["pass", "fail"]);
    let counts = (
        inv.count("passed"),
        inv.count("failed"),
        inv.count("not_exercised"),
        inv.count("hypotheses_failed"),
    );
    let (Ok(passed), Ok(failed), Ok(_), Ok(_)) = counts else {
        return Err(format!(
            "detail.invariants is missing its counts ({})",
            [
                counts.0.err(),
                counts.1.err(),
                counts.2.err(),
                counts.3.err()
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("; ")
        ));
    };
    let verdict = verdict?;
    for (i, f) in inv.array("failing")?.iter().enumerate() {
        let path = format!("detail.invariants.failing[{i}]");
        let e = At::of(f, &path)?;
        e.nonempty("id")?;
        e.one_of("kind", &["invariant", "hypothesis"])?;
        if e.integer("violations")? < 1 {
            return Err(format!("{path}.violations is below 1"));
        }
        let first = e.get("first")?;
        if !(first.is_string() || first.is_null()) {
            return Err(format!("{path}.first is neither text nor null"));
        }
    }
    let tr = At {
        path: "detail.trace",
        ..d.object("trace")?
    };
    tr.nonempty("file")?;
    tr.sha256("sha256")?;
    tr.count("events")?;
    d.nonempty("replay")?;

    let want_verdict = if failed > 0 { "fail" } else { "pass" };
    if verdict != want_verdict {
        return Err(format!(
            "detail.invariants.verdict is {verdict} but {failed} invariant(s) failed"
        ));
    }
    let build = d.get("build")?;
    let rev = build.get("revision").and_then(Value::as_str).unwrap_or("");
    let rebuildable = build.get("tree").and_then(Value::as_str) == Some("clean")
        && rev.len() == 40
        && rev.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    match status {
        Status::Fail if failed == 0 => Err("its status is fail but no invariant failed".into()),
        Status::Pass | Status::Inconclusive if failed > 0 => Err(format!(
            "its status is {status} but {failed} invariant(s) failed"
        )),
        Status::Pass if passed == 0 => {
            Err("its status is pass but no invariant was exercised".into())
        }
        Status::Pass if !rebuildable => {
            Err("its status is pass but it was not built from a clean, known revision".into())
        }
        Status::Inconclusive if passed > 0 && rebuildable => Err(
            "its status is inconclusive but an invariant held, none failed, and the build is clean: Chronos reports that as pass"
                .into(),
        ),
        _ => Ok(()),
    }
}

/// Explorations and minimizations: their fields, and status info.
fn info(d: At, kind: &str, status: Status) -> Check {
    let want = if kind == EXPLORATION {
        "explore"
    } else {
        "minimize"
    };
    if d.get("bundle")?.get("command").and_then(Value::as_str) != Some(want) {
        return Err(format!("a {kind} comes from an {want} bundle"));
    }
    if status != Status::Info {
        return Err(format!(
            "a {kind} is informational, but its status is {status}"
        ));
    }
    if kind == EXPLORATION {
        d.object("space")?;
        d.object("explored")?;
        d.array("cells")?;
        d.array("kept")?;
    } else {
        d.object("from")?;
        d.object("to")?;
        d.string("target")?;
        d.integer("seed")?;
        d.count("candidates")?;
        d.count("kept")?;
    }
    Ok(())
}

/// The title states the status and ends with the simulation disclaimer.
fn title_rules(title: &str, status: Status) -> Check {
    if !title.ends_with(" · simulated, not observed") {
        return Err(
            "its title does not end with the disclaimer \"simulated, not observed\"".into(),
        );
    }
    let word = status_word(status);
    if !title.starts_with(&format!("Chronos {word} · ")) {
        return Err(format!("its title does not begin \"Chronos {word} · \""));
    }
    Ok(())
}

fn status_word(status: Status) -> &'static str {
    match status {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        Status::Inconclusive => "INCONCLUSIVE",
        Status::Info => "INFO",
    }
}

/// Cross-field rules JSON Schema cannot express (README, "Consistency").
/// Every message starts with "inconsistent:" so the differential test can
/// tell them from schema rules.
fn consistency(d: At, kind: &str, model: &str, name: &str, title: &str) -> Check {
    let bad = |why: String| Err(format!("inconsistent: {why}"));
    let detail_model = d.string("model")?;
    if detail_model != model {
        return bad(format!(
            "detail.model {detail_model:?} is not the subject's model {model:?}"
        ));
    }
    let b = d.get("bundle")?;
    let command = b.get("command").and_then(Value::as_str).unwrap_or_default();
    let manifest = b
        .get("manifest")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let want = format!("{name}-{command}-evidence.json");
    if manifest != want {
        return bad(format!(
            "detail.bundle.manifest {manifest:?} is not {want:?}, the subject's bundle"
        ));
    }
    if b.get("verify").and_then(Value::as_str)
        != Some(&format!("chronos verify-evidence {manifest}"))
    {
        return bad("detail.bundle.verify does not name detail.bundle.manifest".into());
    }
    let what = match kind {
        RUN => "simulation",
        EXPLORATION => "exploration",
        _ => "minimization",
    };
    let after_status = title.split_once(" · ").map_or("", |(_, r)| r);
    let want = format!("{what} of {model} · {name} · ");
    if !after_status.starts_with(&want) {
        return bad(format!(
            "the title does not name the {what} of {model} · {name}"
        ));
    }
    if kind != RUN {
        return Ok(());
    }
    let sc = d.get("scenario")?;
    if sc.get("name").and_then(Value::as_str) != Some(name) {
        return bad("detail.scenario.name is not the subject's name".into());
    }
    let seed = sc.get("seed").and_then(integer).unwrap_or_default();
    if !title.contains(&format!(" · seed {seed} · ")) {
        return bad(format!("the title does not state seed {seed}"));
    }
    let inv = d.get("invariants")?;
    let n = |f: &str| inv.get(f).and_then(integer).unwrap_or_default();
    let failing = inv
        .get("failing")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let of_kind = |k: &str| {
        failing
            .iter()
            .filter(|f| f.get("kind").and_then(Value::as_str) == Some(k))
            .count() as i128
    };
    if of_kind("invariant") != n("failed") {
        return bad(format!(
            "detail.invariants.failing lists {} failing invariant(s) but failed is {}",
            of_kind("invariant"),
            n("failed")
        ));
    }
    if of_kind("hypothesis") != n("hypotheses_failed") {
        return bad(format!(
            "detail.invariants.failing lists {} failing hypothesis(es) but hypotheses_failed is {}",
            of_kind("hypothesis"),
            n("hypotheses_failed")
        ));
    }
    let mut ids: Vec<&str> = failing
        .iter()
        .filter_map(|f| f.get("id").and_then(Value::as_str))
        .collect();
    ids.sort_unstable();
    if ids.windows(2).any(|w| w[0] == w[1]) {
        return bad("detail.invariants.failing lists a check twice".into());
    }
    Ok(())
}

fn manifest_name(s: &str) -> bool {
    s.strip_suffix("-evidence.json")
        .is_some_and(|stem| !stem.is_empty() && !stem.contains(['/', '\\']))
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
            &rec.title,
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
            "a CodeProof verification",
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
            v["title"].as_str().unwrap(),
            &v["detail"],
        );
        assert_eq!(got.group, Group::Operational);
        assert!(got.contract_error.unwrap().contains("not a contract"));
    }
}
