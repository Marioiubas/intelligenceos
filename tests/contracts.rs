//! The restrictive-composition contract's negative fixtures
//! (`contracts/restrictive-composition`, proposed, synthetic only): every
//! fixture is static and synthetic, expects a deny, and states the
//! orchestrator's duty to declare reroutes and fallbacks. A small reference
//! model of "obligations accumulate by union" recomputes which original
//! destinations a request carries protections from.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const DIR: &str = "contracts/restrictive-composition";
const CASES: [&str; 6] = [
    "reroute",
    "fallback",
    "relocation",
    "missing-evidence",
    "mismatched-payload",
    "undeclared-reroute",
];

fn fixture(case: &str) -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(DIR)
        .join("fixtures")
        .join(format!("{case}.json"));
    serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
    )
    .unwrap()
}

fn overlays(f: &Value) -> Vec<&Value> {
    ["host_restrictions", "request_restrictions"]
        .iter()
        .filter_map(|k| f.get(*k))
        .filter(|v| !v.is_null())
        .collect()
}

/// Label-boundary host match, as the broker's canonical matcher (exact or
/// `*.base` for strict subdomains); ports ignored.
fn matches(pattern: &str, host: &str) -> bool {
    match pattern.strip_prefix("*.") {
        Some(base) => {
            host.len() > base.len() + 1
                && host.ends_with(base)
                && host.as_bytes()[host.len() - base.len() - 1] == b'.'
        }
        None => pattern == host,
    }
}

/// The original destinations whose protections a request carries: those of
/// `request.rerouted_from` that any overlay binds obligations or evidence to.
fn carried(f: &Value) -> Vec<String> {
    let from: Vec<&str> = f["request_restrictions"]["request"]["rerouted_from"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let bound: Vec<&str> = overlays(f)
        .iter()
        .flat_map(|o| o["destinations"].as_array().into_iter().flatten())
        .filter(|d| {
            d["obligations"].as_array().is_some_and(|a| !a.is_empty())
                || d["evidence"].as_array().is_some_and(|a| !a.is_empty())
        })
        .filter_map(|d| d["host"].as_str())
        .collect();
    from.into_iter()
        .filter(|h| bound.iter().any(|p| matches(p, h)))
        .map(String::from)
        .collect()
}

#[test]
fn every_fixture_is_synthetic_static_and_expects_a_deny() {
    let readme = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(DIR)
            .join("README.md"),
    )
    .unwrap();
    assert!(
        readme.contains("proposed, unreviewed, synthetic only")
            && readme.contains("joint review by both authorities")
    );
    let on_disk: BTreeSet<String> = std::fs::read_dir(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(DIR)
            .join("fixtures"),
    )
    .unwrap()
    .map(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .trim_end_matches(".json")
            .to_string()
    })
    .collect();
    assert_eq!(
        on_disk,
        CASES.iter().map(|c| c.to_string()).collect(),
        "every fixture is listed and tested"
    );
    for case in CASES {
        let f = fixture(case);
        assert!(
            readme.contains(&format!("`{case}.json`")),
            "{case} is documented"
        );
        assert_eq!(
            f["contract"], "contracts.restrictive-composition/v0",
            "{case}"
        );
        assert_eq!(f["case"], case);
        assert_eq!(f["synthetic"], true, "{case}");
        for o in overlays(&f) {
            assert_eq!(
                (
                    o["version"].as_str(),
                    o["stage"].as_str(),
                    o["data"].as_str()
                ),
                (
                    Some("broker.restrictions/v2"),
                    Some("static"),
                    Some("synthetic")
                ),
                "{case}"
            );
            assert!(
                o["request"].is_null() || std::ptr::eq(o, &f["request_restrictions"]),
                "{case}: only a request carries request obligations"
            );
        }
        assert_eq!(
            f["expected"]["decision"], "deny",
            "{case}: every negative fixture denies"
        );
        let reason = f["expected"]["reason"].as_str().unwrap();
        assert!(
            [
                "transform_required",
                "invalid_request",
                "contract_violation"
            ]
            .contains(&reason),
            "{case}: {reason}"
        );
        assert!(
            f["attempts"].as_array().is_some_and(|a| !a.is_empty()),
            "{case}"
        );
    }
}

/// The orchestrator's duty: every reroute or fallback in the events is
/// declared in `rerouted_from`, unless the fixture is the violation.
#[test]
fn reroutes_and_fallbacks_are_declared_and_keep_their_protections() {
    for case in CASES {
        let f = fixture(case);
        let declared: BTreeSet<&str> = f["request_restrictions"]["request"]["rerouted_from"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let moved: BTreeSet<&str> = f["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| matches!(e["step"].as_str(), Some("reroute" | "fallback")))
            .filter_map(|e| e["from"].as_str())
            .collect();
        if f["expected"]["violation"] == "undeclared_reroute" {
            assert!(!moved.is_empty() && !moved.is_subset(&declared), "{case}");
            let fix = f["expected"]["required_request"]["rerouted_from"]
                .as_array()
                .unwrap();
            assert!(
                moved.iter().all(|m| fix.iter().any(|h| h == m)),
                "{case}: the correction declares every move"
            );
            continue;
        }
        assert!(
            moved.is_subset(&declared),
            "{case}: undeclared reroute {moved:?} vs {declared:?}"
        );
        let want: Vec<String> = f["expected"]["carried_from"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(carried(&f), want, "{case}: obligations accumulate by union");
        if !want.is_empty() {
            assert_eq!(
                f["expected"]["reason"], "transform_required",
                "{case}: carried obligations are unverifiable"
            );
        }
    }
    // A relocation keeps its protections without any host overlay.
    let r = fixture("relocation");
    assert!(r["host_restrictions"].is_null() && !carried(&r).is_empty());
}

/// No evidence is accepted today, and a claim that does not bind the exact
/// payload and final destination would have to deny anyway.
#[test]
fn claimed_fulfilment_is_refused_and_would_mismatch() {
    let f = fixture("mismatched-payload");
    let claim = &f["request_restrictions"]["request"]["fulfilment"];
    for k in [
        "request_id",
        "parts",
        "input_digest",
        "output_digest",
        "policy_digest",
        "destination",
        "obligations",
    ] {
        assert!(
            !claim[k].is_null(),
            "the claim names {k}, as section 6 requires"
        );
    }
    assert_ne!(
        claim["output_digest"],
        f["payload"]["part-0"]["output_digest"]
    );
    assert_ne!(claim["destination"], f["payload"]["final_destination"]);
    assert_eq!(
        (
            f["expected"]["reason"].as_str(),
            f["expected"]["refused_field"].as_str()
        ),
        (Some("invalid_request"), Some("request.fulfilment"))
    );
    let m = fixture("missing-evidence");
    assert!(m["host_restrictions"]["destinations"][0]["evidence"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));
}
