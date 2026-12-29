//! `chronos.campaign/2` is a draft without a consumer, like version 1: these tests check its schema against version 1's
//! and against its fixtures. They do not test any behaviour of IntelligenceOS.

use serde_json::Value;
use std::path::{Path, PathBuf};

const ID: &str = "chronos.campaign/2";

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

fn validator(id: &str) -> jsonschema::Validator {
    let schema = read(contract(id)["schema"].as_str().unwrap());
    jsonschema::draft202012::new(&schema).unwrap()
}

fn valid() -> Value {
    let c = contract(ID);
    let paths = c["fixtures"]["valid"].as_object().unwrap();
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

/// So version 1's rules, and the tests of them, hold here too.
#[test]
fn the_schema_is_version_1s_but_for_the_length_of_a_commits_name() {
    let mut one = read(contract("chronos.campaign/1")["schema"].as_str().unwrap());
    let two = read(contract(ID)["schema"].as_str().unwrap());
    let pattern = "^([0-9a-f]{40}|[0-9a-f]{64})$";
    one["properties"]["schema"]["const"] = "chronos-campaign/2".into();
    one["$defs"]["revision"]["pattern"] = pattern.into();
    for words in ["$id", "title", "description"] {
        assert_ne!(one[words], two[words]);
        one[words] = two[words].clone();
    }
    assert_eq!(one, two);
}

#[test]
fn the_schema_judges_each_fixture_as_stated() {
    let validator = validator(ID);
    let c = contract(ID);
    for path in c["fixtures"]["valid"].as_object().unwrap().keys() {
        assert!(validator.is_valid(&read(path)), "{path}");
    }
    let invalid = c["fixtures"]["invalid"].as_object().unwrap();
    for (path, want) in invalid {
        assert_eq!(want["by"], "schema", "{path}");
        assert!(!validator.is_valid(&read(path)), "{path}");
    }
    for (kind, stated) in [
        ("valid", &c["fixtures"]["valid"]),
        ("invalid", &c["fixtures"]["invalid"]),
    ] {
        let there = std::fs::read_dir(
            root()
                .join("contracts/chronos/campaign/2/fixtures")
                .join(kind),
        );
        assert_eq!(there.unwrap().count(), stated.as_object().unwrap().len());
    }
}

/// The first campaign of a program whose repository names commits with 64 digits. It accepts nothing.
#[test]
fn a_real_campaign_with_64_digits_is_valid_here_and_not_in_version_1() {
    let path = "contracts/chronos/campaign/2/fixtures/valid/neuralsurgeon-run-6f4e202.json";
    let mut campaign = read(path);
    for owner in ["target", "harness"] {
        assert_eq!(campaign[owner]["revision"].as_str().unwrap().len(), 64);
    }
    assert_eq!(campaign["accepts"], "nothing");
    assert_eq!(campaign["pins"], "research");
    assert_eq!(campaign["written"]["when"], "before any run");
    campaign["schema"] = "chronos-campaign/1".into();
    assert!(!validator("chronos.campaign/1").is_valid(&campaign));
}

#[test]
fn a_commits_name_has_40_or_64_lowercase_digits_and_version_1_takes_40_alone() {
    let (one, two) = (validator("chronos.campaign/1"), validator(ID));
    for owner in ["target", "harness"] {
        for digits in 0..=80 {
            let mut campaign = valid();
            campaign[owner]["revision"] = "0a9f".repeat(20)[..digits].into();
            assert_eq!(
                two.is_valid(&campaign),
                [40, 64].contains(&digits),
                "{owner} {digits}"
            );
            campaign["schema"] = "chronos-campaign/1".into();
            assert!(!two.is_valid(&campaign));
            assert_eq!(one.is_valid(&campaign), digits == 40, "{owner} {digits}");
        }
        let mut campaign = valid();
        campaign[owner]["revision"] = "0A9F".repeat(16).into();
        assert!(!two.is_valid(&campaign));
    }
}
