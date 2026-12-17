//! Approved policy: the security-relevant part of `intelos.toml` (providers,
//! models, tasks, data policy, gateway) has a digest, and a human approves a
//! digest by recording it in the ledger, optionally signed with an Ed25519
//! key. The gateway refuses to start unless the newest approval matches the
//! policy it is about to enforce, so editing `intelos.toml` (for example by an
//! agent with write access to the workspace) cannot silently widen where data
//! may go or which models may serve.
//!
//! Signatures only help if the public keys the gateway trusts come from
//! outside the workspace: `intelos serve --policy-key FILE` or
//! `$INTELOS_POLICY_KEYS`, set by whoever runs the gateway, never from
//! `intelos.toml` itself.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::Serialize;
use serde_json::{json, Value};

use crate::evidence::{sha256_hex, NewRecord, Status};
use crate::ledger::{canonical_json, Ledger, Query};
use crate::workspace::Config;

pub const KIND: &str = "policy_approval";
pub const SUBJECT: &str = "policy";
/// Domain separation: a policy signature can never be mistaken for any other
/// signature made with the same key.
const SIG_CONTEXT: &str = "intelligence.os/policy/v1\n";

/// The parts of the configuration that decide where data may go and which
/// models may serve. Posture, gate and CodeProof settings are not included:
/// they do not change what the gateway does.
pub fn document(cfg: &Config) -> Value {
    let mut doc = json!({
        "providers": cfg.providers,
        "models": cfg.models,
        "tasks": cfg.tasks,
        "policy": cfg.policy,
        "gateway": cfg.gateway,
    });
    // Agent contracts are policy too. Added only when declared, so workspaces
    // without agents keep the digest they were approved under.
    if !cfg.agents.is_empty() {
        doc["agents"] = json!(cfg.agents);
    }
    doc
}

/// SHA-256 of the canonical JSON of [`document`]: comments, key order and
/// formatting in `intelos.toml` do not change it.
pub fn digest(cfg: &Config) -> String {
    sha256_hex(canonical_json(&document(cfg)).as_bytes())
}

#[derive(Debug, Clone, Serialize)]
pub struct Approval {
    pub seq: i64,
    pub recorded_at: String,
    pub policy_sha256: String,
    pub public_key: Option<String>,
    pub signature: Option<String>,
    pub approver: Option<String>,
    #[serde(skip)]
    pub document: Value,
}

pub fn latest_approval(ledger: &Ledger) -> Result<Option<Approval>> {
    let recs = ledger.query(&Query {
        source: Some(crate::eval::SOURCE.into()),
        subject: Some(SUBJECT.into()),
        kind: Some(KIND.into()),
        limit: Some(1),
        ..Default::default()
    })?;
    Ok(recs.into_iter().next().map(|r| {
        let d = &r.record.detail;
        let s = |k: &str| d.get(k).and_then(Value::as_str).map(String::from);
        Approval {
            seq: r.seq,
            recorded_at: r.recorded_at.clone(),
            policy_sha256: s("policy_sha256").unwrap_or_default(),
            public_key: s("public_key"),
            signature: s("signature"),
            approver: s("approver"),
            document: d.get("policy").cloned().unwrap_or(Value::Null),
        }
    }))
}

/// Whether the configuration in force is the approved one.
#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub policy_sha256: String,
    pub approved: bool,
    pub approval_seq: Option<i64>,
    /// Public key (hex) of the trusted key that signed the approval.
    pub signed_by: Option<String>,
    pub reason: Option<String>,
    /// What changed since the newest approval, if it does not match.
    pub changes: Vec<String>,
}

/// Check the current configuration against the newest approval. With
/// `trusted` keys, the approval must also carry a valid signature by one of
/// them. Only the newest approval counts: approving a new policy retires the
/// old one, so reverting `intelos.toml` to an older approved version needs a
/// new approval too.
pub fn check(ledger: &Ledger, cfg: &Config, trusted: &[VerifyingKey]) -> Result<Check> {
    let d = digest(cfg);
    let mut c = Check {
        policy_sha256: d.clone(),
        approved: false,
        approval_seq: None,
        signed_by: None,
        reason: None,
        changes: vec![],
    };
    let Some(a) = latest_approval(ledger)? else {
        c.reason = Some("no policy has been approved; run `intelos policy approve`".into());
        return Ok(c);
    };
    c.approval_seq = Some(a.seq);
    if a.policy_sha256 != d {
        c.changes = changes(&a.document, &document(cfg));
        c.reason = Some(format!(
            "intelos.toml changed since the approval in record #{} ({})",
            a.seq,
            if c.changes.is_empty() {
                "see `intelos policy status`".to_string()
            } else {
                c.changes.join("; ")
            }
        ));
        return Ok(c);
    }
    if !trusted.is_empty() {
        match verify_approval(&a, trusted) {
            Ok(k) => c.signed_by = Some(k),
            Err(e) => {
                c.reason = Some(format!("approval #{} is not trusted: {e}", a.seq));
                return Ok(c);
            }
        }
    }
    c.approved = true;
    Ok(c)
}

fn message(policy_sha256: &str) -> Vec<u8> {
    format!("{SIG_CONTEXT}{policy_sha256}").into_bytes()
}

fn verify_approval(a: &Approval, trusted: &[VerifyingKey]) -> Result<String> {
    let (Some(pk), Some(sig)) = (&a.public_key, &a.signature) else {
        bail!("it is not signed, and a trusted policy key is configured");
    };
    let key = parse_public(pk)?;
    if !trusted.iter().any(|t| t.as_bytes() == key.as_bytes()) {
        bail!(
            "it is signed by {}…, which is not a trusted key",
            &pk[..16.min(pk.len())]
        );
    }
    let sig = Signature::from_slice(&hex::decode(sig).context("signature is not hex")?)
        .context("malformed signature")?;
    key.verify(&message(&a.policy_sha256), &sig)
        .map_err(|_| anyhow::anyhow!("the signature does not verify"))?;
    Ok(pk.clone())
}

/// The ledger record approving the current configuration.
pub fn approval_record(
    cfg: &Config,
    key: Option<&SigningKey>,
    approver: Option<&str>,
    note: Option<&str>,
    previous: Option<&Approval>,
) -> NewRecord {
    let d = digest(cfg);
    let doc = document(cfg);
    let (public_key, signature) = match key {
        Some(k) => (
            Some(hex::encode(k.verifying_key().as_bytes())),
            Some(hex::encode(k.sign(&message(&d)).to_bytes())),
        ),
        None => (None, None),
    };
    let changes = previous
        .map(|p| changes(&p.document, &doc))
        .unwrap_or_else(|| vec!["first approval".into()]);
    let at = humantime::format_rfc3339_nanos(std::time::SystemTime::now()).to_string();
    NewRecord {
        source: crate::eval::SOURCE.into(),
        subject: SUBJECT.into(),
        kind: KIND.into(),
        status: Status::Info,
        title: format!(
            "policy {}… approved{}{}",
            &d[..12],
            if signature.is_some() {
                " (signed)"
            } else {
                " (unsigned)"
            },
            approver.map(|a| format!(" by {a}")).unwrap_or_default()
        ),
        payload_sha256: sha256_hex(format!("{d}\0{at}").as_bytes()),
        detail: json!({
            "policy_sha256": d,
            "policy": doc,
            "changes": changes,
            "previous_seq": previous.map(|p| p.seq),
            "approver": approver,
            "note": note,
            "public_key": public_key,
            "signature": signature,
            "signature_scheme": signature.as_ref().map(|_| "ed25519"),
            "at": at,
        }),
    }
}

/// A short, human-readable list of what differs between two policy documents.
pub fn changes(old: &Value, new: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for section in ["providers", "models", "tasks"] {
        let names = |v: &Value| -> Vec<(String, Value)> {
            v.get(section)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|x| {
                    (
                        x.get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("?")
                            .to_string(),
                        x.clone(),
                    )
                })
                .collect()
        };
        let (o, n) = (names(old), names(new));
        for (name, v) in &n {
            match o.iter().find(|(k, _)| k == name) {
                None => out.push(format!("{section}: added {name}")),
                Some((_, ov)) if ov != v => out.push(format!("{section}: changed {name}")),
                _ => {}
            }
        }
        for (name, _) in &o {
            if !n.iter().any(|(k, _)| k == name) {
                out.push(format!("{section}: removed {name}"));
            }
        }
    }
    for section in ["policy", "gateway"] {
        if old.get(section) != new.get(section) {
            out.push(format!("{section} changed"));
        }
    }
    out
}

// ----- keys -----

pub fn parse_public(s: &str) -> Result<VerifyingKey> {
    let b: [u8; 32] = hex::decode(s.trim())
        .context("public key is not hex")?
        .try_into()
        .map_err(|_| anyhow::anyhow!("an Ed25519 public key is 32 bytes"))?;
    VerifyingKey::from_bytes(&b).context("invalid Ed25519 public key")
}

pub fn load_public(path: &Path) -> Result<VerifyingKey> {
    let s = std::fs::read_to_string(path)
        .with_context(|| format!("reading policy key {}", path.display()))?;
    parse_public(&s).with_context(|| format!("in {}", path.display()))
}

pub fn load_signing(path: &Path) -> Result<SigningKey> {
    let s = std::fs::read_to_string(path)
        .with_context(|| format!("reading signing key {}", path.display()))?;
    let b: [u8; 32] = hex::decode(s.trim())
        .context("signing key is not hex")?
        .try_into()
        .map_err(|_| anyhow::anyhow!("an Ed25519 signing key is 32 bytes"))?;
    Ok(SigningKey::from_bytes(&b))
}

/// Trusted keys: explicit files plus `$INTELOS_POLICY_KEYS` (paths separated
/// by `:`). Both are chosen by whoever starts the gateway.
pub fn trusted_keys(files: &[PathBuf]) -> Result<Vec<VerifyingKey>> {
    let mut paths: Vec<PathBuf> = files.to_vec();
    if let Some(v) = std::env::var_os("INTELOS_POLICY_KEYS") {
        paths.extend(std::env::split_paths(&v).filter(|p| !p.as_os_str().is_empty()));
    }
    paths.iter().map(|p| load_public(p)).collect()
}

/// Write `<prefix>.key` (secret, mode 0600) and `<prefix>.pub`.
pub fn keygen(prefix: &Path) -> Result<(PathBuf, PathBuf)> {
    let secret = prefix.with_extension("key");
    let public = prefix.with_extension("pub");
    if secret.exists() || public.exists() {
        bail!(
            "{} or {} already exists",
            secret.display(),
            public.display()
        );
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| anyhow::anyhow!("no system randomness: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o
            .open(&secret)
            .with_context(|| format!("creating {}", secret.display()))?;
        writeln!(f, "{}", hex::encode(seed))?;
    }
    std::fs::write(
        &public,
        format!("{}\n", hex::encode(key.verifying_key().as_bytes())),
    )?;
    Ok((secret, public))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(extra: &str) -> Config {
        toml::from_str(&format!(
            "[[providers]]\nname = \"p\"\nbase_url = \"http://127.0.0.1:1/v1\"\nlocation = \"owned\"\n\
             [[models]]\nname = \"m\"\nprovider = \"p\"\n{extra}"
        ))
        .unwrap()
    }

    #[test]
    fn digest_ignores_formatting_but_not_content() {
        let a = cfg("");
        let b: Config = toml::from_str(
            "# a comment\n[[models]]\nprovider = \"p\"\nname = \"m\"\n\
             [[providers]]\nlocation = \"owned\"\nname = \"p\"\nbase_url = \"http://127.0.0.1:1/v1\"\n",
        )
        .unwrap();
        assert_eq!(digest(&a), digest(&b));
        let c = cfg("[policy.classes]\nsecret = [\"owned\"]\n");
        assert_ne!(digest(&a), digest(&c));
    }

    #[test]
    fn workspaces_without_agents_keep_their_digest() {
        // Adding agent contracts to the policy document must not invalidate
        // approvals made before agents existed.
        let doc = document(&cfg(""));
        assert!(doc.get("agents").is_none(), "{doc}");
        let with = cfg("[[agents]]\nname = \"a\"\nmin_trials = 1\n\
             [[agents.contracts]]\nid = \"c\"\nkind = \"max_tool_calls\"\nlimit = 3\n");
        assert_ne!(digest(&cfg("")), digest(&with));
    }

    #[test]
    fn approval_must_match_and_be_signed_by_a_trusted_key() {
        let mut l = Ledger::open_in_memory().unwrap();
        let c = cfg("");
        assert!(!check(&l, &c, &[]).unwrap().approved, "nothing approved");

        let dir = tempfile::tempdir().unwrap();
        let (sk, pk) = keygen(&dir.path().join("alice")).unwrap();
        let alice = load_signing(&sk).unwrap();
        let alice_pub = load_public(&pk).unwrap();
        let (sk2, _) = keygen(&dir.path().join("mallory")).unwrap();
        let mallory = load_signing(&sk2).unwrap();

        // Unsigned approval: fine without trusted keys, refused with them.
        l.append(approval_record(&c, None, None, None, None))
            .unwrap();
        assert!(check(&l, &c, &[]).unwrap().approved);
        assert!(!check(&l, &c, &[alice_pub]).unwrap().approved);

        // Signed by an untrusted key.
        let prev = latest_approval(&l).unwrap();
        l.append(approval_record(
            &c,
            Some(&mallory),
            None,
            None,
            prev.as_ref(),
        ))
        .unwrap();
        let r = check(&l, &c, &[alice_pub]).unwrap();
        assert!(!r.approved);
        assert!(r.reason.unwrap().contains("not a trusted key"));

        // Signed by the trusted key.
        let prev = latest_approval(&l).unwrap();
        l.append(approval_record(
            &c,
            Some(&alice),
            Some("alice"),
            None,
            prev.as_ref(),
        ))
        .unwrap();
        let r = check(&l, &c, &[alice_pub]).unwrap();
        assert!(r.approved, "{r:?}");
        assert!(r.signed_by.is_some());

        // Any change to the policy un-approves it, and says what changed.
        let widened = cfg("[policy.classes]\nrestricted = [\"owned\", \"external\"]\n");
        let r = check(&l, &widened, &[alice_pub]).unwrap();
        assert!(!r.approved);
        assert_eq!(r.changes, vec!["policy changed".to_string()]);
    }

    #[test]
    fn a_tampered_signature_does_not_verify() {
        let mut l = Ledger::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (sk, pk) = keygen(&dir.path().join("k")).unwrap();
        let key = load_signing(&sk).unwrap();
        let c = cfg("");
        let mut rec = approval_record(&c, Some(&key), None, None, None);
        // A signature over another policy's digest, copied onto this one.
        let other = cfg("[policy]\nprefer = \"quality\"\n");
        let forged = hex::encode(key.sign(&message(&digest(&other))).to_bytes());
        rec.detail["signature"] = json!(forged);
        l.append(rec).unwrap();
        let r = check(&l, &c, &[load_public(&pk).unwrap()]).unwrap();
        assert!(!r.approved);
        assert!(r.reason.unwrap().contains("does not verify"));
    }
}
