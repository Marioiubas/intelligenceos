//! Text and markdown output.

use std::fmt::Write;

use crate::evidence::{Record, Status};
use crate::posture::{GateResult, Posture};

fn badge(s: Status) -> &'static str {
    match s {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        Status::Inconclusive => "INCONCLUSIVE",
        Status::Info => "INFO",
    }
}

fn icon(s: Status) -> &'static str {
    match s {
        Status::Pass => "✔",
        Status::Fail => "✘",
        Status::Inconclusive => "?",
        Status::Info => "·",
    }
}

pub fn posture_text(p: &Posture) -> String {
    let mut out = String::new();
    let (pass, fail, inc) = p.counts();
    let _ = writeln!(
        out,
        "Intelligence OS posture: {}  ({pass} pass, {fail} fail, {inc} inconclusive)",
        badge(p.verdict)
    );
    if p.entries.is_empty() {
        let _ = writeln!(out, "\n  No evidence yet. Ingest some:");
        let _ = writeln!(
            out,
            "    intelos ingest codeproof <project>     # after `codeproof verify`"
        );
        let _ = writeln!(
            out,
            "    intelos ingest neuralsurgeon <runs/>   # after a recorded, analyzed run"
        );
        let _ = writeln!(
            out,
            "    intelos mesh -- submit --wait ...      # run a ComputeMesh job and record it"
        );
        return out;
    }
    let width = p
        .entries
        .iter()
        .map(|e| e.source.len() + e.subject.len() + 1)
        .max()
        .unwrap_or(0);
    let _ = writeln!(out);
    for e in &p.entries {
        let key = format!("{}/{}", e.source, e.subject);
        let _ = writeln!(
            out,
            "  {} {:<width$}  #{:<4} {}  {}",
            icon(e.effective),
            key,
            e.seq,
            e.recorded_at,
            e.title
        );
        if let Some(why) = &e.stale {
            let _ = writeln!(out, "    {:<width$}  stale: {why}", "");
        }
    }
    out
}

pub fn posture_markdown(p: &Posture) -> String {
    let mut out = String::new();
    let (pass, fail, inc) = p.counts();
    let _ = writeln!(
        out,
        "## Intelligence OS posture: **{}**\n",
        badge(p.verdict)
    );
    let _ = writeln!(
        out,
        "{pass} pass · {fail} fail · {inc} inconclusive · generated {}\n",
        p.generated_at
    );
    if p.entries.is_empty() {
        let _ = writeln!(out, "_No evidence in the ledger._");
        return out;
    }
    let _ = writeln!(out, "| | Source | Subject | Evidence | Recorded | Record |");
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for e in &p.entries {
        let mut title = e.title.replace('|', "\\|");
        if let Some(why) = &e.stale {
            let _ = write!(title, " _(stale: {})_", why.replace('|', "\\|"));
        }
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | #{} |",
            icon(e.effective),
            e.source,
            e.subject,
            title,
            e.recorded_at,
            e.seq
        );
    }
    out
}

pub fn gate_text(g: &GateResult) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Gate: {}", badge(g.verdict));
    for c in &g.checks {
        let _ = writeln!(
            out,
            "  {} {:<28} {}",
            icon(c.verdict),
            c.requirement,
            c.reason
        );
    }
    out
}

pub fn log_line(r: &Record) -> String {
    format!(
        "#{:<4} {}  {} {:<12} {:<20} {}",
        r.seq,
        r.recorded_at,
        icon(r.record.status),
        badge(r.record.status),
        format!("{}/{}", r.record.source, r.record.subject),
        r.record.title
    )
}

pub fn record_text(r: &Record) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Record #{}  {}", r.seq, badge(r.record.status));
    let _ = writeln!(out, "  source:   {}", r.record.source);
    let _ = writeln!(out, "  subject:  {}", r.record.subject);
    let _ = writeln!(out, "  kind:     {}", r.record.kind);
    let _ = writeln!(out, "  title:    {}", r.record.title);
    let _ = writeln!(out, "  recorded: {}", r.recorded_at);
    let _ = writeln!(out, "  payload:  sha256:{}", r.record.payload_sha256);
    let _ = writeln!(out, "  hash:     {}", r.hash);
    let _ = writeln!(out, "  prev:     {}", r.prev_hash);
    let _ = writeln!(
        out,
        "  detail:\n{}",
        indent(
            &serde_json::to_string_pretty(&r.record.detail).unwrap_or_default(),
            4
        )
    );
    out
}

fn indent(s: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    s.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
