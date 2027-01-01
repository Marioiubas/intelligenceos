"""Does the harness notice when a fault is somewhere else than it says?

1. Every place. For each command of each scenario and each place that a fault can name there, the real program is run with
   one more fault at that place. The witness has to confirm it, and it has to object to the same log as soon as the
   fault is said to have been at any other place of that command.
2. Every fault of the scenarios. It is put somewhere else, or left out, while the log goes on saying what the scenario
   says. The witness has to object, or the run has to show that the fault did not strike. Where a misplaced fault changes
   nothing that anybody can see, this is counted and not hidden.
3. Logs that do not fit: a lock that failed for no reason, one that did not fail, a record with another time."""
import copy
import json
import os
import shutil

from checks import REFRESH
from harness import built, each
from machine import Machine  # noqa: F401  (the workers need it)
from scenario import STEPS, Scenario
from witness import Witness
from workspace import NEWER

TICKS = 7  # of an added pause: in no scenario does anything happen just as long after a step


def read(folder):
    with open(f"{folder}/log.jsonl") as f:
        return [json.loads(line) for line in f]


def steps_of(log, newer):
    """[(command, step, number)] for every place of a run that a fault can name."""
    reached, places = {}, []
    nobody = [e["n"] for e in log if e["e"] == "answer" and e.get("nobody")]
    for k, e in enumerate(log):
        if e["e"] != "goes" or e["n"] in nobody or (e["step"] == "enter" and (e["n"], "enter") in reached):
            continue
        step = e["step"]
        if step == "write":  # the driver asks which record it is only if a fault wants to know
            mine = [x for x in log[k:] if x.get("n") == e["n"]]
            sends = any(x.get("what") == "sends" for x in mine) or any("audit_unavailable" in x.get("body", "") for x in mine)
            step = "write-decision" if sends and newer else "write-outcome"
            if mine[2:] and mine[2].get("what") == "failed" and mine[2]["text"] == "read" and not (e["n"], "sent") in reached:
                continue  # the driver cannot tell which, and says so
        elif step == "send":
            reached[e["n"], "sent"] = 1
        if step in STEPS:
            number = reached.get((e["n"], step), 0)
            reached[e["n"], step] = number + 1
            places.append((e["n"], step, number))
    return places


def cannot_say(scenario, log):
    """Whether nobody could say which record a request was about to write when the run ended in trouble. The README names
    the two cases: the ledger cannot be read then, or the gateway's evidence is due to be read again. Anything else that
    the driver does not know is a mistake of the driver."""
    unreadable, read = set(), 0
    serves = [n for n, (_, kind, _) in enumerate(scenario.commands, 1) if kind in ("serve", "ask")]
    failed = {(e["t"], e["n"]) for e in log if e["e"] == "point" and e["what"] == "failed" and e["text"] == "read"}
    for e in log:
        if e["e"] == "fault" and e["kind"] == "unreadable":
            unreadable.add(e["fault"])
        elif e["e"] == "fault" and e["kind"] == "over":
            unreadable.discard(e["fault"])
        elif e["e"] == "goes" and e["step"] == "read-deployments" and e["n"] in serves and (e["t"], e["n"]) not in failed:
            read = e["t"]  # the last part of what the gateway reads
        elif e["e"] == "trouble":
            return bool(unreadable) or e["t"] - read >= REFRESH
    return False


def objects(scenario, faults, log, newer):
    """What the witness says to this log if these are the faults."""
    other = copy.copy(scenario)
    other.faults = faults
    log = [dict(e) for e in log]
    for e in log:  # it says what it was told to do, whatever it did
        if e["e"] == "fault" and e["kind"] != "over" and "before" in faults[e["fault"] - 1]:
            e["kind"], e["n"] = faults[e["fault"] - 1]["kind"], faults[e["fault"] - 1]["command"]
    for i, f in enumerate(faults, 1):
        if "before" not in f:
            for e, tick in zip([e for e in log if e["e"] == "fault" and e["fault"] == i], (f["at"], f.get("until"))):
                e["t"] = tick
    return Witness(other, log, newer).complaints


def seen(log):
    """Everything of a log that does not come from the harness itself. Two commands in one tick have no order."""
    kept = [{k: v for k, v in e.items() if k != "row"} | {"row": {k: e["row"][k] for k in ("seq", "kind", "recorded_at")} if "row" in e else 0}
            for e in log if e["e"] in ("point", "row", "answer", "model", "killed")]  # fmt: skip
    for e in kept:
        if e.get("what") in ("sql", "done", "says", "starts", "file", "sends", "spawn") or e["e"] == "answer":
            e["text"] = e["body"] = ""
    return sorted(kept, key=lambda e: (e["t"], str(e.get("n"))))


def elsewhere(scenario, i, places):
    """Ways to do fault i wrongly: (words, the faults)."""
    fault, rest = scenario.faults[i], scenario.faults
    ways = [("left out", None)]
    if "before" in fault:
        for n, step, number in places:
            if n == fault["command"] and (step, number) != (fault["before"], fault["number"]):
                ways.append((f"before {step} number {number}", fault | {"before": step, "number": number}))
            if n != fault["command"] and (step, number) == (fault["before"], fault["number"]):
                ways.append((f"on command {n}", fault | {"command": n}))
        if fault["kind"] == "pause":
            ways.append(("one tick shorter", fault | {"ticks": fault["ticks"] - 1}))
            ways.append(("killed instead", {k: v for k, v in fault.items() if k != "ticks"} | {"kind": "kill"}))
        else:
            ways.append(("held instead", fault | {"kind": "pause", "ticks": TICKS}))
    elif fault["kind"] == "clock":
        ways += [("a second more", fault | {"by": fault["by"] + 10}), ("the other way", fault | {"by": -fault["by"]})]
        ways += [(f"{d} ticks later", fault | {"at": fault["at"] + d}) for d in (10, 30)]
    else:
        other = {"unreadable": "unwritable", "unwritable": "unreadable"}[fault["kind"]]
        ways.append((other, fault | {"kind": other}))
        ways += [(f"{d} ticks later", fault | {"at": fault["at"] + d}) for d in (5, 30, 60)]
        if fault.get("until"):
            ways += [(f"over {d} ticks later", fault | {"until": fault["until"] + d}) for d in (-60, -20, 20, 60)]
    for words, wrong in ways:
        yield words, [wrong if k == i else f for k, f in enumerate(rest)]


def check(args):
    build, program, library = built(args.build)
    commit = build["intelligenceos"]
    newer = commit[:7] in NEWER
    os.makedirs(f"{args.out}/runs")
    misses, counts = [], {}

    def go(jobs):
        """[(scenario, faults, what, log)], with the folder of each run gone once it is read."""
        made = [(path, commit, program, library, f"{args.out}/runs/{k}", faults) for k, (path, faults, _) in enumerate(jobs)]
        for (path, faults, what), (*_, folder, _), _ in zip(jobs, made, each(made)):
            log = read(folder)
            shutil.rmtree(folder)
            yield Scenario(path), faults, what, log

    def count(what, ok, words):
        counts[what] = counts.get(what, 0) + 1
        if not ok:
            misses.append(words)

    good = {path: log for (path, *_), (_, _, _, log) in zip(
        [(p,) for p in args.scenarios], go([(p, None, None) for p in args.scenarios]))}  # fmt: skip

    jobs = []
    for path, log in good.items():
        scenario = Scenario(path)
        taken = {(f["command"], f["before"], f["number"]) for f in scenario.faults if "before" in f}
        for n, step, number in steps_of(log, newer):
            if (n, step, number) not in taken:
                place = {"at": 1, "command": n, "before": step, "number": number}
                for more in ({"kind": "pause", "ticks": TICKS}, {"kind": "kill"}):
                    jobs.append((path, scenario.faults + [place | more], None))
    for scenario, faults, _, log in go(jobs):
        mine = faults[-1]
        name = f"{scenario.name}: {mine['kind']} of command {mine['command']} before {mine['before']} number {mine['number']}"
        trouble = [e["why"] for e in log if e["e"] == "trouble"]
        if trouble and mine["before"] in ("write-decision", "write-outcome") and cannot_say(scenario, log):
            # The run is inconclusive, and that is right.
            count("places before a request's record where the harness says that it cannot put a fault", True, name)
            print(f"  cannot be put: {name}: {trouble[0]}")
            continue
        if trouble or not any(e["e"] == "fault" and e["fault"] == len(faults) for e in log):
            count("places where the added fault could not be put", False, f"{name}: {trouble or 'it did not strike'}")
            continue
        words = objects(scenario, faults, log, newer)
        count("places that the witness confirms", not words, f"{name}: the witness objects: {words}")
        for n, step, number in steps_of(good[next(p for p in good if Scenario(p).name == scenario.name)], newer):
            if n == mine["command"] and (step, number) != (mine["before"], mine["number"]):
                wrong = faults[:-1] + [mine | {"before": step, "number": number}]
                count("wrong places that it objects to", objects(scenario, wrong, log, newer), f"{name}: it believes {step} {number}")

    jobs = []
    for path, log in good.items():
        scenario = Scenario(path)
        for i in range(len(scenario.faults)):
            for words, faults in elsewhere(scenario, i, steps_of(log, newer)):
                here = [f for f in faults if f is not None]
                jobs.append((path, here, (words, i, None in faults)))
    for scenario, faults, (words, i, out), log in go(jobs):
        name = f"{scenario.name}: fault {i + 1} {words}"
        before = good[next(p for p in good if Scenario(p).name == scenario.name)]
        number = [k for k in range(1, len(scenario.faults) + 1) if not (out and k == i + 1)]
        log = [e | {"fault": number[e["fault"] - 1]} if e["e"] == "fault" else e for e in log]
        struck = len({e["fault"] for e in log if e["e"] == "fault"}) == len(scenario.faults)
        if not struck:
            count("misplaced faults that did not strike, which the run says", True, name)
        elif seen(log) == seen(before):
            count("misplaced faults that change nothing that can be seen", True, name)
            print(f"  nothing to see: {name}")
        else:
            count("misplaced faults that the witness objects to", objects(scenario, scenario.faults, log, newer), name)

    for path, log in good.items():
        scenario = Scenario(path)
        failed = {(e["t"], e.get("n"), e["text"]) for e in log if e["e"] == "point" and e["what"] == "failed"}
        for k, e in enumerate(log):
            if e["e"] == "row":
                wrong = log[:k] + [e | {"row": e["row"] | {"recorded_at": "2026-09-21T14:12:00Z"}}] + log[k + 1 :]
                count("records with another time that it objects to", objects(scenario, scenario.faults, wrong, newer), f"{path}:{k}")
            if e["e"] == "point" and e["what"] == "failed":
                wrong = log[:k] + log[k + 1 :]
                again = (e["t"], e.get("n"), e["text"]) in [(x["t"], x.get("n"), x["text"]) for x in wrong if x["e"] == "point" and x["what"] == "failed"]
                if not again:
                    count("failures left out that it objects to", objects(scenario, scenario.faults, wrong, newer), f"{path}:{k}")
            if e["e"] == "point" and e["what"] == "locks" and (e["t"], e.get("n"), e["text"]) not in failed:
                wrong = log[: k + 1] + [e | {"what": "failed"}] + log[k + 1 :]
                count("failures put in that it objects to", objects(scenario, scenario.faults, wrong, newer), f"{path}:{k}")

    for what, number in sorted(counts.items()):
        print(f"{number:6} {what}")
    for words in misses:
        print(f"MISSED {words}")
    print(f"{commit[:7]}: {len(misses)} missed")
    return 1 if misses else 0
