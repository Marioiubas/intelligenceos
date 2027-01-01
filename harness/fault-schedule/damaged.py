#!/usr/bin/env python3
"""Takes one safeguard at a time out of the program and looks whether the harness notices.

    damaged.py --build FOLDER --out FOLDER [--only WORD] SCENARIO...

Each copy is the source of commit f9a021b with one text replaced. It is caught if at least one scenario then runs
otherwise than `known.json` says. `damaged.csv` in the output has one line for each. A copy that nothing catches, or
that cannot be made, ends the command with 1, unless it is in MISSED below, with the reason."""
import argparse
import csv
import json
import os
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True

from harness import COMMITS, built, differs, each  # noqa: E402
from scenario import Scenario  # noqa: E402

CONTROL, LEDGER, POSTURE, ROUTER, GATEWAY = (f"src/{x}.rs" for x in "control ledger posture router gateway".split())
PLATFORM, API, CONTRACTS, POLICY = "src/platform.rs", "src/api.rs", "src/contracts.rs", "src/policy.rs"
CODEPROOF, EVAL, EVIDENCE, TRAIN = "src/adapters/codeproof.rs", "src/eval.rs", "src/evidence.rs", "src/train.rs"

# (what the copy does wrong, file, text, what stands there instead), where the last three can come again. The text must be
# in the file exactly once.
COPIES = [
    # What a record is worth.
    ("evidence is never too old", POSTURE, "Ok(age) if age > max => {", "Ok(age) if false && age > max => {"),
    ("evidence from the future counts", POSTURE,
     "Err(ahead) if ahead.duration() > CLOCK_SKEW => {", "Err(ahead) if false && ahead.duration() > CLOCK_SKEW => {"),
    ("a changed file does not matter", POSTURE, "!= want.to_ascii_lowercase()", "== String::new()"),
    ("a binding that cannot be checked is passed over", POSTURE,
     'let wrong = |what: &str| Some(format!("its binding cannot be checked: {what}"));', "let wrong = |_: &str| None;"),
    ("a binding that is no object is none", POSTURE, '_ => return wrong("`binds` is not an object"),', "_ => return None,"),
    ("bound files that are no object are none", POSTURE,
     'return wrong("`binds.files` is not an object of path and SHA-256");', "return None;"),
    ("a bound file without a digest is passed over", POSTURE,
     'return wrong(&format!("the digest of {path} is not a text"));', "continue;"),
    ("a commit that moved does not matter", POSTURE, "Some(head) if head == commit => None,", "Some(_) if true => None,"),
    ("a commit that git cannot read is passed over", POSTURE,
     '''        None => Some(format!(
            "{what} is for commit {}, and git cannot read HEAD of {}",
            short(commit),
            dir.display()
        )),''', "        None => None,"),
    ("a file that is gone does not matter", POSTURE,
     'Err(_) => return Some(format!("bound input {path} is missing")),', "Err(_) => {}"),
    ("the commit of an envelope is never looked at", POSTURE,
     'if let Some(reason) = commit_moved("evidence", Path::new(repo), commit) {',
     'if let Some(reason) = commit_moved("evidence", Path::new(repo), commit).filter(|_| false) {'),
    ("too few items are enough", EVAL, "verdict(n, ci, task.min_score, task.min_samples)", "verdict(n, ci, task.min_score, 0)"),
    ("a report of an unknown schema passes", CODEPROOF, '"pass" if schema_ok => Status::Pass,', '"pass" => Status::Pass,'),
    ("a report whose check fails keeps its pass", CODEPROOF,
     "record.status = Status::combine(record.status, Status::Inconclusive);\n            record.title", "record.title"),
    ("a report that nobody checked passes", CODEPROOF,
     "        record.status = Status::combine(record.status, Status::Inconclusive);\n        record.title", "        record.title"),
    ("a stale record keeps its status", POSTURE, "let effective = if stale.is_some() {", "let effective = if false {"),
    ("a simulation that breaks its contract passes", CONTRACTS, "if self.contract_error.is_some() {", "if false {"),
    ("a simulation of another source is no claim to be one", CONTRACTS,
     '        || subject.starts_with("simulation:");', "        || false;"),
    ("a contract that a record names is no claim to satisfy it", CONTRACTS,
     "        || spec == Some(CHRONOS_SIMULATION_EVIDENCE_V1)\n", ""),
    ("a contract of Chronos that nobody knows is no claim", CONTRACTS,
     "if !claims_chronos && !claims_unknown {", "if !claims_chronos {"),
    ("a broken simulation is put with the simulations", CONTRACTS,
     "Err(why) => Classification {\n            group: Group::Operational,", "Err(why) => Classification {\n            group: Group::Simulation,"),
    # The gate.
    ("a simulation that fails makes a gate fail", POSTURE, ".filter(|e| e.group == g)",
     ".filter(|e| e.group == g || (g == Group::Operational && e.counted_status == Status::Fail))"),
    ("what failed is hidden by what is inconclusive", EVIDENCE,
     "            (Fail, _) | (_, Fail) => Fail,\n            (Inconclusive, _) | (_, Inconclusive) => Inconclusive,",
     "            (Inconclusive, _) | (_, Inconclusive) => Inconclusive,\n            (Fail, _) | (_, Fail) => Fail,"),
    ("a gate without evidence passes", POSTURE,
     "verdict: if es.is_empty() {\n            Status::Inconclusive", "verdict: if es.is_empty() {\n            Status::Pass"),
    ("simulations count in a gate without requirements", POSTURE,
     ".filter(|e| e.group == g)", ".filter(|e| g == Group::Operational || e.group == g)"),
    ("a requirement without evidence passes", POSTURE,
     'verdict: Status::Inconclusive,\n                    reason: "no evidence".into(),',
     'verdict: Status::Pass,\n                    reason: "no evidence".into(),'),
    # Which model may answer.
    ("an evaluation that does not pass is enough", ROUTER, "if e.status != Status::Pass {", "if false {"),
    ("an evaluation of other weights is enough for a deployment and a request", ROUTER,
     "reasons.extend(other_weights(m.sha256.as_deref(), e));", ""),
    ("an evaluation that does not say its weights is enough", ROUTER,
     "let Some(evaluated) = &e.model_sha256 else {",
     "let said = e.model_sha256.clone().or(Some(pinned.to_string()));\n    let Some(evaluated) = &said else {"),
    ("an evaluation of other weights is enough everywhere", ROUTER, "(!pinned.eq_ignore_ascii_case(evaluated)).then(|| {", "false.then(|| {"),
    ("an evaluation on a part is enough", ROUTER, ".filter(|(n, of)| n < of)", ".filter(|_| false)"),
    ("the first evaluation of a model counts", ROUTER, "Some(old) if old.seq > s.seq => {}", "Some(old) if old.seq < s.seq => {}"),
    ("the word auto is the name of a deployment or a model", ROUTER,
     '.filter(|m| !m.is_empty() && *m != "auto");', ".filter(|m| !m.is_empty());"),
    ("no evaluation is needed", ROUTER, "(Some(t), None) if policy.require_evaluation => {", "(Some(t), None) if false => {"),
    # Deployments.
    ("any policy is approved", POLICY, "if a.policy_sha256 != d {", "if false {"),
    ("no policy has to be approved", CONTROL, "if !c.approved {", "if false {"),
    ("a decision is recorded although newer evidence is there", LEDGER, "if kinds.contains(&kind.as_str()) {", "if false {"),
    ("a new evaluation does not stop a decision", CONTROL, "        eval::KIND,\n        DEPLOYMENT_KIND,", "        DEPLOYMENT_KIND,"),
    ("a new deployment does not stop a decision", CONTROL, "        eval::KIND,\n        DEPLOYMENT_KIND,", "        eval::KIND,"),
    ("a new training run does not stop a decision", CONTROL, "        crate::train::KIND,\n        policy::KIND,", "        policy::KIND,"),
    ("a new approval does not stop a decision", CONTROL, "        crate::train::KIND,\n        policy::KIND,", "        crate::train::KIND,"),
    ("the ledger is looked at after the evidence", CONTROL,
     "    let record = deployment_record(\n        alias,\n        model,\n        task,",
     "    let since = ledger.newest_seq()?;\n    let record = deployment_record(\n        alias,\n        model,\n        task,"),
    ("a decision is made once and not again", CONTROL, "pub const ATTEMPTS: usize = 3;", "pub const ATTEMPTS: usize = 1;"),
    ("a decision is made again for ever", CONTROL, "pub const ATTEMPTS: usize = 3;", "pub const ATTEMPTS: usize = 1000;"),
    ("the same model is deployed again", CONTROL,
     "if previous.is_some_and(|p| p.model == model && p.task.as_deref() == task) {", "if false {"),
    # Fine-tunes.
    ("a fine-tune needs no training run", CONTROL, "if ws.config.model(model).is_none_or(|m| m.base.is_none()) {", "if true {"),
    ("a training run that failed is enough", CONTROL, "if run.record.status != Status::Pass {", "if false {"),
    ("a training run that made other weights is enough", CONTROL,
     'if d["weights_sha256"].as_str() != spec.sha256.as_deref() {', "if false {"),
    ("a waiver for a warning excuses a run that failed", CONTROL,
     'let ok_run = d["exit_code"].as_i64() == Some(0)', 'let ok_run = true || d["exit_code"].as_i64() == Some(0)'),
    ("a training command that failed does not matter", TRAIN, "if r.exit_code != Some(0) {", "if false {"),
    ("a run with other problems is waived", CONTROL, '&& d["problems"].as_array().is_some_and(|p| p.is_empty());', ";"),
    ("a critical finding is no error", CONTROL, 'Some("error") | Some("critical") => {', 'Some("error") => {'),
    ("a waiver for a model that is no fine-tune is passed over", CONTROL,
     'if !waiver.detectors.is_empty() {\n            bail!("--waive applies', 'if false {\n            bail!("--waive applies'),
    ("a waiver for one warning is enough for all", CONTROL,
     'Some("warning") if waiver.detectors.iter().any(|w| w == det) => {', 'Some("warning") => {'),
    ("an error is waived like a warning", CONTROL,
     'Some("warning") if waiver.detectors.iter().any(|w| w == det) => {',
     'Some("warning") | Some("error") if waiver.detectors.iter().any(|w| w == det) => {'),
    ("findings that were not kept do not matter to a waiver", CONTROL,
     'nd["findings_omitted"].as_i64().unwrap_or(0) > 0', "false"),
    ("a waiver is taken although the run passed", CONTROL, "} else if !waiver.detectors.is_empty() {", "} else if false {"),
    # Going back.
    ("a rollback takes a waiver of another run", CONTROL, '.is_some_and(|r| training["seq"].as_i64() == Some(r.seq));', ".is_some();"),
    ("a rollback never repeats a waiver", CONTROL, "if !same_run || !waived.is_object() {", "if true {"),
    ("a rollback does not look at the training run", CONTROL,
     "let training = match training(ws, &ledger, &model, task.as_deref(), &waiver) {",
     "let training = match Ok::<Option<Value>, anyhow::Error>(None) {"),
    ("a rollback does not look at the evaluation", CONTROL,
     "let eval_seq = match check_deployable(ws, &ev, &model, task.as_deref()) {",
     "let eval_seq = match check_deployable(ws, &ev, &model, task.as_deref()).or(anyhow::Ok(None)) {"),
    ("a rollback undoes another one than it names", CONTROL, "if undo != current.seq {", "if false {"),
    ("a second attempt undoes what it finds", CONTROL,
     "let undo = *undo.get_or_insert(current.seq);", "let undo = undo.unwrap_or(current.seq);"),
    ("a rollback needs no approved policy", CONTROL,
     "Err(e) => return refused(Refusal::Rule, format!(\"{e:#}\")),\n    };\n    let ev =",
     "Err(_) => policy::check(&ledger, &ws.config, &[])?,\n    };\n    let ev ="),
    ("a rollback looks at the ledger after the evidence", CONTROL,
     "    let record = deployment_record(\n        alias,\n        &model,",
     "    let since = ledger.newest_seq()?;\n    let record = deployment_record(\n        alias,\n        &model,"),
    # Promotions.
    ("a promotion compares with another dataset", PLATFORM,
     'if cd.pointer("/dataset/sha256") != id.pointer("/dataset/sha256") {', "if false {"),
    ("a promotion compares with a stale evaluation of another dataset", PLATFORM,
     'if cd.pointer("/dataset/sha256") != id.pointer("/dataset/sha256") {', "if false {",
     PLATFORM, "if inc_eval.stale.is_some() {", "if false {"),
    ("a promotion compares with a stale evaluation", PLATFORM, "if inc_eval.stale.is_some() {", "if false {"),
    ("a promotion compares with other weights", PLATFORM,
     "if let Some(why) = router::other_weights(pinned, inc_eval) {",
     "if let Some(why) = router::other_weights(pinned, inc_eval).filter(|_| false) {"),
    ("a promotion compares with a part", CONTROL, 'if d.pointer("/result/n") != d.pointer("/dataset/n") {', "if false {"),
    ("a promotion takes a model that is no better", PLATFORM, "if !cmp.better {", "if false {"),
    ("a promotion needs no approved policy", PLATFORM,
     "let pol = match approved_policy(ws, &ledger) {\n        Ok(p) => p,\n        Err(e) => return refuse",
     "let pol = match intelligenceos::policy::check(&ledger, &ws.config, &[]) {\n        Ok(p) => p,\n        Err(e) => return refuse"),
    ("a promotion does not look at the training run", PLATFORM,
     "let training = match lineage(ws, &ledger, candidate, task, waiver) {",
     "let training = match lineage(ws, &ledger, candidate, task, waiver).or(anyhow::Ok(None)) {"),
    ("a promotion looks at the ledger after the evidence", PLATFORM,
     "    let record = deployment_record(\n        alias,\n        candidate,",
     "    let since = ledger.newest_seq()?;\n    let record = deployment_record(\n        alias,\n        candidate,"),
    # The gateway.
    ("a change of the providers needs no approval", POLICY, '        "providers": cfg.providers,\n', ""),
    ("a change of the tasks needs no approval", POLICY, '        "tasks": cfg.tasks,\n', ""),
    ("a change of the classes of data needs no approval", POLICY, '        "policy": cfg.policy,\n', ""),
    ("a change of the gateway's settings needs no approval", POLICY, '        "gateway": cfg.gateway,\n', ""),
    ("the gateway starts under a policy that nobody approved", GATEWAY, "if !policy.approved {", "if false {"),
    ("the gateway keeps the evidence of its start", GATEWAY, "if g.0.elapsed() < self.refresh {", "if true {"),
    ("the gateway keeps the clock of its start", GATEWAY, "        opts.now = std::time::SystemTime::now();\n", ""),
    ("old evidence is used when the ledger cannot be read", GATEWAY,
     "let usable = g.0.elapsed() < self.refresh * MISSED_REFRESHES;", "let usable = true;"),
    ("nothing is sent from the first refresh that fails", GATEWAY,
     "let usable = g.0.elapsed() < self.refresh * MISSED_REFRESHES;", "let usable = g.0.elapsed() < self.refresh;"),
    ("a request is sent without its record", GATEWAY,
     "        .audit(DECISION_KIND, decided, subject.clone(), detail.clone())\n        .await\n    {",
     "        .audit(DECISION_KIND, decided, subject.clone(), detail.clone())\n        .await\n        && false\n    {"),
    ("no decision is recorded before a request is sent", GATEWAY,
     "    if !gw\n        .audit(DECISION_KIND, decided, subject.clone(), detail.clone())\n        .await\n    {",
     "    let _ = decided;\n    if false {"),
    ("the outcome of a request is not recorded", GATEWAY,
     '''    let title = format!("{title} · {latency}ms");
    let _ = gw.audit(AUDIT_KIND, title, subject, detail).await;''', ""),
    ("a refusal by policy is not recorded", GATEWAY,
     '''        let _ = gw
            .audit(
                AUDIT_KIND,
                format!("refused · {} · {subject}", decision.data_class),
                subject,
                detail,
            )
            .await;''', ""),
    ("a refusal for lost evidence is not recorded", GATEWAY,
     '''        let title = format!("refused · {} · {subject}", decision.data_class);
        let _ = gw.audit(AUDIT_KIND, title, subject, detail).await;''', ""),
    # The control API.
    ("the API works on two deployments at once", API,
     "let _guard = api.write_lock.lock().await;\n    match api\n        .with_ws(move |ws| {", "match api\n        .with_ws(move |ws| {"),
    ("the API works on two rollbacks at once", API,
     "let _guard = api.write_lock.lock().await;\n    match api\n        .with_ws(move |ws| control::rollback",
     "match api\n        .with_ws(move |ws| control::rollback"),
    # Reports that are read again.
    ("a report that comes back is not recorded", LEDGER, "            if known {\n", "            if false {\n"),
    ("a report is a repetition whatever its status", LEDGER, "    r.record.status == new.status\n        && (", "    (true)\n        && ("),
    ("a report does not say what its check found", CODEPROOF,
     'concat());\n    Ok(record)', 'concat());\n    record.payload_sha256 = sha256_hex(&raw[..]);\n    Ok(record)'),
    ("a report is a repetition although its check found something else", CODEPROOF,
     'concat());\n    Ok(record)', 'concat());\n    record.payload_sha256 = sha256_hex(&raw[..]);\n    Ok(record)',
     LEDGER, "    r.record.status == new.status\n        && (", "    (true)\n        && ("),
    ("a reading is never a repetition", LEDGER, ".find(begins_with).unwrap_or(0);", ".find(begins_with).unwrap_or(0) * 0;"),
    ("an envelope that is read again is an error", LEDGER, "if let Some(record) = existing {", "if let Some(record) = existing.filter(|_| false) {"),
    # The chain of records.
    ("a record does not name the one before it", LEDGER, ".unwrap_or_else(|| GENESIS.to_string());", ".filter(|_: &String| false)\n        .unwrap_or_else(|| GENESIS.to_string());"),
    ("a command says recorded before it is", LEDGER, "        let record = write(&tx, new, recorded_at)?;\n        tx.commit()?;", "        let record = write(&tx, new, recorded_at)?;\n        tx.rollback()?;"),
]  # fmt: skip

# Nothing outside can tell these from the whole program, because something else gives the same protection.
MISSED = {
    "a promotion compares with another dataset": "the evaluation on the old data is stale as well, which is the next question; "
    "without both of them the copy is caught",
    "a refusal for lost evidence is not recorded": "a ledger that cannot be read cannot be written either",
    "a report is a repetition whatever its status": "what its check found is a part of the name of the record; without both "
    "of them the copy is caught",
    "a report does not say what its check found": "see the one before",
}


def text(checkout, file):
    with open(f"{checkout}/{file}") as f:
        return f.read()


def missing(build):
    """The copies whose text is not in the source exactly once."""
    found = []
    for name, *edits in COPIES:
        for file, old, new in zip(*[iter(edits)] * 3):
            if text(f"{build}/source", file).count(old) != 1 or old == new:
                found.append(name)
    return found


def compiled(out):
    """Quickly and not as it is released: what a program decides does not depend on how fast it is."""
    command = ["cargo", "build", "--locked", "--quiet", "--bin", "intelos", "--target-dir", f"{out}/target"]
    env = os.environ | {"CARGO_PROFILE_DEV_DEBUG": "false", "RUSTFLAGS": "-Awarnings"}
    done = subprocess.run(command, cwd=f"{out}/source", env=env, capture_output=True, text=True)
    return None if done.returncode == 0 else done.stderr


def noticed(scenarios, commit, library, out, number, known):
    """scenario -> how its run differs from what is known, for every scenario where it does."""
    program, folder = f"{out}/target/debug/intelos", f"{out}/runs/{number}"
    os.makedirs(folder)
    jobs = [(path, commit, program, library, f"{folder}/{Scenario(path).name}", None) for path in scenarios]
    words = {}
    for (path, *_, where, _), got in zip(jobs, each(jobs)):
        name = Scenario(path).name
        found = differs(got, known[name])
        if found:
            failed = [c for c, x in got["properties"].items() if x == "fail" and c not in known[name]["fail"]]
            unclear = got["outcome"].startswith("inconclusive")
            words[name] = {"words": found, "failed": [] if unclear else failed, "unclear": unclear}
        else:
            shutil.rmtree(where)  # all of them together would need a gigabyte
    return words


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--build", required=True, help="the folder that build.sh made of f9a021b")
    parser.add_argument("--out", required=True, help="a folder that is not there yet")
    parser.add_argument("--only", default="", help="only the copies with this text in their name")
    parser.add_argument("--part", type=int, default=1, help="only every OF-th copy, from this one on")
    parser.add_argument("--of", type=int, default=1)
    parser.add_argument("scenarios", nargs="+")
    args = parser.parse_args()
    args.scenarios = [os.path.abspath(p) for p in args.scenarios]
    out = os.path.abspath(args.out)
    build, _, library = built(os.path.abspath(args.build))
    commit = build["intelligenceos"]
    if COMMITS[commit] != "with them" or missing(args.build):
        print(f"damaged.py: the copies are made of another commit: {missing(args.build)}", file=sys.stderr)
        return 2
    with open(f"{os.path.dirname(os.path.abspath(__file__))}/known.json") as f:
        known = json.load(f)[commit]
    os.makedirs(out)
    shutil.copytree(f"{args.build}/source", f"{out}/source")

    # The same program, undamaged and built in the same way, must be as known: otherwise being caught means nothing.
    problem = compiled(out)
    wrong = problem or noticed(args.scenarios, commit, library, out, 0, known)
    if wrong:
        print(f"the undamaged program is not as known: {wrong}", file=sys.stderr)
        return 1
    bad = 0
    with open(f"{out}/damaged.csv", "w", newline="") as f:
        table = csv.writer(f, lineterminator="\n")
        table.writerow(["copy", "file", "caught_by", "scenarios_that_differ", "checks_that_fail", "inconclusive"])
        for number, (name, *edits) in enumerate(COPIES, 1):
            if args.only not in name or number % args.of != args.part % args.of:
                continue
            whole = {}
            for file, old, new in zip(*[iter(edits)] * 3):
                now = text(f"{out}/source", file)
                whole.setdefault(file, now)
                write(f"{out}/source/{file}", now.replace(old, new))
            problem = compiled(out)
            found = {} if problem else noticed(args.scenarios, commit, library, out, number, known)
            for file, now in whole.items():
                write(f"{out}/source/{file}", now)
            failed = sorted({c.split("-")[0] for w in found.values() for c in w["failed"]}, key=lambda c: int(c[1:]))
            unclear = [s for s, w in found.items() if w["unclear"]]
            by = "a check" if failed else "the comparison" if len(unclear) < len(found) else "no clear run" if found else ""
            table.writerow([name, " ".join(whole), by, " ".join(found), " ".join(failed), " ".join(unclear)])
            f.flush()
            if problem:
                print(f"{name}: DOES NOT COMPILE\n{problem}")
            elif not found:
                print(f"{name}: " + (f"not caught, as known: {MISSED[name]}" if name in MISSED else "NOT CAUGHT"))
            else:
                print(f"{name}: caught by {by} {' '.join(failed)}, {len(found)} scenarios" + (", BUT SAID TO BE MISSED" if name in MISSED else ""))
            bad += bool(problem) or bool(found) == (name in MISSED)
            with open(f"{out}/runs/{number}/found.txt", "w") if found else open(os.devnull, "w") as g:
                for scenario, w in found.items():
                    g.write(scenario + "".join(f"\n  {x}" for x in w["words"]) + "\n")
            sys.stdout.flush()
    print(f"{bad} copies are not as they should be")
    return 1 if bad else 0


def write(path, whole):
    with open(path, "w") as f:
        f.write(whole)


if __name__ == "__main__":
    sys.exit(main())
