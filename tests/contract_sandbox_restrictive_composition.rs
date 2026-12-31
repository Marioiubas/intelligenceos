//! Pins of the shared restrictive-composition contract (draft, joint
//! review; Sandbox ADR-058): every file under
//! `contracts/sandbox/restrictive-composition/1/` is listed in
//! `contracts/MANIFEST.json` with its current digest, and nothing unlisted is
//! present. A change to the contract must update its pins in the same pull
//! request. The manifest also says of each fixture what refuses it, and the
//! schemas must agree. This checks integrity and form only; it is not
//! acceptance and implies no review.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DIR: &str = "contracts/sandbox/restrictive-composition/1";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn json(path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root().join(path)).unwrap()).unwrap()
}

fn entry() -> Value {
    json("contracts/MANIFEST.json")["contracts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "sandbox.restrictive-composition/1")
        .cloned()
        .expect("the contract is in contracts/MANIFEST.json")
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p.strip_prefix(root()).unwrap().to_path_buf());
        }
    }
}

#[test]
fn every_contract_file_matches_its_pin() {
    let c = entry();
    let mut pinned = BTreeMap::new();
    for section in [&c["files"], &c["fixtures"]["valid"]] {
        for (p, want) in section.as_object().unwrap() {
            pinned.insert(p.clone(), want.as_str().unwrap().to_string());
        }
    }
    for (p, want) in c["fixtures"]["invalid"].as_object().unwrap() {
        pinned.insert(p.clone(), want["sha256"].as_str().unwrap().to_string());
    }
    let mut present = Vec::new();
    files(&root().join(DIR), &mut present);
    present.sort();
    let mut present: Vec<_> = present
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    present.sort();
    assert_eq!(
        present,
        pinned.keys().cloned().collect::<Vec<_>>(),
        "files and pins differ"
    );
    for (p, want) in &pinned {
        let got = format!(
            "{:x}",
            Sha256::digest(std::fs::read(root().join(p)).unwrap())
        );
        assert_eq!(&got, want, "{p} changed without its pin");
    }
}

/// An independent JSON Schema validator agrees with the manifest about which
/// fixtures the schemas refuse. What Sandbox refuses beyond that is tested in
/// Sandbox, which runs every fixture.
#[test]
fn the_schemas_refuse_what_the_manifest_says_they_refuse() {
    let schema = |name: &str| {
        jsonschema::draft202012::new(&json(&format!("{DIR}/schemas/{name}.schema.json")))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let fixture = schema("fixture");
    let data_policy = schema("data-policy-v1");
    let restrictions = schema("restrictions-v2");
    let accepted = |f: &Value| {
        let part = |v: &jsonschema::Validator, x: Option<&Value>| x.is_none_or(|x| v.is_valid(x));
        fixture.is_valid(f)
            && part(&data_policy, f["request"].get("data_policy"))
            && part(&restrictions, f["request"].get("restrictions"))
            && part(
                &restrictions,
                f["host"].get("overlay").filter(|o| !o.is_null()),
            )
    };
    let c = entry();
    let valid = c["fixtures"]["valid"].as_object().unwrap();
    let invalid = c["fixtures"]["invalid"].as_object().unwrap();
    assert_eq!((valid.len(), invalid.len()), (2, 43));
    for path in valid.keys() {
        let f = json(path);
        assert!(accepted(&f), "{path}");
        assert_eq!(f["expect"]["state"], "succeeded", "{path}");
    }
    for (path, want) in invalid {
        let f = json(path);
        assert_eq!(f["expect"]["state"], want["outcome"], "{path}");
        assert_eq!(f["expect"]["reason"], want["reason"], "{path}");
        assert_eq!(!accepted(&f), want["by"] == "schema", "{path}");
    }
}

/// No fixture with an effective obligation runs. Enforcement and evidence
/// authentication are not approved.
#[test]
fn no_fixture_with_an_obligation_is_expected_to_run() {
    let obliged = |f: &Value| {
        f["request"]["data_policy"]["decisions"]
            .as_array()
            .is_some_and(|ds| {
                ds.iter()
                    .any(|d| d["obligations"].as_array().is_some_and(|o| !o.is_empty()))
            })
    };
    let mut seen = 0;
    let c = entry();
    for section in ["valid", "invalid"] {
        for path in c["fixtures"][section].as_object().unwrap().keys() {
            let f = json(path);
            if obliged(&f) {
                seen += 1;
                assert_eq!(f["expect"]["state"], "refused", "{path}");
            }
        }
    }
    assert!(seen > 0, "no fixture has an obligation: this shows nothing");
}
