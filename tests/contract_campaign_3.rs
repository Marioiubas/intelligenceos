//! `chronos.campaign/3` is a draft without a consumer, like versions 1 and 2: these tests check its schema against version
//! 2's and against its fixtures. They do not test any behaviour of IntelligenceOS.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const ID: &str = "chronos.campaign/3";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(path: impl AsRef<Path>) -> String {
    let path = root().join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_str(&text(path)).unwrap()
}

fn contract(id: &str) -> Value {
    read("contracts/MANIFEST.json")["contracts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("{id} is in contracts/MANIFEST.json"))
}

fn validator() -> jsonschema::Validator {
    let schema = read(contract(ID)["schema"].as_str().unwrap());
    jsonschema::draft202012::new(&schema).unwrap()
}

fn valid() -> Value {
    let c = contract(ID);
    let paths = c["fixtures"]["valid"].as_object().unwrap();
    assert_eq!(paths.len(), 1);
    read(paths.keys().next().unwrap())
}

#[test]
fn it_is_marked_as_a_draft_without_a_consumer() {
    let c = contract(ID);
    assert_eq!(c["status"], "draft");
    assert_eq!(c["consumer"], Value::Null);
    assert_eq!(c["posture_group"], Value::Null);
    assert!(!text("src/contracts.rs").contains(ID), "say so there");
}

/// So the rules of versions 1 and 2, and the tests of them, hold here too.
#[test]
fn the_schema_is_version_2s_and_what_nobody_can_see() {
    let mut two = read(contract("chronos.campaign/2")["schema"].as_str().unwrap());
    let three = read(contract(ID)["schema"].as_str().unwrap());
    two["properties"]["schema"]["const"] = "chronos-campaign/3".into();
    two["required"]
        .as_array_mut()
        .unwrap()
        .push("not_seen".into());
    two["properties"]["not_seen"] = json!({
        "type": "array",
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["what", "platforms", "scenarios", "why"],
            "properties": {
                "what": {"$ref": "#/$defs/text"},
                "platforms": {"$ref": "#/$defs/places"},
                "scenarios": {"$ref": "#/$defs/places"},
                "why": {"$ref": "#/$defs/text"}
            }
        }
    });
    two["$defs"]["places"] = json!({"anyOf": [
        {"const": "all"},
        {"type": "array", "minItems": 1, "uniqueItems": true, "items": {"$ref": "#/$defs/name"}}
    ]});
    for words in ["$id", "title", "description"] {
        assert_ne!(two[words], three[words]);
        two[words] = three[words].clone();
    }
    assert_eq!(two, three);
}

#[test]
fn the_schema_judges_each_fixture_as_stated() {
    let validator = validator();
    let c = contract(ID);
    assert!(validator.is_valid(&valid()));
    let (mut by_schema, mut by_consistency) = (0, 0);
    for (path, want) in c["fixtures"]["invalid"].as_object().unwrap() {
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
    assert_eq!((by_schema, by_consistency), (9, 6));
    for kind in ["valid", "invalid"] {
        let there = root()
            .join("contracts/chronos/campaign/3/fixtures")
            .join(kind);
        let stated = c["fixtures"][kind].as_object().unwrap().len();
        assert_eq!(std::fs::read_dir(there).unwrap().count(), stated);
    }
}

/// A file that fixed nothing before the runs must not look as if it had.
#[test]
fn the_valid_fixture_says_that_its_list_was_made_afterwards() {
    let campaign = valid();
    assert_eq!(campaign["written"]["when"], "afterwards");
    let note = campaign["written"]["note"].as_str().unwrap();
    assert!(note.contains("`not_seen` was added on 2027-01-02"));
    assert_eq!(campaign["accepts"], "nothing");
    assert_eq!(campaign["pins"], "research");
    let mut first =
        read("contracts/chronos/campaign/1/fixtures/valid/computemesh-1.3.0-services.json");
    for changed in ["schema", "written", "not_seen"] {
        first[changed] = campaign[changed].clone();
    }
    assert_eq!(first, campaign);
}

#[test]
fn the_list_may_be_empty_but_not_missing_and_an_item_is_whole() {
    let validator = validator();
    let with = |not_seen: Value| {
        let mut campaign = valid();
        campaign["not_seen"] = not_seen;
        validator.is_valid(&campaign)
    };
    assert!(with(json!([])));
    for wrong in [json!(null), json!({}), json!("all"), json!(["exit-code"])] {
        assert!(!with(wrong.clone()), "{wrong}");
    }
    let item = json!({"what": "exit-code", "platforms": "all", "scenarios": "all", "why": "x"});
    assert!(with(json!([item])));
    for key in ["what", "platforms", "scenarios", "why"] {
        let mut less = item.clone();
        less.as_object_mut().unwrap().remove(key);
        assert!(!with(json!([less])), "{key} may be left out");
    }
    for key in ["platforms", "scenarios"] {
        for (places, good) in [
            (json!(["a"]), true),
            (json!(["a", "b"]), true),
            (json!([]), false),
            (json!(["a", "a"]), false),
            (json!("a"), false),
            (json!([1]), false),
            (json!(["a b"]), false),
        ] {
            let mut changed = item.clone();
            changed[key] = places.clone();
            assert_eq!(with(json!([changed])), good, "{key} {places}");
        }
    }
    let mut more = item.clone();
    more["reviewed_by"] = "someone".into();
    assert!(!with(json!([more])));
}
