//! The integration inventory (`platform/integration-inventory-v2.json`) and
//! what `intelos` does with engine output whose schema version it does not
//! know. The fixtures are described in `tests/fixtures/drift/README.md`.
//!
//! Known gaps are `#[ignore]`d tests that state the wanted behaviour, so a
//! test run lists them as ignored and never counts them as passed.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use intelligenceos::adapters::{computemesh, neuralsurgeon, sandbox};
use serde_json::Value;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/fixtures/drift").join(name)
}

fn inventory() -> Value {
    let raw = std::fs::read(root().join("platform/integration-inventory-v2.json")).unwrap();
    serde_json::from_slice(&raw).unwrap()
}

struct Ws(tempfile::TempDir);

impl Ws {
    fn new() -> Self {
        let ws = Ws(tempfile::tempdir().unwrap());
        assert!(ws.run(&["init", "."], &[]).status.success());
        ws
    }

    fn run(&self, args: &[&str], env: &[(&str, &Path)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_intelos"));
        c.current_dir(self.0.path()).args(args);
        for k in [
            "INTELOS_WORKSPACE",
            "INTELOS_CMESH",
            "INTELOS_CODEPROOF",
            "INTELOS_BROKER",
        ] {
            c.env_remove(k);
        }
        for (k, v) in env {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    /// An executable `/bin/sh` script in the workspace.
    fn script(&self, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = self.0.path().join("engine.sh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// `(kind, status, title)` of every record.
    fn records(&self) -> Vec<(String, String, String)> {
        let o = self.run(&["log", "--format", "json"], &[]);
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        let s = |r: &Value, k: &str| r[k].as_str().unwrap().to_string();
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| (s(r, "kind"), s(r, "status"), s(r, "title")))
            .collect()
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn computemesh_unknown_schema_never_passes() {
    for (file, exit, status) in [
        ("submitted.v1.json", 0, "pass"),
        ("submitted.unknown.json", 3, "inconclusive"),
    ] {
        let ws = Ws::new();
        let cmesh = ws.script(&format!(
            "cat '{}'",
            fixture("computemesh").join(file).display()
        ));
        let o = ws.run(
            &["mesh", "--", "submit", "--json", "--wait", "--", "true"],
            &[("INTELOS_CMESH", &cmesh)],
        );
        assert_eq!(o.status.code(), Some(exit), "{file}: {}", text(&o));
        assert_eq!(ws.records()[0].1, status, "{file}");
    }
}

#[test]
fn codeproof_unknown_schema_never_passes() {
    for (file, status) in [
        ("report.known.json", "pass"),
        ("report.unknown.json", "inconclusive"),
    ] {
        let ws = Ws::new();
        // check-proof accepts: the verdict rests on the schema version alone.
        let codeproof = ws.script("exit 0");
        let report = fixture("codeproof").join(file);
        let o = ws.run(
            &["ingest", "codeproof", report.to_str().unwrap()],
            &[("INTELOS_CODEPROOF", &codeproof)],
        );
        assert!(o.status.success(), "{file}: {}", text(&o));
        assert_eq!(ws.records()[0].1, status, "{file}");
    }
}

#[test]
fn neuralsurgeon_unknown_format_never_passes() {
    let ws = Ws::new();
    let run = fixture("neuralsurgeon/run");
    let o = ws.run(&["ingest", "neuralsurgeon", run.to_str().unwrap()], &[]);
    assert!(o.status.success(), "{}", text(&o));
    let (_, status, title) = ws.records().remove(0);
    assert_eq!(status, "inconclusive");
    assert!(title.contains("run format 2 is not known"), "{title}");
}

#[test]
fn sandbox_unknown_evidence_version_is_refused() {
    let import = |evidence: &str| {
        let ws = Ws::new();
        let broker = ws.script(&format!(
            "case \"$1\" in capabilities) cat '{}';; *) cat '{}';; esac",
            fixture("sandbox/capabilities.v1.json").display(),
            fixture("sandbox").join(evidence).display()
        ));
        let o = ws.run(&["sandbox"], &[("INTELOS_BROKER", &broker)]);
        (o, ws)
    };
    let (o, ws) = import("evidence.v1.json");
    assert!(o.status.success(), "{}", text(&o));
    let session: Vec<_> = ws
        .records()
        .into_iter()
        .filter(|r| r.0 == sandbox::SESSION_KIND)
        .collect();
    assert_eq!(session.len(), 1);
    assert_eq!(session[0].1, "pass");

    let (o, ws) = import("evidence.unknown.json");
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains(sandbox::EVIDENCE_VERSION), "{}", text(&o));
    assert!(ws.records().is_empty(), "nothing is recorded");
}

/// AegisQ reports and Constellation exports have no reader in `intelos`. The
/// envelope reader must not take them for evidence.
#[test]
fn documents_without_a_reader_are_refused() {
    for f in [
        "aegisq/report.v1.json",
        "aegisq/report.unknown.json",
        "constellation/export.unknown.json",
    ] {
        let ws = Ws::new();
        let o = ws.run(&["ingest", "envelope", fixture(f).to_str().unwrap()], &[]);
        assert_eq!(o.status.code(), Some(2), "{f}: {}", text(&o));
        assert!(ws.records().is_empty(), "{f}");
    }
}

#[test]
#[ignore = "known gap: until intelligenceos PR 12 is merged, simulation evidence counts as operational"]
fn chronos_unknown_contract_never_passes_the_gate() {
    let ws = Ws::new();
    let f = fixture("chronos/envelope.unknown.json");
    ws.run(&["ingest", "envelope", f.to_str().unwrap()], &[]);
    let o = ws.run(&["gate"], &[]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
}

/// The inventory is complete, claims no authority, and names the schema
/// versions the code really reads.
#[test]
fn inventory_matches_the_code() {
    let inv = inventory();
    assert_eq!(inv["schema"], "intelos.integration-inventory/2");
    assert_eq!(inv["authoritative"], false);
    let engines = inv["engines"].as_array().unwrap();
    let names: BTreeSet<&str> = engines
        .iter()
        .map(|e| e["engine"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "aegisq",
            "chronos",
            "codeproof",
            "computemesh",
            "constellation",
            "neuralsurgeon",
            "sandbox"
        ])
    );
    for e in engines {
        let name = e["engine"].as_str().unwrap();
        let rev = e["revision"].as_str().unwrap();
        assert!(
            matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit()),
            "{name}: a full commit id is needed"
        );
        assert!(e["on_default_branch"].is_boolean(), "{name}");
        assert!(
            root().join(e["drift_fixture"].as_str().unwrap()).exists(),
            "{name}: drift fixture"
        );
        for i in e["interfaces"].as_array().unwrap() {
            // A missing consumer is written down as null, not left out.
            let consumer = i.get("consumer").expect("consumer");
            assert!(consumer.is_null() || consumer.is_string(), "{name}: {i}");
            let evidence = i["evidence"].as_str().unwrap();
            assert!(
                ["real_binary", "fixture_only", "none"].contains(&evidence),
                "{name}: {i}"
            );
            assert!(
                !consumer.is_null() || evidence == "none",
                "{name}: nothing was exercised without a consumer"
            );
        }
    }
    let reads = |engine: &str, schema: &str| {
        engines.iter().any(|e| {
            e["engine"] == engine
                && e["interfaces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["schema"] == schema && i["consumer"].is_string())
        })
    };
    assert!(reads("computemesh", computemesh::JSON_SCHEMA));
    assert!(reads("sandbox", sandbox::EVIDENCE_VERSION));
    assert!(reads("sandbox", sandbox::EXEC_VERSION));
    assert!(reads(
        "neuralsurgeon",
        &format!("run format {}", neuralsurgeon::FORMAT_VERSION)
    ));
}
