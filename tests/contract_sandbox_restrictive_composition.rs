//! Pins of the shared restrictive-composition contract (draft, joint
//! review; Sandbox ADR-058): every file under
//! `contracts/sandbox/restrictive-composition/1/` is listed in its
//! `SHA256SUMS` with its current digest, and nothing unlisted is present.
//! A change to the contract must update its pins in the same pull request.
//! This checks integrity only; it is not acceptance and implies no review.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DIR: &str = "contracts/sandbox/restrictive-composition/1";

fn files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(root, &p, out);
        } else if p.file_name().is_some_and(|n| n != "SHA256SUMS") {
            out.push(p.strip_prefix(root).unwrap().to_path_buf());
        }
    }
}

#[test]
fn every_contract_file_matches_its_pin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(DIR);
    let sums = std::fs::read_to_string(root.join("SHA256SUMS")).unwrap();
    let pinned: BTreeMap<String, String> = sums
        .lines()
        .map(|l| {
            let (h, p) = l
                .split_once("  ")
                .unwrap_or_else(|| panic!("malformed line {l:?}"));
            (p.to_string(), h.to_string())
        })
        .collect();
    let mut present = Vec::new();
    files(&root, &root, &mut present);
    present.sort();
    assert_eq!(
        present
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        pinned.keys().cloned().collect::<Vec<_>>(),
        "files and pins differ"
    );
    for (p, want) in &pinned {
        let got = format!("{:x}", Sha256::digest(std::fs::read(root.join(p)).unwrap()));
        assert_eq!(&got, want, "{p} changed without its pin");
    }
}
