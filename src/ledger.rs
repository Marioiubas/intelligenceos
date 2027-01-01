//! The evidence ledger: an append-only, hash-chained SQLite table.
//!
//! Every record stores the hash of the record before it, and its own hash is a
//! SHA-256 over a canonical JSON encoding of its fields plus that previous
//! hash. `verify` walks the chain and recomputes every hash, so an edited,
//! inserted or reordered record is detected. SQLite triggers refuse UPDATE and
//! DELETE, so the ledger cannot be changed through normal SQL either.
//!
//! What this does **not** protect against: someone with write access to the
//! file who rewrites the whole chain from the point they changed, or who drops
//! the newest records. Detecting that needs the head hash stored somewhere
//! else (a signed checkpoint, a commit): `intelos verify` prints it for that, and
//! `intelos verify --expect-head HASH` checks the ledger against it.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde_json::Value;

use crate::evidence::{sha256_hex, NewRecord, Record, Status};

pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const SCHEMA_VERSION: i32 = 1;
/// Version of the hash material layout. Bumping it is a format change.
const HASH_VERSION: u64 = 1;

pub struct Ledger {
    conn: Connection,
}

/// Result of appending a record.
#[derive(Debug, Clone)]
pub struct Appended {
    pub record: Record,
    /// True when an identical record (same source, subject, kind and payload)
    /// already existed; `record` is then that existing record.
    pub duplicate: bool,
    /// For a duplicate: the newer record with a verdict about the same
    /// (source, subject, kind), if there is one. That record counts, not this
    /// one, and reading the same artifact again does not change it.
    pub superseded_by: Option<i64>,
}

/// A record that appeared while a decision was being made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newer {
    pub seq: i64,
    pub kind: String,
    pub subject: String,
}

/// Filter for [`Ledger::query`].
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub source: Option<String>,
    pub subject: Option<String>,
    pub kind: Option<String>,
    pub status: Option<Status>,
    pub limit: Option<usize>,
}

/// Outcome of [`Ledger::verify`].
#[derive(Debug, Clone, serde::Serialize)]
pub struct VerifyReport {
    pub ok: bool,
    pub records: usize,
    /// Hash of the newest record (`GENESIS` for an empty ledger). Store it
    /// outside the ledger to detect truncation or a rewritten chain.
    pub head: String,
    /// First problem found, if any.
    pub error: Option<String>,
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("creating {}", dir.display()))?;
            }
        }
        let conn =
            Connection::open(path).with_context(|| format!("opening ledger {}", path.display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            bail!("ledger schema version {version} is newer than this intelos supports ({SCHEMA_VERSION}); upgrade intelos");
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS records (
                seq            INTEGER PRIMARY KEY AUTOINCREMENT,
                hash           TEXT NOT NULL UNIQUE,
                prev_hash      TEXT NOT NULL,
                recorded_at    TEXT NOT NULL,
                source         TEXT NOT NULL,
                subject        TEXT NOT NULL,
                kind           TEXT NOT NULL,
                status         TEXT NOT NULL,
                title          TEXT NOT NULL,
                detail         TEXT NOT NULL,
                payload_sha256 TEXT NOT NULL,
                UNIQUE (source, subject, kind, payload_sha256)
             );
             CREATE INDEX IF NOT EXISTS records_key ON records (source, subject, kind, seq);
             CREATE TRIGGER IF NOT EXISTS records_no_update BEFORE UPDATE ON records
                BEGIN SELECT RAISE(ABORT, 'the evidence ledger is append-only'); END;
             CREATE TRIGGER IF NOT EXISTS records_no_delete BEFORE DELETE ON records
                BEGIN SELECT RAISE(ABORT, 'the evidence ledger is append-only'); END;",
        )?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self { conn })
    }

    /// Append a record stamped with the current time.
    pub fn append(&mut self, new: NewRecord) -> Result<Appended> {
        let now = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
        self.append_at(new, &now)
    }

    /// Append a record with an explicit `recorded_at` (RFC 3339). Idempotent:
    /// an identical (source, subject, kind, payload) returns the existing record.
    pub fn append_at(&mut self, new: NewRecord, recorded_at: &str) -> Result<Appended> {
        self.insert(new, recorded_at, None)?
            .map_err(|n| anyhow::anyhow!("unexpected conflict with record #{}", n.seq))
    }

    /// Append a decision that was made from the records up to `since`
    /// ([`newest_seq`](Self::newest_seq), read before anything else). If a
    /// record of one of `kinds` was added after that, nothing is written and
    /// the first such record is returned: the decision may no longer hold.
    /// The check and the append are one transaction, so no other program can
    /// write between them.
    pub fn append_unless_newer(
        &mut self,
        new: NewRecord,
        since: i64,
        kinds: &[&str],
    ) -> Result<std::result::Result<Appended, Newer>> {
        let now = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
        self.insert(new, &now, Some((since, kinds)))
    }

    /// Append what a built-in reader read, or an agent reported, just now,
    /// oldest first. Unlike an
    /// envelope, a reading is a check that ran again: it is a repetition only
    /// if the *newest* records of its (source, subject, kind) already say the
    /// same, with the same status. A result that comes back after another one
    /// is a new record, so the newest check always counts.
    ///
    /// `per` names a field of `detail` that tells independent items of one
    /// subject apart; each is then compared with its own records only.
    ///
    /// All of it is one transaction. The result has one entry per reading.
    pub fn append_readings(
        &mut self,
        readings: Vec<NewRecord>,
        per: Option<&str>,
    ) -> Result<Vec<Appended>> {
        let now = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let item = |r: &NewRecord| per.map(|f| (f, r.detail[f].clone()));
        let key = |r: &NewRecord| {
            let item = item(r).map(|(_, v)| v.to_string());
            (r.source.clone(), r.subject.clone(), r.kind.clone(), item)
        };
        // The readings of each group. Equal ones in a row are one reading:
        // the later ones only point to the first.
        let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        let mut same_as: Vec<usize> = Vec::new();
        for (i, r) in readings.iter().enumerate() {
            let group = groups.entry(key(r)).or_default();
            let equal = |j: &&usize| {
                let j = &readings[**j];
                j.payload_sha256 == r.payload_sha256 && j.status == r.status
            };
            match group.last().filter(equal) {
                Some(j) => same_as.push(*j),
                None => {
                    group.push(i);
                    same_as.push(i);
                }
            }
        }
        // The records that already hold readings: the longest run of newest
        // records of a group that its readings begin with.
        let mut held: BTreeMap<usize, Record> = BTreeMap::new();
        for members in groups.values() {
            let first = &readings[members[0]];
            let newest = newest_of(&tx, first, item(first).as_ref(), members.len() + 1)?;
            let begins_with = |n: &usize| {
                (0..*n).all(|i| {
                    let at = newest.len() - n + i;
                    let before = at.checked_sub(1).map(|b| &newest[b]);
                    holds(&newest[at], before, &readings[members[i]])
                })
            };
            let most = members.len().min(newest.len());
            let n = (1..=most).rev().find(begins_with).unwrap_or(0);
            held.extend(
                members
                    .iter()
                    .copied()
                    .zip(newest[newest.len() - n..].iter().cloned()),
            );
        }
        let mut out: Vec<Appended> = Vec::new();
        for (i, mut new) in readings.into_iter().enumerate() {
            let old = match same_as[i] {
                j if j < i => Some(out[j].record.clone()),
                _ => held.remove(&i),
            };
            if let Some(record) = old {
                out.push(Appended {
                    superseded_by: superseded_by(&tx, &record)?,
                    record,
                    duplicate: true,
                });
                continue;
            }
            let known: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM records WHERE source = ?1
                 AND subject = ?2 AND kind = ?3 AND payload_sha256 = ?4)",
                params![new.source, new.subject, new.kind, new.payload_sha256],
                |r| r.get(0),
            )?;
            if known {
                let last = newest_of(&tx, &new, item(&new).as_ref(), 1)?;
                let last = last.last().map_or(GENESIS, |r| r.hash.as_str());
                new.payload_sha256 = again(&new.payload_sha256, last);
            }
            out.push(Appended {
                record: write(&tx, new, &now)?,
                duplicate: false,
                superseded_by: None,
            });
        }
        tx.commit()?;
        Ok(out)
    }

    /// `seq` of the newest record; 0 for an empty ledger.
    pub fn newest_seq(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM records", [], |r| {
                r.get(0)
            })?)
    }

    fn insert(
        &mut self,
        new: NewRecord,
        recorded_at: &str,
        unless_newer: Option<(i64, &[&str])>,
    ) -> Result<std::result::Result<Appended, Newer>> {
        humantime::parse_rfc3339(recorded_at)
            .with_context(|| format!("invalid timestamp {recorded_at:?}"))?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((since, kinds)) = unless_newer {
            let mut stmt =
                tx.prepare("SELECT seq, kind, subject FROM records WHERE seq > ?1 ORDER BY seq")?;
            let mut rows = stmt.query([since])?;
            while let Some(r) = rows.next()? {
                let kind: String = r.get(1)?;
                if kinds.contains(&kind.as_str()) {
                    return Ok(Err(Newer {
                        seq: r.get(0)?,
                        kind,
                        subject: r.get(2)?,
                    }));
                }
            }
        }
        let existing = tx
            .query_row(
                "SELECT * FROM records WHERE source = ?1 AND subject = ?2 AND kind = ?3 AND payload_sha256 = ?4",
                params![new.source, new.subject, new.kind, new.payload_sha256],
                row_to_record,
            )
            .optional()?;
        if let Some(record) = existing {
            let record = record?;
            return Ok(Ok(Appended {
                superseded_by: superseded_by(&tx, &record)?,
                record,
                duplicate: true,
            }));
        }
        let record = write(&tx, new, recorded_at)?;
        tx.commit()?;
        Ok(Ok(Appended {
            record,
            duplicate: false,
            superseded_by: None,
        }))
    }

    pub fn get(&self, seq: i64) -> Result<Option<Record>> {
        self.conn
            .query_row("SELECT * FROM records WHERE seq = ?1", [seq], row_to_record)
            .optional()?
            .transpose()
    }

    /// Records matching `q`, newest first.
    pub fn query(&self, q: &Query) -> Result<Vec<Record>> {
        let mut sql = String::from("SELECT * FROM records WHERE 1=1");
        let mut args: Vec<String> = Vec::new();
        for (col, val) in [
            ("source", &q.source),
            ("subject", &q.subject),
            ("kind", &q.kind),
        ] {
            if let Some(v) = val {
                args.push(v.clone());
                sql.push_str(&format!(" AND {col} = ?{}", args.len()));
            }
        }
        if let Some(s) = q.status {
            args.push(s.as_str().to_string());
            sql.push_str(&format!(" AND status = ?{}", args.len()));
        }
        sql.push_str(" ORDER BY seq DESC");
        if let Some(n) = q.limit {
            sql.push_str(&format!(" LIMIT {n}"));
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row_to_record)?;
        rows.map(|r| r?).collect()
    }

    /// The newest verdict-bearing record (status other than `info`) for every
    /// (source, subject, kind), ordered by source, subject, kind.
    pub fn latest(&self) -> Result<Vec<Record>> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM records WHERE seq IN (
                SELECT MAX(seq) FROM records WHERE status != 'info' GROUP BY source, subject, kind
             ) ORDER BY source, subject, kind",
        )?;
        let rows = stmt.query_map([], row_to_record)?;
        rows.map(|r| r?).collect()
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM records", [], |r| r.get::<_, i64>(0))?
            as usize)
    }

    /// Walk the whole chain and recompute every hash.
    pub fn verify(&self) -> Result<VerifyReport> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM records ORDER BY seq ASC")?;
        let mut rows = stmt.query([])?;
        let mut expected_prev = GENESIS.to_string();
        let mut n = 0usize;
        while let Some(row) = rows.next()? {
            n += 1;
            let seq: i64 = row.get("seq")?;
            let rec = match row_to_record(row)? {
                Ok(r) => r,
                Err(e) => {
                    return Ok(broken(
                        n,
                        &expected_prev,
                        format!("record {seq} is unreadable: {e}"),
                    ))
                }
            };
            if rec.prev_hash != expected_prev {
                return Ok(broken(
                    n,
                    &expected_prev,
                    format!("record {seq} does not link to the record before it (chain broken)"),
                ));
            }
            let detail: String = row.get("detail")?;
            let recomputed = record_hash(&rec.prev_hash, &rec.recorded_at, &rec.record, &detail);
            if recomputed != rec.hash {
                return Ok(broken(
                    n,
                    &expected_prev,
                    format!("record {seq} was modified after it was written (hash mismatch)"),
                ));
            }
            if canonical_json(&rec.record.detail) != detail {
                return Ok(broken(
                    n,
                    &expected_prev,
                    format!("record {seq} has non-canonical detail"),
                ));
            }
            expected_prev = rec.hash;
        }
        Ok(VerifyReport {
            ok: true,
            records: n,
            head: expected_prev,
            error: None,
        })
    }

    /// Whether a record with this hash is in the ledger. Together with
    /// [`verify`](Self::verify) and a head hash kept elsewhere this shows that
    /// nothing up to that record was rewritten or dropped.
    pub fn has_hash(&self, hash: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM records WHERE hash = ?1", [hash], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Raw connection, for tests that need to simulate tampering.
    #[doc(hidden)]
    pub fn raw_connection(&self) -> &Connection {
        &self.conn
    }
}

/// The `n` newest records of `like`'s (source, subject, kind), and of one item
/// of it if `item` is given as the `detail` field's value; oldest first.
fn newest_of(
    tx: &Transaction<'_>,
    like: &NewRecord,
    item: Option<&(&str, Value)>,
    n: usize,
) -> Result<Vec<Record>> {
    let mut stmt = tx.prepare_cached(
        "SELECT * FROM records WHERE source = ?1 AND subject = ?2 AND kind = ?3 ORDER BY seq DESC",
    )?;
    let mut rows = stmt.query(params![like.source, like.subject, like.kind])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        if out.len() == n {
            break;
        }
        let r = row_to_record(row)??;
        if item.is_none_or(|(field, v)| r.record.detail[field] == *v) {
            out.push(r);
        }
    }
    out.reverse();
    Ok(out)
}

/// Whether `r` is a record of the reading `new`. `before` is the record that
/// came before it, for a reading that was recorded [`again`].
fn holds(r: &Record, before: Option<&Record>, new: &NewRecord) -> bool {
    let p = &r.record.payload_sha256;
    r.record.status == new.status
        && (*p == new.payload_sha256
            || before.is_some_and(|b| *p == again(&new.payload_sha256, &b.hash)))
}

/// The `payload_sha256` of a reading that comes back after another one. Records
/// are unique on it, so it also names the record the reading comes after.
fn again(payload_sha256: &str, after: &str) -> String {
    sha256_hex(format!("{payload_sha256}\0again-after={after}").as_bytes())
}

/// The newest record that counts instead of `r`, if there is one.
fn superseded_by(tx: &Transaction<'_>, r: &Record) -> Result<Option<i64>> {
    Ok(tx.query_row(
        "SELECT MAX(seq) FROM records
         WHERE source = ?1 AND subject = ?2 AND kind = ?3 AND status != 'info' AND seq > ?4",
        params![r.record.source, r.record.subject, r.record.kind, r.seq],
        |row| row.get(0),
    )?)
}

/// Add `new` to the end of the chain.
fn write(tx: &Transaction<'_>, new: NewRecord, recorded_at: &str) -> Result<Record> {
    let prev_hash: String = tx
        .query_row(
            "SELECT hash FROM records ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| GENESIS.to_string());
    let detail = canonical_json(&new.detail);
    let hash = record_hash(&prev_hash, recorded_at, &new, &detail);
    tx.execute(
        "INSERT INTO records (hash, prev_hash, recorded_at, source, subject, kind, status, title, detail, payload_sha256)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            hash,
            prev_hash,
            recorded_at,
            new.source,
            new.subject,
            new.kind,
            new.status.as_str(),
            new.title,
            detail,
            new.payload_sha256
        ],
    )?;
    Ok(Record {
        seq: tx.last_insert_rowid(),
        hash,
        prev_hash,
        recorded_at: recorded_at.to_string(),
        record: new,
    })
}

fn broken(n: usize, head: &str, error: String) -> VerifyReport {
    VerifyReport {
        ok: false,
        records: n,
        head: head.to_string(),
        error: Some(error),
    }
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<Result<Record>> {
    let status: String = row.get("status")?;
    let detail: String = row.get("detail")?;
    let parsed = (|| -> Result<Record> {
        Ok(Record {
            seq: row.get("seq")?,
            hash: row.get("hash")?,
            prev_hash: row.get("prev_hash")?,
            recorded_at: row.get("recorded_at")?,
            record: NewRecord {
                source: row.get("source")?,
                subject: row.get("subject")?,
                kind: row.get("kind")?,
                status: status.parse()?,
                title: row.get("title")?,
                detail: serde_json::from_str(&detail).context("detail is not valid JSON")?,
                payload_sha256: row.get("payload_sha256")?,
            },
        })
    })();
    Ok(parsed)
}

fn record_hash(
    prev_hash: &str,
    recorded_at: &str,
    r: &NewRecord,
    canonical_detail: &str,
) -> String {
    // Field order is fixed and every string is JSON-escaped, so the material
    // is unambiguous. The detail is already canonical JSON.
    let material = format!(
        "{{\"v\":{HASH_VERSION},\"prev_hash\":{},\"recorded_at\":{},\"source\":{},\"subject\":{},\"kind\":{},\"status\":{},\"title\":{},\"payload_sha256\":{},\"detail\":{}}}",
        json_str(prev_hash),
        json_str(recorded_at),
        json_str(&r.source),
        json_str(&r.subject),
        json_str(&r.kind),
        json_str(r.status.as_str()),
        json_str(&r.title),
        json_str(&r.payload_sha256),
        canonical_detail,
    );
    sha256_hex(material.as_bytes())
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).expect("string serialization cannot fail")
}

/// Deterministic JSON: object keys sorted, no whitespace. Independent of
/// serde_json's `preserve_order` feature.
pub fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&json_str(k));
                out.push(':');
                write_canonical(&map[*k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rec(subject: &str, status: Status, payload: &str) -> NewRecord {
        NewRecord {
            source: "codeproof".into(),
            subject: subject.into(),
            kind: "verification".into(),
            status,
            title: format!("{subject} {status}"),
            detail: json!({"b": 1, "a": [3, {"z": 1, "y": 2}]}),
            payload_sha256: sha256_hex(payload.as_bytes()),
        }
    }

    #[test]
    fn floats_in_detail_verify_after_reading_back() {
        // Regression: without serde_json's exact float parsing, some floats
        // (such as a Wilson interval bound) read back one ulp off, and
        // `verify` reported an untouched record as tampered.
        let mut l = Ledger::open_in_memory().unwrap();
        let xs: Vec<f64> = (1..2000).map(|i| (i as f64 * 0.7919).sin() / 3.0).collect();
        let mut r = rec("s", Status::Info, "floats");
        r.detail = serde_json::json!({"xs": xs, "sum": 0.1 + 0.2});
        l.append(r).unwrap();
        let v = l.verify().unwrap();
        assert!(v.ok, "{:?}", v.error);
    }

    #[test]
    fn chain_links_and_verifies() {
        let mut l = Ledger::open_in_memory().unwrap();
        let a = l
            .append_at(rec("p", Status::Fail, "1"), "2026-12-01T00:00:00Z")
            .unwrap();
        let b = l
            .append_at(rec("p", Status::Pass, "2"), "2026-12-02T00:00:00Z")
            .unwrap();
        assert_eq!(a.record.prev_hash, GENESIS);
        assert_eq!(b.record.prev_hash, a.record.hash);
        let v = l.verify().unwrap();
        assert!(v.ok, "{v:?}");
        assert_eq!(v.records, 2);
        assert_eq!(v.head, b.record.hash);
    }

    #[test]
    fn a_decision_is_not_recorded_after_newer_evidence() {
        let mut l = Ledger::open_in_memory().unwrap();
        assert_eq!(l.newest_seq().unwrap(), 0);
        l.append(rec("a", Status::Pass, "1")).unwrap();
        let since = l.newest_seq().unwrap();
        let mut other = rec("a", Status::Info, "2");
        other.kind = "inference".into();
        l.append(other).unwrap();
        // Records of other kinds do not matter.
        let new = rec("a", Status::Pass, "3");
        let ok = l.append_unless_newer(new, since, &["verification"]);
        assert_eq!(ok.unwrap().unwrap().record.seq, 3);
        // One of these kinds does, and nothing is written.
        let new = rec("a", Status::Pass, "4");
        let newer = l.append_unless_newer(new, since, &["verification"]);
        assert_eq!(newer.unwrap().unwrap_err().seq, 3);
        assert_eq!(l.count().unwrap(), 3);
        assert!(l.verify().unwrap().ok);
    }

    #[test]
    fn a_repeated_record_names_the_newer_one_that_counts() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append(rec("a", Status::Fail, "1")).unwrap();
        let again = l.append(rec("a", Status::Fail, "1")).unwrap();
        assert!(again.duplicate && again.superseded_by.is_none());
        l.append(rec("a", Status::Pass, "2")).unwrap();
        l.append(rec("b", Status::Pass, "3")).unwrap();
        let again = l.append(rec("a", Status::Fail, "1")).unwrap();
        assert_eq!((again.record.seq, again.superseded_by), (1, Some(2)));
    }

    /// Read `payloads` in one call; `seq` of each, negative if nothing was written.
    fn read(l: &mut Ledger, payloads: &[&str], per: Option<&str>) -> Vec<i64> {
        let readings = payloads.iter().map(|p| {
            let status = if p.starts_with('f') {
                Status::Fail
            } else {
                Status::Pass
            };
            let mut r = rec("a", status, p);
            r.detail = json!({"item": p.split(':').nth(1)});
            r
        });
        let out = l.append_readings(readings.collect(), per).unwrap();
        out.iter()
            .map(|a| a.record.seq * if a.duplicate { -1 } else { 1 })
            .collect()
    }

    #[test]
    fn a_reading_is_a_repetition_only_of_the_newest_record() {
        let mut l = Ledger::open_in_memory().unwrap();
        for (payload, seq) in [
            ("f", 1),
            ("f", -1),
            ("p", 2),
            ("f", 3),
            ("f", -3),
            ("p", 4),
            ("p", -4),
            ("f", 5),
            ("f", -5),
        ] {
            assert_eq!(read(&mut l, &[payload], None), [seq], "{payload}");
        }
        // The same report with another status is another result.
        let mut other = rec("a", Status::Inconclusive, "f");
        other.detail = json!({});
        let a = l.append_readings(vec![other], None).unwrap();
        assert!(!a[0].duplicate);
        assert!(l.verify().unwrap().ok);
        // An envelope with a payload seen before stays the first one.
        assert_eq!(l.append(rec("a", Status::Fail, "f")).unwrap().record.seq, 1);
    }

    #[test]
    fn several_readings_of_one_subject_are_compared_together() {
        let mut l = Ledger::open_in_memory().unwrap();
        assert_eq!(read(&mut l, &["f1", "p2"], None), [1, 2]);
        assert_eq!(read(&mut l, &["f1", "p2"], None), [-1, -2]);
        // A new one at the end, then only the last two.
        assert_eq!(read(&mut l, &["f1", "p2", "f3"], None), [-1, -2, 3]);
        assert_eq!(read(&mut l, &["p2", "f3"], None), [-2, -3]);
        // An old one alone is read now, and all of them end with the last.
        assert_eq!(read(&mut l, &["f1"], None), [4]);
        assert_eq!(read(&mut l, &["f1", "p2", "f3"], None), [-4, 5, 6]);
        assert_eq!(read(&mut l, &["f1", "p2", "f3"], None), [-4, -5, -6]);
        assert_eq!(read(&mut l, &["p4", "p4"], None), [7, -7]);
        assert_eq!(read(&mut l, &["p4", "p4"], None), [-7, -7]);
        assert_eq!(read(&mut l, &["p4", "p4", "f5"], None), [-7, -7, 8]);
        assert_eq!(read(&mut l, &["p4", "p4", "f5"], None), [-7, -7, -8]);
        assert!(l.verify().unwrap().ok);
    }

    #[test]
    fn independent_items_of_one_subject_are_compared_alone() {
        let mut l = Ledger::open_in_memory().unwrap();
        let per = Some("item");
        assert_eq!(read(&mut l, &["p:x", "p:y"], per), [1, 2]);
        // In any order, and with a new item first.
        assert_eq!(read(&mut l, &["p:z", "p:y", "p:x"], per), [3, -2, -1]);
        assert_eq!(read(&mut l, &["f:x"], per), [4]);
        assert_eq!(read(&mut l, &["p:x", "p:y"], per), [5, -2]);
        assert!(l.verify().unwrap().ok);
    }

    #[test]
    fn identical_payload_is_deduplicated() {
        let mut l = Ledger::open_in_memory().unwrap();
        let a = l.append(rec("p", Status::Pass, "same")).unwrap();
        let b = l.append(rec("p", Status::Pass, "same")).unwrap();
        assert!(!a.duplicate);
        assert!(b.duplicate);
        assert_eq!(a.record.seq, b.record.seq);
        assert_eq!(l.count().unwrap(), 1);
    }

    #[test]
    fn update_and_delete_are_refused() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append(rec("p", Status::Fail, "1")).unwrap();
        let c = l.raw_connection();
        assert!(c.execute("UPDATE records SET status = 'pass'", []).is_err());
        assert!(c.execute("DELETE FROM records", []).is_err());
    }

    #[test]
    fn tampering_is_detected() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append_at(rec("p", Status::Fail, "1"), "2026-12-01T00:00:00Z")
            .unwrap();
        l.append_at(rec("p", Status::Fail, "2"), "2026-12-02T00:00:00Z")
            .unwrap();
        let c = l.raw_connection();
        // An attacker with file access can drop the trigger and flip a verdict.
        c.execute_batch(
            "DROP TRIGGER records_no_update; UPDATE records SET status = 'pass' WHERE seq = 1;",
        )
        .unwrap();
        let v = l.verify().unwrap();
        assert!(!v.ok);
        assert!(v.error.unwrap().contains("record 1 was modified"));
    }

    #[test]
    fn removed_middle_record_breaks_the_chain() {
        let mut l = Ledger::open_in_memory().unwrap();
        for i in 0..3 {
            l.append_at(
                rec("p", Status::Pass, &i.to_string()),
                "2026-12-01T00:00:00Z",
            )
            .unwrap();
        }
        let c = l.raw_connection();
        c.execute_batch("DROP TRIGGER records_no_delete; DELETE FROM records WHERE seq = 2;")
            .unwrap();
        let v = l.verify().unwrap();
        assert!(!v.ok);
        assert!(v.error.unwrap().contains("record 3 does not link"));
    }

    #[test]
    fn latest_ignores_info_and_takes_newest() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append(rec("p", Status::Fail, "1")).unwrap();
        l.append(rec("p", Status::Pass, "2")).unwrap();
        l.append(rec("p", Status::Info, "3")).unwrap();
        l.append(rec("q", Status::Inconclusive, "4")).unwrap();
        let latest = l.latest().unwrap();
        assert_eq!(latest.len(), 2);
        assert_eq!(latest[0].record.subject, "p");
        assert_eq!(latest[0].record.status, Status::Pass);
        assert_eq!(latest[1].record.status, Status::Inconclusive);
    }

    #[test]
    fn query_filters() {
        let mut l = Ledger::open_in_memory().unwrap();
        l.append(rec("p", Status::Fail, "1")).unwrap();
        l.append(rec("q", Status::Pass, "2")).unwrap();
        let got = l
            .query(&Query {
                status: Some(Status::Pass),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].record.subject, "q");
        let got = l
            .query(&Query {
                limit: Some(1),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(got[0].record.subject, "q", "newest first");
    }

    #[test]
    fn canonical_json_sorts_keys_recursively() {
        assert_eq!(
            canonical_json(&json!({"b": 1, "a": [{"z": 1, "y": "é"}]})),
            r#"{"a":[{"y":"é","z":1}],"b":1}"#
        );
    }

    #[test]
    fn rejects_bad_timestamp() {
        let mut l = Ledger::open_in_memory().unwrap();
        assert!(l
            .append_at(rec("p", Status::Pass, "1"), "yesterday")
            .is_err());
    }
}
