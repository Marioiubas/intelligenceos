//! Differential test: the consumer in `src/contracts.rs` against the canonical
//! schema of `chronos.simulation-evidence/1`, checked by an independent
//! JSON Schema 2020-12 validator (the `jsonschema` crate, a dev-dependency).
//!
//! Every valid fixture is mutated systematically: each field removed, each
//! value replaced by values of other types and by nearby invalid values, an
//! unknown field added to each object, and every combination of kind,
//! status, invariant counts, verdict and build tree (with the title both left
//! alone and rewritten to match the status). For every mutant:
//!
//! 1. **The consumer is never looser than the schema.** A mutant the schema
//!    rejects is refused at ingest or kept operational with a contract error,
//!    and then counts as fail or inconclusive, never as a pass.
//! 2. **The consumer is stricter only by its documented consistency rules.** A
//!    mutant the schema accepts is simulation evidence unless it breaks a
//!    cross-field rule (README, "Consistency"), whose errors start with
//!    "inconsistent:".
//!
//! Run with `cargo test --test contract_differential -- --nocapture` to see
//! the counts.

use std::path::PathBuf;

use intelligenceos::contracts::{classify, Group};
use intelligenceos::evidence::{Envelope, Status};
use serde_json::{json, Value};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

const DIR: &str = "contracts/chronos/simulation-evidence/1";

fn schema() -> jsonschema::Validator {
    let raw = std::fs::read(root().join(DIR).join("envelope.schema.json")).unwrap();
    let schema: Value = serde_json::from_slice(&raw).unwrap();
    jsonschema::draft202012::new(&schema).expect("the contract schema compiles")
}

fn valid_fixtures() -> Vec<(String, Value)> {
    let mut out = vec![];
    let dir = root().join(DIR).join("fixtures/valid");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    for path in names {
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        out.push((path.file_name().unwrap().to_string_lossy().into_owned(), v));
    }
    assert!(out.len() >= 9, "the valid fixtures are present");
    out
}

#[derive(Clone, Debug)]
enum Seg {
    Key(String),
    Index(usize),
}

fn paths(v: &Value, here: &mut Vec<Seg>, out: &mut Vec<Vec<Seg>>) {
    match v {
        Value::Object(m) => {
            for (k, c) in m {
                here.push(Seg::Key(k.clone()));
                out.push(here.clone());
                paths(c, here, out);
                here.pop();
            }
        }
        Value::Array(a) => {
            for (i, c) in a.iter().enumerate() {
                here.push(Seg::Index(i));
                out.push(here.clone());
                paths(c, here, out);
                here.pop();
            }
        }
        _ => {}
    }
}

fn parent_mut<'a>(v: &'a mut Value, path: &[Seg]) -> &'a mut Value {
    let mut cur = v;
    for s in &path[..path.len() - 1] {
        cur = match s {
            Seg::Key(k) => cur.get_mut(k).unwrap(),
            Seg::Index(i) => cur.get_mut(*i).unwrap(),
        };
    }
    cur
}

fn set(v: &Value, path: &[Seg], new: Value) -> Value {
    let mut m = v.clone();
    let p = parent_mut(&mut m, path);
    match path.last().unwrap() {
        Seg::Key(k) => p[k.as_str()] = new,
        Seg::Index(i) => p[*i] = new,
    }
    m
}

fn remove(v: &Value, path: &[Seg]) -> Value {
    let mut m = v.clone();
    let p = parent_mut(&mut m, path);
    match path.last().unwrap() {
        Seg::Key(k) => {
            p.as_object_mut().unwrap().remove(k);
        }
        Seg::Index(i) => {
            p.as_array_mut().unwrap().remove(*i);
        }
    }
    m
}

fn get<'a>(v: &'a Value, path: &[Seg]) -> &'a Value {
    let mut cur = v;
    for s in path {
        cur = match s {
            Seg::Key(k) => &cur[k.as_str()],
            Seg::Index(i) => &cur[*i],
        };
    }
    cur
}

/// Replacement values for one node: other types, and nearby values of its own type.
fn replacements(old: &Value) -> Vec<Value> {
    let mut r = vec![
        Value::Null,
        json!(true),
        json!(0),
        json!(1),
        json!(-1),
        json!(2.5),
        json!(1.0),
        json!(""),
        json!("x"),
        json!([]),
        json!({}),
        json!(["x"]),
    ];
    match old {
        Value::String(s) => {
            r.push(json!(s.to_uppercase()));
            r.push(json!(format!("{s}/x")));
            r.push(json!(format!("x{s}")));
            r.push(json!(s
                .chars()
                .take(s.chars().count() / 2)
                .collect::<String>()));
        }
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                r.push(json!(i + 1));
                r.push(json!(i - 1));
                r.push(json!(i.to_string()));
            }
        }
        Value::Array(a) => {
            r.push(json!([Value::Null]));
            if let Some(first) = a.first() {
                r.push(Value::Array(vec![first.clone(), first.clone()]));
            }
        }
        Value::Object(_) => {}
        _ => {}
    }
    r
}

fn word(status: &str) -> &'static str {
    match status {
        "pass" => "PASS",
        "fail" => "FAIL",
        "inconclusive" => "INCONCLUSIVE",
        _ => "INFO",
    }
}

/// The same title with its status word replaced.
fn retitle(v: &Value, status: &str) -> Value {
    let t = v["title"].as_str().unwrap_or("");
    let rest = t.split_once(" · ").map_or("", |(_, r)| r);
    let mut m = v.clone();
    m["title"] = json!(format!("Chronos {} · {rest}", word(status)));
    m
}

fn mutants(base: &Value) -> Vec<(String, Value)> {
    let mut out = vec![("unchanged".to_string(), base.clone())];
    let mut all = vec![];
    paths(base, &mut vec![], &mut all);
    for path in &all {
        let label = format!("{path:?}");
        out.push((format!("remove {label}"), remove(base, path)));
        for r in replacements(get(base, path)) {
            out.push((format!("{label} = {r}"), set(base, path, r)));
        }
    }
    // An unknown field in every object, the envelope itself included.
    let mut objects = vec![vec![]];
    objects.extend(all.iter().filter(|p| get(base, p).is_object()).cloned());
    for path in objects {
        let mut m = base.clone();
        let o = if path.is_empty() {
            &mut m
        } else {
            let p = parent_mut(&mut m, &path);
            match path.last().unwrap() {
                Seg::Key(k) => p.get_mut(k.as_str()).unwrap(),
                Seg::Index(i) => p.get_mut(*i).unwrap(),
            }
        };
        o.as_object_mut()
            .unwrap()
            .insert("zz_unknown".into(), json!(1));
        out.push((format!("unknown field in {path:?}"), m));
    }
    // Contradictory and consistent combinations of kind, status, counts,
    // verdict and build, each with the title as is and rewritten.
    let statuses = ["pass", "fail", "inconclusive", "info"];
    for kind in [
        "simulation_run",
        "simulation_exploration",
        "simulation_minimization",
    ] {
        for status in statuses {
            let mut m = base.clone();
            m["kind"] = json!(kind);
            m["status"] = json!(status);
            out.push((format!("{kind}/{status}"), m.clone()));
            out.push((format!("{kind}/{status} retitled"), retitle(&m, status)));
        }
    }
    if base["kind"] == "simulation_run" {
        for failed in [0, 1, 2] {
            for passed in [0, 1] {
                for tree in ["clean", "dirty"] {
                    for verdict in ["pass", "fail"] {
                        for status in statuses {
                            let mut m = base.clone();
                            let d = &mut m["detail"];
                            d["invariants"]["failed"] = json!(failed);
                            d["invariants"]["passed"] = json!(passed);
                            d["invariants"]["verdict"] = json!(verdict);
                            d["build"]["tree"] = json!(tree);
                            m["status"] = json!(status);
                            let label = format!(
                                "failed={failed} passed={passed} {tree} {verdict} {status}"
                            );
                            out.push((label.clone(), m.clone()));
                            out.push((format!("{label} retitled"), retitle(&m, status)));
                        }
                    }
                }
            }
        }
    }
    out
}

struct Outcome {
    simulation: bool,
    /// The status the entry contributes, given its recorded status.
    counted: Option<Status>,
    why: String,
}

fn consume(v: &Value) -> Outcome {
    let raw = serde_json::to_vec(v).unwrap();
    let env: Envelope = match serde_json::from_slice(&raw) {
        Ok(e) => e,
        Err(e) => {
            return Outcome {
                simulation: false,
                counted: None,
                why: format!("refused: {e}"),
            }
        }
    };
    let rec = match env.into_record(&raw) {
        Ok(r) => r,
        Err(e) => {
            return Outcome {
                simulation: false,
                counted: None,
                why: format!("refused: {e}"),
            }
        }
    };
    let c = classify(
        &rec.source,
        &rec.subject,
        &rec.kind,
        rec.status,
        &rec.title,
        &rec.detail,
    );
    Outcome {
        simulation: c.group == Group::Simulation,
        counted: Some(c.counted(rec.status)),
        why: c.contract_error.unwrap_or_default(),
    }
}

#[test]
fn the_consumer_agrees_with_the_canonical_schema_on_every_mutant() {
    let validator = schema();
    let (mut total, mut schema_valid, mut simulation, mut consistency, mut refused) =
        (0, 0, 0, 0, 0);
    let mut failures = vec![];
    // Optional: CONTRACT_MUTANTS_OUT=FILE writes every mutant with this
    // validator's verdict as JSON lines, for a cross-check with another
    // JSON Schema implementation.
    let mut dump = std::env::var_os("CONTRACT_MUTANTS_OUT")
        .map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    for (fixture, base) in valid_fixtures() {
        assert!(validator.is_valid(&base), "{fixture} is valid");
        assert!(
            consume(&base).simulation,
            "{fixture} is simulation evidence"
        );
        for (label, m) in mutants(&base) {
            total += 1;
            let by_schema = validator.is_valid(&m);
            let got = consume(&m);
            if let Some(w) = dump.as_mut() {
                use std::io::Write;
                let line = json!({"fixture": fixture, "mutation": label, "schema_valid": by_schema,
                                  "simulation": got.simulation, "envelope": m});
                writeln!(w, "{line}").unwrap();
            }
            schema_valid += usize::from(by_schema);
            simulation += usize::from(got.simulation);
            refused += usize::from(got.counted.is_none());
            if got.simulation && !by_schema {
                failures.push(format!(
                    "{fixture}: {label}: consumer accepts what the schema rejects: {:?}",
                    validator.iter_errors(&m).next().map(|e| e.to_string())
                ));
            }
            if !got.simulation {
                // Never a pass: refused, or operational with a contract error
                // that counts as fail or inconclusive.
                match got.counted {
                    None => {}
                    Some(Status::Pass) | Some(Status::Info) => failures.push(format!(
                        "{fixture}: {label}: a rejected claim counts as {:?} ({})",
                        got.counted, got.why
                    )),
                    Some(_) if got.why.is_empty() => failures.push(format!(
                        "{fixture}: {label}: operational without a contract error"
                    )),
                    Some(_) => {}
                }
            }
            if by_schema && !got.simulation {
                if got.why.contains("inconsistent: ") {
                    consistency += 1;
                } else {
                    failures.push(format!(
                        "{fixture}: {label}: the schema accepts it but the consumer does not, for a reason that is not a documented consistency rule: {}",
                        got.why
                    ));
                }
            }
        }
    }
    println!(
        "contract differential: {total} mutants of the valid fixtures; schema accepts {schema_valid}; \
         consumer: {simulation} simulation, {consistency} schema-valid but inconsistent (documented rules), \
         {refused} refused at ingest, {} operational with a contract error; disagreements: {}",
        total - simulation - refused,
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} disagreement(s):\n{}",
        failures.len(),
        failures[..failures.len().min(40)].join("\n")
    );
    assert!(consistency > 0, "the consistency rules were exercised");
    assert!(simulation > 0 && simulation < total);
}

#[test]
fn a_malformed_passing_envelope_never_manufactures_a_pass() {
    // A run that claims pass but lacks fields the schema requires.
    let base = valid_fixtures()
        .into_iter()
        .find(|(n, _)| n == "prevote-lossy-scenario-envelope.json")
        .unwrap()
        .1;
    assert_eq!(base["status"], "pass");
    for field in ["replay", "trace", "invariants", "scenario", "threshold"] {
        let mut m = base.clone();
        m["detail"].as_object_mut().unwrap().remove(field);
        let got = consume(&m);
        assert!(!got.simulation, "{field}");
        assert_eq!(
            got.counted,
            Some(Status::Inconclusive),
            "{field}: {}",
            got.why
        );
    }
    let mut m = base.clone();
    m["detail"]["bundle"]
        .as_object_mut()
        .unwrap()
        .remove("verify");
    assert_eq!(consume(&m).counted, Some(Status::Inconclusive));
    let mut m = base.clone();
    m["detail"]["scenario"]
        .as_object_mut()
        .unwrap()
        .remove("seed");
    assert_eq!(consume(&m).counted, Some(Status::Inconclusive));
    let mut m = base.clone();
    m["detail"]["trace"]
        .as_object_mut()
        .unwrap()
        .remove("events");
    assert_eq!(consume(&m).counted, Some(Status::Inconclusive));
    let mut m = base.clone();
    m["detail"]["invariants"]
        .as_object_mut()
        .unwrap()
        .remove("verdict");
    assert_eq!(consume(&m).counted, Some(Status::Inconclusive));
    let mut m = base.clone();
    m["title"] = json!("Chronos PASS · simulation of raft · prevote-lossy · seed 7");
    let got = consume(&m);
    assert_eq!(got.counted, Some(Status::Inconclusive));
    assert!(got.why.contains("simulated, not observed"), "{}", got.why);
}

#[test]
fn consistency_rules_catch_what_the_schema_cannot() {
    let fixtures = valid_fixtures();
    let base = &fixtures
        .iter()
        .find(|(n, _)| n == "power-later-torn-scenario-envelope.json")
        .unwrap()
        .1;
    let validator = schema();
    let cases: Vec<(&str, Value)> = vec![
        ("detail.model", {
            let mut m = base.clone();
            m["detail"]["model"] = json!("computemesh-1.2.1");
            m
        }),
        ("detail.scenario.name", {
            let mut m = base.clone();
            m["detail"]["scenario"]["name"] = json!("prevote-lossy");
            m
        }),
        ("failing invariant(s) but failed", {
            let mut m = base.clone();
            m["detail"]["invariants"]["failing"] = json!([]);
            m
        }),
        ("hypothesis(es) but hypotheses_failed", {
            let mut m = base.clone();
            m["detail"]["invariants"]["hypotheses_failed"] = json!(1);
            m
        }),
        ("lists a check twice", {
            let mut m = base.clone();
            let f = m["detail"]["invariants"]["failing"][0].clone();
            m["detail"]["invariants"]["failing"] = json!([f.clone(), f]);
            m["detail"]["invariants"]["failed"] = json!(2);
            m
        }),
        ("detail.bundle.manifest", {
            let mut m = base.clone();
            m["detail"]["bundle"]["manifest"] = json!("other-scenario-evidence.json");
            m["detail"]["bundle"]["verify"] =
                json!("chronos verify-evidence other-scenario-evidence.json");
            m
        }),
        ("does not state seed", {
            let mut m = base.clone();
            m["detail"]["scenario"]["seed"] = json!(189);
            m
        }),
    ];
    for (want, m) in cases {
        assert!(
            validator.is_valid(&m),
            "{want}: the schema alone accepts it"
        );
        let got = consume(&m);
        assert!(!got.simulation, "{want}");
        assert!(
            got.why.contains("inconsistent: ") && got.why.contains(want),
            "{want}: {}",
            got.why
        );
        // The recorded status is fail, and it stays a fail.
        assert_eq!(got.counted, Some(Status::Fail), "{want}");
    }
}

#[test]
fn every_invalid_fixture_is_rejected_by_the_rule_its_manifest_entry_names() {
    let validator = schema();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root().join("contracts/MANIFEST.json")).unwrap())
            .unwrap();
    let invalid = manifest["contracts"][0]["fixtures"]["invalid"]
        .as_object()
        .unwrap();
    let (mut by_schema, mut by_consistency) = (0, 0);
    for (path, want) in invalid {
        let v: Value = serde_json::from_slice(&std::fs::read(root().join(path)).unwrap()).unwrap();
        let got = consume(&v);
        assert!(!got.simulation, "{path}");
        match want["by"].as_str().unwrap() {
            "schema" => {
                by_schema += 1;
                assert!(!validator.is_valid(&v), "{path}: the schema rejects it");
            }
            "consistency" => {
                by_consistency += 1;
                assert!(
                    validator.is_valid(&v),
                    "{path}: only a consistency rule rejects it"
                );
                assert!(got.why.contains("inconsistent: "), "{path}: {}", got.why);
            }
            other => panic!("{path}: unknown rule {other}"),
        }
    }
    assert!(by_schema >= 10 && by_consistency >= 2);
}
