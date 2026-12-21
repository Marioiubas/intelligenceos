//! The authority-composition contract's synthetic conformance fixtures
//! (`contracts/authority-composition`, proposed, unreviewed, synthetic only).
//!
//! A small reference composer, written from the contract's README and from
//! nothing else, recomputes each fixture's expected decision, reasons and
//! effective obligations. It is a model for the test, not a production
//! interface: nothing in `src/` composes decisions.
//!
//! Negative controls: the composer can be run with one deliberate flaw at a
//! time (`Flaw`). Each flaw breaks one rule of the contract, and the test
//! asserts that at least one fixture then disagrees, so every rule is
//! exercised by some fixture.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const DIR: &str = "contracts/authority-composition";
const VERSION: &str = "contracts.authority-composition/v0";

/// Authentications of fulfilment evidence the contract recognises. None in
/// v0: no evidence format is approved (G-CRYPTO), so no claim is evidence.
const RECOGNISED_AUTHENTICATION: [&str; 0] = [];

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(DIR)
}

fn fixtures() -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = std::fs::read_dir(dir().join("fixtures"))
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, v)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The mandatory authorities of each kind of action (README section 2).
fn required(kind: &str) -> &'static [&'static str] {
    match kind {
        "data-egress" => &["aegisq", "sandbox", "intelligenceos-route"],
        "release-acceptance" => &["codeproof", "intelligenceos-deployment"],
        _ => &[],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Flaw {
    None,
    /// A missing or unanswered mandatory authority is skipped.
    IgnoreMissing,
    /// The least restrictive answer wins.
    LeastRestrictive,
    /// Relaxed modes (observe, Record) count as their outcome.
    TrustRelaxedModes,
    /// Policy digests are not compared with the pinned ones.
    IgnoreDigest,
    /// Only the first answer's obligations are kept.
    FirstObligationsOnly,
    /// Only answers for the final destination are read.
    FinalDestinationOnly,
    /// An obligated decision is executable as soon as it allows.
    ObligatedIsExecutable,
    /// Evidence is accepted without checking what it binds.
    IgnoreEvidenceBinding,
    /// Evidence for some part stands for every part.
    AnyEvidenceCovers,
    /// Conflicting obligations are not looked for.
    IgnoreConflicts,
    /// An answer of any kind (an evidence envelope) counts as a decision.
    EvidenceIsADecision,
    /// Contract versions are not checked.
    IgnoreVersion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Point {
    Allow,
    AllowWithObligations,
    Undecided,
    Deny,
}

/// One answer's lattice point and obligations (README section 3). `None`:
/// the native outcome cannot be mapped.
fn map(authority: &str, a: &Value, flaw: Flaw) -> Option<(Point, Vec<Value>)> {
    let n = &a["native"];
    let at = a["destination"].clone();
    let relaxed = |p: Point| {
        if flaw == Flaw::TrustRelaxedModes {
            p
        } else {
            Point::Deny
        }
    };
    match authority {
        "aegisq" => {
            let enforced = matches!(n["mode"].as_str(), Some("fail-closed" | "transform"));
            let obligations = n["obligations"].as_array()?;
            let point = match n["outcome"].as_str()? {
                "allow" if obligations.is_empty() => Point::Allow,
                "allow-with-transform" | "reroute" => Point::AllowWithObligations,
                "deny" => Point::Deny,
                _ => return None,
            };
            let point = if enforced { point } else { relaxed(point) };
            let mut obl: Vec<Value> = obligations
                .iter()
                .map(|o| {
                    json!({ "kind": "transform", "part": o["part"], "transform": o["kind"],
                            "categories": o["categories"], "from": "aegisq", "at": at })
                })
                .collect();
            if let Some(to) = n["reroute_to"].as_str() {
                obl.push(json!({ "kind": "reroute", "to": to, "from": "aegisq", "at": at }));
            }
            if point != Point::AllowWithObligations {
                obl.clear();
            }
            Some((point, obl))
        }
        "sandbox" => {
            let mode = n["mode"].as_str()?;
            if !["Enforce", "Record", "Shadow", "Audit"].contains(&mode) {
                return None;
            }
            let point = match n["result"].as_str()? {
                "Allow" => Point::Allow,
                "Deny" => Point::Deny,
                _ => return None,
            };
            Some((
                if mode == "Enforce" {
                    point
                } else {
                    relaxed(point)
                },
                vec![],
            ))
        }
        "intelligenceos-route" => {
            if n["routed"] == true {
                let mut obl = vec![];
                if let Some(d) = n["restrict_destinations"].as_array() {
                    obl.push(json!({ "kind": "destination-only", "destinations": d,
                                     "from": authority, "at": at }));
                }
                for e in n["require_evidence"].as_array().into_iter().flatten() {
                    obl.push(
                        json!({ "kind": "evidence", "evidence": e, "from": authority, "at": at }),
                    );
                }
                let point = if obl.is_empty() {
                    Point::Allow
                } else {
                    Point::AllowWithObligations
                };
                Some((point, obl))
            } else if n["http_status"] == 403 && n["error"] == "policy_denied" {
                Some((Point::Deny, vec![]))
            } else {
                None
            }
        }
        "codeproof" => match n["verdict"].as_str()? {
            "Accept" => Some((Point::Allow, vec![])),
            "Block" => Some((Point::Deny, vec![])),
            "Escalate" => Some((Point::Undecided, vec![])),
            _ => None,
        },
        "intelligenceos-deployment" => match n["deployable"].as_bool()? {
            true => Some((Point::Allow, vec![])),
            false => Some((Point::Deny, vec![])),
        },
        _ => None,
    }
}

fn key(v: &Value) -> String {
    v.to_string()
}

/// The destinations the action was bound for, in order, and the final one.
fn chain(f: &Value) -> Vec<String> {
    let mut c: Vec<String> = vec![];
    for e in f["events"].as_array().unwrap() {
        for k in ["destination", "from", "to"] {
            if let Some(d) = e[k].as_str() {
                if !c.iter().any(|x| x == d) {
                    c.push(d.to_string());
                }
            }
        }
    }
    let last = f["events"].as_array().unwrap().last().unwrap();
    let fin = last["to"]
        .as_str()
        .or(last["destination"].as_str())
        .unwrap()
        .to_string();
    c.retain(|d| *d != fin);
    c.push(fin);
    c
}

/// The composer: (decision, executable, reasons, obligations).
fn compose(f: &Value, flaw: Flaw) -> (String, bool, BTreeSet<String>, BTreeSet<String>) {
    let action = &f["action"];
    let req = required(action["kind"].as_str().unwrap());
    let chain = chain(f);
    let fin = chain.last().unwrap().clone();
    let pinned = &f["pinned_policies"];
    let mut reasons = BTreeSet::new();
    let mut points: Vec<Point> = vec![];
    let mut obligations: BTreeMap<String, Value> = BTreeMap::new();
    let mut first_obligations = true;

    // Answers that are decisions of a mandatory authority, at a destination
    // of the chain.
    let answers: Vec<&Value> = f["answers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| req.contains(&a["authority"].as_str().unwrap_or("")))
        .filter(|a| {
            a["kind"].is_null() || a["kind"] == "decision" || flaw == Flaw::EvidenceIsADecision
        })
        .filter(|a| {
            let d = a["destination"].as_str().unwrap_or("");
            if flaw == Flaw::FinalDestinationOnly {
                d == fin
            } else {
                chain.iter().any(|c| c == d)
            }
        })
        .collect();

    // Every mandatory authority answers for the final destination.
    for auth in req {
        let here = answers
            .iter()
            .any(|a| a["authority"] == *auth && a["destination"] == fin.as_str());
        if !here && flaw != Flaw::IgnoreMissing {
            reasons.insert(format!("missing:{auth}@{fin}"));
        }
    }
    for a in &answers {
        let auth = a["authority"].as_str().unwrap();
        let at = format!("{auth}@{}", a["destination"].as_str().unwrap());
        if a["status"] != "answered" {
            if flaw != Flaw::IgnoreMissing {
                reasons.insert(format!("unanswered:{at}"));
            }
            continue;
        }
        if a["contract"] != VERSION && flaw != Flaw::IgnoreVersion {
            reasons.insert(format!("unknown-version:{at}"));
            continue;
        }
        if a["policy_digest"] != pinned[auth] && flaw != Flaw::IgnoreDigest {
            reasons.insert(format!("stale-policy:{at}"));
            continue;
        }
        let Some((point, obl)) = map(auth, a, flaw) else {
            reasons.insert(format!("unmappable:{at}"));
            continue;
        };
        match point {
            Point::Deny => {
                reasons.insert(format!("denied:{at}"));
            }
            Point::Undecided => {
                reasons.insert(format!("undecided:{at}"));
            }
            _ => {}
        }
        points.push(point);
        if flaw != Flaw::FirstObligationsOnly || first_obligations {
            for o in obl {
                obligations.insert(key(&o), o);
            }
            first_obligations = obligations.is_empty();
        }
    }
    if flaw == Flaw::LeastRestrictive && points.contains(&Point::Allow) {
        reasons.retain(|r| !r.starts_with("denied:") && !r.starts_with("undecided:"));
    }

    // Conflicts: one final destination must meet every destination
    // restriction and every reroute.
    let obl: Vec<&Value> = obligations.values().collect();
    let reroutes: BTreeSet<&str> = obl
        .iter()
        .filter(|o| o["kind"] == "reroute")
        .filter_map(|o| o["to"].as_str())
        .collect();
    let allowed: Vec<BTreeSet<&str>> = obl
        .iter()
        .filter(|o| o["kind"] == "destination-only")
        .map(|o| {
            o["destinations"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect()
        })
        .collect();
    let conflict = reroutes.len() > 1
        || reroutes
            .iter()
            .any(|t| allowed.iter().any(|s| !s.contains(t)))
        || (!allowed.is_empty()
            && allowed
                .iter()
                .skip(1)
                .fold(allowed[0].clone(), |acc, s| &acc & s)
                .is_empty());
    if conflict && flaw != Flaw::IgnoreConflicts {
        reasons.insert("obligation-conflict".into());
    } else {
        // Fulfilment.
        let transforms: BTreeSet<String> = obl
            .iter()
            .filter(|o| o["kind"] == "transform")
            .map(|o| {
                format!(
                    "transform:part{}:{}",
                    o["part"],
                    o["transform"].as_str().unwrap()
                )
            })
            .collect();
        for o in &obl {
            match o["kind"].as_str().unwrap() {
                "reroute" => {
                    if o["to"] != fin.as_str() {
                        reasons.insert(format!(
                            "reroute-not-followed:{}",
                            o["to"].as_str().unwrap()
                        ));
                    }
                }
                "destination-only" => {}
                "evidence" => {
                    reasons.insert(format!(
                        "unfulfilled:evidence:{}",
                        o["evidence"].as_str().unwrap()
                    ));
                }
                "transform" => {
                    let (part, kind) = (&o["part"], o["transform"].as_str().unwrap());
                    let id = format!("part{part}:{kind}");
                    let claims: Vec<&Value> = f["fulfilment"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|e| {
                            (e["part"] == *part || flaw == Flaw::AnyEvidenceCovers)
                                && e["kind"] == kind
                        })
                        .collect();
                    let Some(e) = claims.first() else {
                        reasons.insert(format!("unfulfilled:{id}"));
                        continue;
                    };
                    let bound: BTreeSet<String> = e["obligations"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect();
                    let binds = e["request"] == action["request"]
                        && e["policy_digest"] == pinned[o["from"].as_str().unwrap()]
                        && e["final_destination"] == fin.as_str()
                        && e["input_digest"].is_string()
                        && e["output_digest"].is_string()
                        && transforms.is_subset(&bound);
                    if !binds && flaw != Flaw::IgnoreEvidenceBinding {
                        reasons.insert(format!("mismatched:{id}"));
                    } else if !RECOGNISED_AUTHENTICATION
                        .contains(&e["authentication"].as_str().unwrap_or(""))
                        && flaw != Flaw::IgnoreEvidenceBinding
                    {
                        reasons.insert(format!("unauthenticated:{id}"));
                    }
                }
                other => {
                    reasons.insert(format!("unknown-obligation:{other}"));
                }
            }
        }
    }
    if flaw == Flaw::ObligatedIsExecutable {
        reasons.retain(|r| {
            !["unfulfilled:", "unauthenticated:", "mismatched:"]
                .iter()
                .any(|p| r.starts_with(p))
        });
    }
    let decision = if reasons.is_empty() { "allow" } else { "deny" };
    (
        decision.to_string(),
        reasons.is_empty(),
        reasons,
        obligations.keys().cloned().collect(),
    )
}

fn expected(f: &Value) -> (String, bool, BTreeSet<String>, BTreeSet<String>) {
    let e = &f["expected"];
    (
        e["decision"].as_str().unwrap().to_string(),
        e["executable"].as_bool().unwrap(),
        e["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_string())
            .collect(),
        e["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .map(key)
            .collect(),
    )
}

#[test]
fn every_fixture_is_synthetic_documented_and_versioned() {
    let readme = std::fs::read_to_string(dir().join("README.md")).unwrap();
    assert!(readme.contains("proposed, unreviewed, synthetic only"));
    let fx = fixtures();
    assert!(fx.len() >= 19, "{} fixtures", fx.len());
    let mut sources = BTreeSet::new();
    let mut allows = 0;
    for (name, f) in &fx {
        assert_eq!(f["contract"], VERSION, "{name}");
        assert_eq!(f["case"], name.as_str(), "{name}");
        assert_eq!(f["synthetic"], true, "{name}");
        assert!(
            readme.contains(&format!("`{name}.json`")),
            "{name} is documented"
        );
        assert!(
            f["description"].as_str().is_some_and(|d| d.len() > 20),
            "{name}"
        );
        // Only an all-allow fixture is executable, and it has no obligation.
        let (decision, executable, reasons, obligations) = expected(f);
        assert_eq!(executable, decision == "allow", "{name}");
        assert_eq!(reasons.is_empty(), decision == "allow", "{name}");
        if executable {
            allows += 1;
            assert!(
                obligations.is_empty(),
                "{name}: an obligated request is not executable in v0"
            );
        }
        for a in f["answers"].as_array().unwrap() {
            if a["authority"] == "aegisq" && !a["source"].is_null() {
                let s = &a["source"];
                sources.insert((
                    s["commit"].as_str().unwrap().to_string(),
                    s["sha256"].as_str().unwrap().to_string(),
                ));
                assert_eq!(s["file"], "examples/noetform/aegisq-answers.json", "{name}");
            }
        }
    }
    assert_eq!(allows, 1, "one executable fixture, all-allow");
    assert_eq!(
        sources.len(),
        1,
        "every AegisQ answer comes from one pinned AegisQ revision and answers file: {sources:?}"
    );
}

#[test]
fn the_reference_composer_reproduces_every_fixture() {
    for (name, f) in fixtures() {
        assert_eq!(compose(&f, Flaw::None), expected(&f), "{name}");
    }
}

#[test]
fn every_rule_is_exercised_by_some_fixture() {
    let fx = fixtures();
    for flaw in [
        Flaw::IgnoreMissing,
        Flaw::LeastRestrictive,
        Flaw::TrustRelaxedModes,
        Flaw::IgnoreDigest,
        Flaw::FirstObligationsOnly,
        Flaw::FinalDestinationOnly,
        Flaw::ObligatedIsExecutable,
        Flaw::IgnoreEvidenceBinding,
        Flaw::AnyEvidenceCovers,
        Flaw::IgnoreConflicts,
        Flaw::EvidenceIsADecision,
        Flaw::IgnoreVersion,
    ] {
        let caught: Vec<&str> = fx
            .iter()
            .filter(|(_, f)| compose(f, flaw) != expected(f))
            .map(|(n, _)| n.as_str())
            .collect();
        assert!(!caught.is_empty(), "no fixture catches {flaw:?}");
    }
}

#[test]
fn no_flaw_turns_a_deny_fixture_into_an_allow_without_being_caught() {
    // The flawed composers that loosen must loosen something: at least one
    // deny fixture becomes executable under each loosening flaw. Not
    // `IgnoreConflicts`: in the conflicting fixture the reroute is then not
    // followed, which still denies (defence in depth); the per-rule test
    // above still catches it, by its reasons.
    let fx = fixtures();
    for flaw in [
        Flaw::IgnoreMissing,
        Flaw::LeastRestrictive,
        Flaw::TrustRelaxedModes,
        Flaw::IgnoreDigest,
        Flaw::ObligatedIsExecutable,
        Flaw::IgnoreVersion,
    ] {
        assert!(
            fx.iter().any(|(_, f)| !expected(f).1 && compose(f, flaw).1),
            "{flaw:?} loosens no fixture"
        );
    }
}
