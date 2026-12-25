//! The normalized evidence model shared by every adapter.

use std::fmt;
use std::str::FromStr;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Normalized outcome of one piece of evidence.
///
/// `Pass`, `Fail` and `Inconclusive` follow CodeProof's 3-state verdict:
/// missing or unusable evidence is never a pass. `Info` records something
/// that happened (a job was submitted, a note) without saying whether it is
/// good; it does not affect posture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Info,
    Inconclusive,
    Fail,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Inconclusive => "inconclusive",
            Status::Info => "info",
        }
    }

    /// Process exit code for a verdict, the same convention as `codeproof verify`.
    pub fn exit_code(self) -> i32 {
        match self {
            Status::Pass | Status::Info => 0,
            Status::Fail => 1,
            Status::Inconclusive => 3,
        }
    }

    /// Combine verdicts: any fail is a fail, otherwise any inconclusive is
    /// inconclusive. `Info` is neutral.
    pub fn combine(a: Status, b: Status) -> Status {
        use Status::*;
        match (a, b) {
            (Fail, _) | (_, Fail) => Fail,
            (Inconclusive, _) | (_, Inconclusive) => Inconclusive,
            (Pass, _) | (_, Pass) => Pass,
            (Info, Info) => Info,
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "pass" | "passed" | "ok" | "success" | "verified" => Status::Pass,
            "fail" | "failed" | "failure" | "error" => Status::Fail,
            "inconclusive" | "unknown" | "not_tested" => Status::Inconclusive,
            "info" | "note" => Status::Info,
            other => bail!("unknown status {other:?} (expected pass, fail, inconclusive or info)"),
        })
    }
}

/// Well-known sources. Anything else is accepted as a custom source name.
pub mod source {
    pub const CODEPROOF: &str = "codeproof";
    pub const NEURALSURGEON: &str = "neuralsurgeon";
    pub const COMPUTEMESH: &str = "computemesh";
    pub const AEGISQ: &str = "aegisq";
    pub const SANDBOX: &str = "sandbox";
    /// Chronos simulation evidence (contracts/chronos/simulation-evidence/1).
    /// Its records count in the simulation posture group, never the operational one.
    pub const CHRONOS: &str = "chronos";
    pub const MANUAL: &str = "manual";
}

/// A record before it is appended to the ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewRecord {
    /// Tool that produced the evidence (`codeproof`, `neuralsurgeon`, ...).
    pub source: String,
    /// What the evidence is about: a project, a training run, a job.
    pub subject: String,
    /// Kind of evidence within the source (`verification`, `training_run`, `mesh_job`, ...).
    pub kind: String,
    pub status: Status,
    /// One-line human summary.
    pub title: String,
    /// Structured, source-specific detail.
    #[serde(default)]
    pub detail: Value,
    /// SHA-256 of the raw artifact the record was derived from. Appending the
    /// same (source, subject, kind, payload) twice is a no-op.
    pub payload_sha256: String,
}

/// A record as stored in the ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub seq: i64,
    pub hash: String,
    pub prev_hash: String,
    /// RFC 3339 UTC, seconds precision.
    pub recorded_at: String,
    #[serde(flatten)]
    pub record: NewRecord,
}

/// The evidence envelope: the documented JSON format any tool (AegisQ, a CI
/// script, a custom checker) can hand to `intelos ingest envelope`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub source: String,
    pub subject: String,
    pub kind: String,
    pub status: Status,
    pub title: String,
    #[serde(default)]
    pub detail: Value,
}

impl Envelope {
    pub fn into_record(self, raw: &[u8]) -> Result<NewRecord> {
        validate_name("source", &self.source)?;
        validate_name("kind", &self.kind)?;
        if self.subject.trim().is_empty() {
            bail!("envelope subject is empty");
        }
        Ok(NewRecord {
            source: self.source,
            subject: self.subject,
            kind: self.kind,
            status: self.status,
            title: self.title,
            detail: self.detail,
            payload_sha256: sha256_hex(raw),
        })
    }
}

/// Source and kind names are identifiers: lowercase letters, digits, `_`, `-`, `.`.
pub fn validate_name(what: &str, s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 64 {
        bail!("{what} must be 1-64 characters");
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
    {
        bail!("{what} {s:?} may only contain lowercase letters, digits, '_', '-' and '.'");
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_is_fail_dominant_then_inconclusive() {
        use Status::*;
        assert_eq!(Status::combine(Pass, Fail), Fail);
        assert_eq!(Status::combine(Inconclusive, Fail), Fail);
        assert_eq!(Status::combine(Pass, Inconclusive), Inconclusive);
        assert_eq!(Status::combine(Pass, Info), Pass);
        assert_eq!(Status::combine(Info, Info), Info);
    }

    #[test]
    fn exit_codes_match_codeproof() {
        assert_eq!(Status::Pass.exit_code(), 0);
        assert_eq!(Status::Fail.exit_code(), 1);
        assert_eq!(Status::Inconclusive.exit_code(), 3);
    }

    #[test]
    fn status_parses_aliases_and_rejects_garbage() {
        assert_eq!("PASS".parse::<Status>().unwrap(), Status::Pass);
        assert_eq!(
            "not_tested".parse::<Status>().unwrap(),
            Status::Inconclusive
        );
        assert!("maybe".parse::<Status>().is_err());
    }

    #[test]
    fn names_are_validated() {
        assert!(validate_name("source", "aegisq").is_ok());
        assert!(validate_name("source", "Aegis Q").is_err());
        assert!(validate_name("source", "").is_err());
    }

    #[test]
    fn envelope_rejects_unknown_fields() {
        let raw = br#"{"source":"aegisq","subject":"x","kind":"scan","status":"pass","title":"t","extra":1}"#;
        assert!(serde_json::from_slice::<Envelope>(raw).is_err());
    }
}
