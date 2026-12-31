//! `chronos.campaign/1` is a draft without a consumer: these tests check its schema against its fixtures, and that the
//! manifest says so. They do not test any behaviour of IntelligenceOS.

use serde_json::Value;
use std::path::{Path, PathBuf};

const ID: &str = "chronos.campaign/1";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: impl AsRef<Path>) -> Value {
    let path = root().join(path);
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_slice(&raw).unwrap()
}

fn contract() -> Value {
    read("contracts/MANIFEST.json")["contracts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == ID)
        .cloned()
        .expect("the campaign contract is in contracts/MANIFEST.json")
}

fn schema() -> Value {
    read(contract()["schema"].as_str().unwrap())
}

fn validator() -> jsonschema::Validator {
    jsonschema::draft202012::new(&schema()).unwrap()
}

fn valid() -> Value {
    let c = contract();
    let paths = c["fixtures"]["valid"].as_object().unwrap();
    assert_eq!(paths.len(), 1);
    read(paths.keys().next().unwrap())
}

#[test]
fn it_is_marked_as_a_draft_without_a_consumer() {
    let c = contract();
    assert_eq!(c["status"], "draft");
    assert_eq!(c["consumer"], Value::Null);
    assert_eq!(c["posture_group"], Value::Null);
    let source = std::fs::read_to_string(root().join("src/contracts.rs")).unwrap();
    assert!(
        !source.contains(ID),
        "there is a consumer now: say so in the manifest and the README"
    );
}

#[test]
fn the_schema_accepts_the_real_campaign_and_judges_each_broken_one_as_stated() {
    let validator = validator();
    assert!(validator.is_valid(&valid()));
    let c = contract();
    let invalid = c["fixtures"]["invalid"].as_object().unwrap();
    let on_disk = std::fs::read_dir(root().join("contracts/chronos/campaign/1/fixtures/invalid"));
    assert_eq!(invalid.len(), on_disk.unwrap().count());
    let (mut by_schema, mut by_consistency) = (0, 0);
    for (path, want) in invalid {
        assert_eq!(want["outcome"], "refused", "{path}");
        let accepted = validator.is_valid(&read(path));
        match want["by"].as_str().unwrap() {
            "schema" => {
                by_schema += 1;
                assert!(!accepted, "{path}: the schema refuses it");
            }
            "consistency" => {
                by_consistency += 1;
                assert!(accepted, "{path}: only a consistency rule refuses it");
            }
            other => panic!("{path}: unknown rule {other}"),
        }
    }
    assert!(by_schema >= 10 && by_consistency >= 5);
}

/// Paths of every object in a value, the value itself included.
fn objects(value: &Value, at: String, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, inner) in fields {
                objects(inner, format!("{at}/{key}"), found);
            }
            found.push(at);
        }
        Value::Array(items) => {
            for (i, inner) in items.iter().enumerate() {
                objects(inner, format!("{at}/{i}"), found);
            }
        }
        _ => {}
    }
}

/// So a file can claim nothing the format does not know, such as an acceptance or a finished review.
#[test]
fn no_object_may_gain_or_lose_a_field() {
    let validator = validator();
    let campaign = valid();
    let mut found = Vec::new();
    objects(&campaign, String::new(), &mut found);
    assert!(found.len() > 50);
    for at in found {
        let mut more = campaign.clone();
        let object = more.pointer_mut(&at).unwrap().as_object_mut().unwrap();
        let keys: Vec<String> = object.keys().cloned().collect();
        object.insert("accepted_by".into(), "someone".into());
        assert!(!validator.is_valid(&more), "{at} takes an unknown field");
        for key in keys {
            let mut less = campaign.clone();
            let object = less.pointer_mut(&at).unwrap().as_object_mut().unwrap();
            object.remove(&key);
            assert!(!validator.is_valid(&less), "{at} may leave out {key}");
        }
    }
}
