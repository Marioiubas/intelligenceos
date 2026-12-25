//! Text and markdown output.

use std::fmt::Write;

use crate::evidence::{Record, Status};
use crate::posture::{GateResult, Group, Posture};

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

const SIMULATION_NOTE: &str =
    "simulated results about a model, not observations; never part of the operational verdict";

pub fn posture_text(p: &Posture) -> String {
    let mut out = String::new();
    let op = &p.groups.operational;
    let sim = &p.groups.simulation;
    let _ = writeln!(
        out,
        "Intelligence OS posture: {}  ({} pass, {} fail, {} inconclusive operational)",
        badge(p.verdict),
        op.pass,
        op.fail,
        op.inconclusive
    );
    if sim.subjects > 0 {
        let _ = writeln!(
            out,
            "Simulation evidence:     {}  ({} pass, {} fail, {} inconclusive; {SIMULATION_NOTE})",
            badge(sim.verdict),
            sim.pass,
            sim.fail,
            sim.inconclusive
        );
    }
    if op.subjects == 0 && sim.subjects > 0 {
        let _ = writeln!(
            out,
            "  No operational evidence: simulations never establish operational correctness."
        );
    }
    if let Some(s) = &p.shown {
        let _ = writeln!(
            out,
            "  Showing {} of {} subjects (source {}); the verdicts above cover all of them.",
            s.entries, s.of, s.source
        );
    }
    if p.entries.is_empty() {
        if p.shown.is_some() {
            return out;
        }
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
    for g in [Group::Operational, Group::Simulation] {
        let es: Vec<_> = p.entries.iter().filter(|e| e.group == g).collect();
        if es.is_empty() {
            continue;
        }
        if g == Group::Simulation {
            let _ = writeln!(out, "\n  Simulation ({SIMULATION_NOTE}):");
        } else {
            let _ = writeln!(out);
        }
        for e in es {
            let key = format!("{}/{}", e.source, e.subject);
            let _ = writeln!(
                out,
                "  {} {:<width$}  #{:<4} {}  {}",
                icon(e.counted()),
                key,
                e.seq,
                e.recorded_at,
                e.title
            );
            if let Some(why) = &e.stale {
                let _ = writeln!(out, "    {:<width$}  stale: {why}", "");
            }
            if let Some(why) = &e.contract_error {
                let _ = writeln!(out, "    {:<width$}  contract: {why}", "");
            }
        }
    }
    out
}

pub fn posture_markdown(p: &Posture) -> String {
    let mut out = String::new();
    let op = &p.groups.operational;
    let sim = &p.groups.simulation;
    let _ = writeln!(
        out,
        "## Intelligence OS posture: **{}**\n",
        badge(p.verdict)
    );
    let _ = writeln!(
        out,
        "Operational: {} pass · {} fail · {} inconclusive · generated {}\n",
        op.pass, op.fail, op.inconclusive, p.generated_at
    );
    if sim.subjects > 0 {
        let _ = writeln!(
            out,
            "Simulation evidence: **{}** ({} pass · {} fail · {} inconclusive): {SIMULATION_NOTE}.\n",
            badge(sim.verdict),
            sim.pass,
            sim.fail,
            sim.inconclusive
        );
    }
    if let Some(s) = &p.shown {
        let _ = writeln!(
            out,
            "_Showing {} of {} subjects (source `{}`); the verdicts above cover all of them._\n",
            s.entries, s.of, s.source
        );
    }
    if p.entries.is_empty() {
        let _ = writeln!(out, "_No evidence in the ledger._");
        return out;
    }
    let _ = writeln!(
        out,
        "| | Group | Source | Subject | Evidence | Recorded | Record |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|");
    for e in &p.entries {
        let mut title = e.title.replace('|', "\\|");
        if let Some(why) = &e.stale {
            let _ = write!(title, " _(stale: {})_", why.replace('|', "\\|"));
        }
        if let Some(why) = &e.contract_error {
            let _ = write!(title, " _(contract: {})_", why.replace('|', "\\|"));
        }
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | #{} |",
            icon(e.counted()),
            e.group,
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
