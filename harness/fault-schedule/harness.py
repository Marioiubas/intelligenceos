#!/usr/bin/env python3
"""Runs fault schedules against the real program `intelos`. See README.md.

    harness.py run   --build FOLDER --out FOLDER [--runs N] [--known FILE] SCENARIO...
    harness.py judge --commit COMMIT SCENARIO LOG
    harness.py check --build FOLDER --out FOLDER SCENARIO...

`run` ends with 1 if a run says nothing, or differs from `known.json` or, without that file, from the first run of its
scenario, and `check` if the harness missed a mistake."""
import argparse
import json
import multiprocessing
import os
import platform
import subprocess
import sys

sys.dont_write_bytecode = True

import checks  # noqa: E402
from machine import Machine  # noqa: E402
from scenario import Refused, Scenario  # noqa: E402
from witness import confirm  # noqa: E402
from workspace import NEWER  # noqa: E402

COMMITS = {
    "209ae9fa5ff3c442b82ed1c0ed72d6d4bc505f85d23f33e1a994f5f63a733af0": "before the repairs of 2026-12-31",
    "f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498": "with them",
}


def judged(scenario, commit, log):
    """What a log comes to: outcome, measurements, checks, and everything that is worth a word."""
    run = checks.judge(scenario, log)
    words = [f"{p['check']} fails at tick {p['tick']}: {p['why']}" for p in run.problems]
    outcome = run.outcome()
    if not run.trouble:
        witness = confirm(scenario, log, commit[:7] in NEWER)
        if witness.complaints:
            outcome = "inconclusive: the witness does not agree: " + "; ".join(witness.complaints)
        words += [f"no program read or wrote the ledger while it was {kind}" for kind in witness.unfelt]
    return {"outcome": outcome, "measurements": run.measurements(), "properties": run.checks(), "words": words}


def one(job):
    path, commit, program, library, folder, faults = job
    scenario = Scenario(path)
    log = Machine(scenario, commit[:7], program, library, folder, faults).run()
    return judged(scenario, commit, log)


def each(jobs):
    """In the order of the jobs. A run hardly computes; it is the waiting for other programs that takes time."""
    with multiprocessing.get_context("spawn").Pool(min(len(jobs), 2 * (os.cpu_count() or 1)), maxtasksperchild=50) as pool:
        yield from pool.imap(one, jobs)


def of_this_harness():
    """The last commit that changed this folder, or zeros if it has changes that are in no commit: as build.sh has it."""
    here = os.path.dirname(os.path.abspath(__file__))

    def git(*words):
        return subprocess.run(["git", "-C", here, *words], capture_output=True, text=True, check=True).stdout.strip()

    commit = git("log", "-1", "--format=%H", "--", ".")
    return commit if commit and not git("status", "--porcelain", "--", ".") else "0" * 64


def built(folder):
    with open(f"{folder}/build.json") as f:
        build = json.load(f)
    if build["intelligenceos"] not in COMMITS:
        raise Refused(f"nothing is known about {build['intelligenceos']}")
    # An observation names the harness that the build names. So it must be this one.
    if build["harness"] != of_this_harness():
        raise Refused(f"{folder} was built with another harness, {build['harness'][:7]}: build it again")
    return build, f"{folder}/bin/intelos", f"{folder}/points.so"


def differs(got, known):
    """How a run differs from what the model says, in words."""
    if got["outcome"].startswith("inconclusive"):
        return [got["outcome"]]
    words = []
    if got["outcome"] != known["outcome"]:
        words.append(f"ended as\n      {got['outcome']}\n    and not as\n      {known['outcome']}")
    for check, result in got["properties"].items():
        wanted = "pass" if check in known["pass"] else "fail" if check in known["fail"] else "not_exercised"
        if result != wanted:
            words.append(f"{check}: {result}, known is {wanted}")
    for name, value in known["measurements"].items():
        if got["measurements"][name] != value:
            words.append(f"{name}: {got['measurements'][name]}, known is {value}")
    return words


def says(fault):
    """The fault in words, for the reader of an observation."""
    at, kind = fault["at"], fault["kind"]
    if kind == "clock":
        return f"at tick {at} the clock jumps by {fault['by']} ticks"
    if kind in ("unreadable", "unwritable"):
        end = f"until tick {fault['until']}" if fault.get("until") else "to the end"
        return f"from tick {at} {end} the ledger is {kind}"
    what = "is killed" if kind == "kill" else f"waits for {fault['ticks']} ticks"
    place = f"{fault['before']} number {fault['number']}"
    return f"from tick {at} the program of command {fault['command']} {what} just before {place}"


def comes_about(scenario):
    return [f"how command {n} comes to its result: {way}" for n, way in sorted(scenario.ways.items())]


def observation(scenario, path, build, runs):
    return {
        "schema": "chronos-observation/1",
        "evidence_class": "implementation test (IntelligenceOS, local host)",
        "name": scenario.name,
        "harness": {"name": "fault-schedule", "revision": build["harness"]},
        "system": {"name": "intelligenceos", "revision": build["intelligenceos"]},
        "scenario": {"file": os.path.basename(path), "sha256": scenario.sha256},
        "injected": [says(f) for f in scenario.faults] + comes_about(scenario),
        "time_mapping": "one tick is one step of each program, and the programs are told that it lasts 0.1 s; nothing "
        "waits for time to pass, and no duration is measured",
        "runs": [{"run": i, **{k: r[k] for k in ("outcome", "measurements", "properties")}} for i, r in enumerate(runs, 1)],
        "volatile": {"host": f"{platform.system().lower()} {platform.machine()}", "python": platform.python_version()},
    }


def write(path, value):
    with open(path, "w") as f:
        json.dump(value, f, indent=1, sort_keys=True, ensure_ascii=False)
        f.write("\n")


def run(args):
    build, program, library = built(args.build)
    commit, known = build["intelligenceos"], {}
    if args.known:
        with open(args.known) as f:
            known = json.load(f)[commit]
    os.makedirs(f"{args.out}/observations")
    jobs = []
    for path in args.scenarios:
        scenario = Scenario(path)
        scenario.fits(commit)
        name = scenario.name
        if args.known and known.get(name, {}).get("scenario") != scenario.sha256:
            raise Refused(f"{args.known} knows nothing about this {name}")
        os.makedirs(f"{args.out}/runs/{name}")
        jobs += [(path, commit, program, library, f"{args.out}/runs/{name}/{i}", None) for i in range(1, args.runs + 1)]
    results, wrong = each(jobs), 0
    for path in args.scenarios:
        scenario = Scenario(path)
        runs = [next(results) for _ in range(args.runs)]
        for i, r in enumerate(runs, 1):
            with open(f"{args.out}/runs/{scenario.name}/{i}/found.txt", "w") as f:
                f.write("".join(w + "\n" for w in [r["outcome"]] + r["words"]))
        write(f"{args.out}/observations/{scenario.name}.json", observation(scenario, path, build, runs))
        # If the model is not asked, the runs have to agree with each other. A run that says nothing is always wrong.
        unlike = [differs(r, known.get(scenario.name) or as_known(runs[0])) for r in runs]
        bad = [w for w in unlike if w]
        wrong += len(bad)
        failed = [c.split("-")[0] for c, x in runs[0]["properties"].items() if x == "fail"]
        same = "as known" if args.known else "like each other"
        end = f"{len(bad)} of {len(runs)} DIFFER" if bad else f"{len(runs)} {same}"
        print(f"{scenario.name}: {end}" + (f"; fails {', '.join(failed)}" if failed else ""))
        for w in bad[0] if bad else []:
            print(f"    {w}")
    print(f"{commit[:7]}: {len(args.scenarios)} scenarios, {len(jobs)} runs, {wrong} differ")
    return 1 if wrong else 0


def as_known(r):
    passes = [c for c, x in r["properties"].items() if x == "pass"]
    fails = [c for c, x in r["properties"].items() if x == "fail"]
    return {"outcome": r["outcome"], "pass": passes, "fail": fails, "measurements": r["measurements"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "check"):
        p = commands.add_parser(name)
        p.add_argument("--build", required=True, help="the folder that build.sh made")
        p.add_argument("--out", required=True, help="a folder that is not there yet")
        p.add_argument("scenarios", nargs="+")
        if name == "run":
            p.add_argument("--runs", type=int, default=1)
            p.add_argument("--known")
    p = commands.add_parser("judge")
    p.add_argument("--commit", required=True, choices=[c[:7] for c in COMMITS])
    p.add_argument("scenario")
    p.add_argument("log")
    args = parser.parse_args()
    try:
        if args.command == "judge":
            r = judged(Scenario(args.scenario), args.commit, args.log)
            print(json.dumps(r, indent=1, ensure_ascii=False))
            return 1 if r["outcome"].startswith("inconclusive") else 0
        args.out, args.build = os.path.abspath(args.out), os.path.abspath(args.build)
        os.makedirs(args.out)
        if args.command == "check":
            import selfcheck

            return selfcheck.check(args)
        return run(args)
    except (Refused, FileExistsError) as e:
        print(f"harness.py: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
