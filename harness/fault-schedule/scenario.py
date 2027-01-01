"""Reads a scenario (`chronos-scenario/1`). What this harness does not know, it refuses: it never leaves something out."""
import hashlib
import json
import os
import re

CHANGES = ("edit", "data", "project")
# The places for a fault that `witness.py` can confirm.
STEPS = (
    "enter read-config run-check open read-newest read-history read-approval read-evaluations check-inputs "
    "append look write-decision send write-outcome say"
).split()

ONE_WORD = re.compile(r"[a-z0-9_.][a-z0-9_.-]{0,63}")
SIMULATION = "simulation:"
RESULTS = ("pass", "inconclusive", "fail")


def name(v):
    return isinstance(v, str) and bool(ONE_WORD.fullmatch(v))


def flag(v):
    return isinstance(v, bool)


def subject(v):
    return isinstance(v, str) and bool(re.fullmatch(r"[^ /]+", v))


def number(least, most):
    return lambda v: isinstance(v, int) and not isinstance(v, bool) and least <= v <= most


def one_of(*words):
    return lambda v: isinstance(v, str) and v in words


def requirements(v):
    return isinstance(v, list) and all(isinstance(r, str) and re.fullmatch(r"[a-z0-9_.][a-z0-9_.-]*(/[^ ]+)?", r) for r in v)


def models(v):
    """Each with a name, and perhaps the weights that it is pinned to and the model that it was trained from."""
    if not isinstance(v, list) or not 1 <= len(v) <= 10:
        return False
    for m in v:
        if not isinstance(m, dict) or "name" not in m or not {"name", "weights", "base"} >= set(m) or not all(map(name, m.values())):
            return False
    names = [m["name"] for m in v]
    bases = [(m["name"], m["base"]) for m in v if "base" in m]
    return len(set(names)) == len(names) and "auto" not in names and all(b in names and b != n for n, b in bases)


TICKS, COUNT = number(1, 100_000), number(1, 1000)
CONFIG = ({"models": models}, {"max_age": TICKS})
# The fields of each command: those that it must have, and those that it may have, and which values.
COMMANDS = {
    "approve": ({}, {}),
    "evaluate": ({"model": name, "result": one_of(*RESULTS)}, {"part": flag}),
    "train": ({"model": name, "weights": name, "result": one_of("pass", "warned", "fail")}, {}),
    "read": ({"subject": name, "report": name, "commit": COUNT, "result": one_of(*RESULTS)}, {}),
    "envelope": (
        {"source": name, "id": name, "result": one_of(*RESULTS)},
        {"subject": subject, "model": name, "weights": name, "part": flag}
        | {"binding": one_of("nothing", "commit", "wrong"), "simulation": one_of("no", "valid", "false")},
    ),
    "deploy": ({"model": name}, {"alias": name, "waive": flag, "via": one_of("cli", "api")}),
    "rollback": ({}, {"alias": name, "saw": COUNT, "names": flag, "via": one_of("cli", "api")}),
    "promote": ({"model": name}, {"alias": name, "waive": flag, "better": flag}),
    "gate": ({}, {"requires": requirements}),
    "serve": ({}, {}),
    "ask": ({"model": name}, {"task": flag}),
    "edit": CONFIG,
    "data": ({"version": COUNT}, {}),
    "project": ({"name": name, "commit": COUNT}, {"readable": flag}),
}
PLACE = {"command": COUNT, "before": one_of(*STEPS), "number": number(0, 1000)}
FAULTS = {
    "kill": (PLACE, {}),
    "pause": (PLACE | {"ticks": TICKS}, {}),
    "unreadable": ({}, {"until": TICKS}),
    "unwritable": ({}, {"until": TICKS}),
    "clock": ({"by": number(-100_000, 100_000)}, {}),
}
# `ways.json` says how something comes about, where it can in more than one way: way -> the command and result it is for.
# The model does not know of it. An envelope that is bound to a commit is bound to a file that only this commit has.
WAYS = {
    "too-few-items": ("evaluate", "inconclusive"),
    "unknown-schema": ("read", "inconclusive"),
    "nobody-checked": ("read", "inconclusive"),
    "a-file-of-it": ("envelope", None),
    "another-warning": ("train", "fail"),
    "an-error": ("train", "fail"),
    "too-many-findings": ("train", "fail"),
}


class Refused(Exception):
    pass


def need(fine, where, why):
    if not fine:
        raise Refused(f"{where}: {why}")


def fields(where, entry, must, may):
    need(isinstance(entry, dict), where, "no object")
    missing = [k for k in must if k not in entry]
    strange = [k for k in entry if k not in must and k not in may]
    need(not missing and not strange, where, f"missing {missing}, unknown {strange}")
    for k, v in entry.items():
        need((must | may)[k](v), where, f"{k} cannot be {v!r}")


def anything(_):
    return True


class Scenario:
    def __init__(self, path):
        with open(path, "rb") as f:
            raw = f.read()
        self.sha256 = hashlib.sha256(raw).hexdigest()
        j = json.loads(raw)
        must = "schema name scenario model seed cluster workload".split()
        may = "faults horizon conditions notes description space".split()
        fields("scenario", j, dict.fromkeys(must, anything), dict.fromkeys(may, anything) | {"horizon": TICKS})
        if j["schema"] != "chronos-scenario/1" or not j["model"].startswith("intelos-control-"):
            raise Refused("this is no scenario of IntelligenceOS's control")
        if any(j.get("conditions", {}).values()):
            raise Refused("here a step of a program takes one tick and nothing is lost: jitter and loss have to be 0")
        self.name, self.horizon = j["name"], j.get("horizon", 1000)
        fields("cluster", j["cluster"], *CONFIG)
        self.models, self.max_age = j["cluster"]["models"], j["cluster"].get("max_age")
        self.commands = []  # (tick, kind, what)
        for i, entry in enumerate(j["workload"], 1):
            kinds = [k for k in entry if k not in ("at", "node")]
            if len(kinds) != 1 or kinds[0] not in COMMANDS or entry.get("node", "n1") != "n1":
                raise Refused(f"command {i}: {kinds} on {entry.get('node')}")
            need(number(0, self.horizon)(entry.get("at")), f"command {i}", "at is no tick")
            fields(f"command {i}", entry[kinds[0]], *COMMANDS[kinds[0]])
            self.commands.append((entry["at"], kinds[0], entry[kinds[0]]))
        self.together()
        self.faults = []
        for i, entry in enumerate(j.get("faults", []), 1):
            kind = entry.get("kind")
            if kind not in FAULTS:
                raise Refused(f"fault {i}: {kind}")
            must, may = FAULTS[kind]
            when = {"at": number(0, self.horizon), "kind": anything}
            if "before" in entry and entry["before"] not in STEPS:
                raise Refused(f"fault {i}: nothing can confirm that a fault is just before {entry['before']!r}")
            fields(f"fault {i}", entry, when | must, may)
            need(entry.get("until", self.horizon) > entry["at"], f"fault {i}", "it is over before it begins")
            struck = self.commands[entry["command"] - 1 : entry["command"]] if "command" in entry else None
            need(struck is None or struck and struck[0][1] not in CHANGES, f"fault {i}", "there is no such program")
            self.faults.append(entry)
        self.ways = self.read_ways()

    def together(self):
        """What is wrong with values that are fine one by one. The model refuses the same."""
        files, aliases, known = {}, set(), {m["name"] for m in self.models}
        trains = any(kind == "train" for _, kind, _ in self.commands)
        for i, (_, kind, what) in enumerate(self.commands, 1):
            where = f"command {i}"
            if kind == "edit":
                known |= {m["name"] for m in what["models"]}
            if kind in ("deploy", "rollback", "promote"):
                aliases.add(what.get("alias", "x"))
            if kind == "deploy":
                need(not (what.get("waive") and what.get("via") == "api"), where, "the control API takes no waiver")
            if kind == "rollback":
                need("saw" in what or not what.get("names"), where, "it names a deployment and does not say which one")
                earlier = self.commands[what.get("saw", i) - 1][1] if what.get("saw", 0) < i else None
                need("saw" not in what or earlier in ("deploy", "rollback", "promote"), where, "what it saw is no earlier deployment")
            if kind == "gate" and trains:
                asked = [r.split("/")[0] for r in what.get("requires", [])]
                need("neuralsurgeon" not in asked, where, "the model has no record of NeuralSurgeon's")
            if kind == "envelope":
                envelope(where, what)
                need(files.setdefault(what["id"], what) == what, where, "the same id is the same file")
        need(not aliases & known, "the deployments", f"{sorted(aliases & known)} is the name of a model as well")

    def read_ways(self):
        """command -> how its result comes about, if not in the usual way."""
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "ways.json")) as f:
            ways = {int(n): way for n, way in json.load(f).get(self.name, {}).items()}
        for n, way in ways.items():
            kind, result = WAYS[way]
            _, is_kind, what = self.commands[n - 1]
            need(is_kind == kind and result in (None, what["result"]), f"ways.json, command {n}", f"{way} leads to something else")
            need(way != "a-file-of-it" or what.get("binding") == "commit", f"ways.json, command {n}", "no commit")
        few = {n for n, way in ways.items() if way == "too-few-items"}
        need(not few or few == {n for n, c in enumerate(self.commands, 1) if c[1] == "evaluate"}, "ways.json", "too few for all or none")
        return ways


def envelope(where, what):
    about, claim = what.get("subject", ""), what.get("simulation", "no")
    need(("model" in what) != ("subject" in what), where, "it is about a model or about a subject")
    need(what["source"] not in ("intelos", "codeproof"), where, "this source has its own commands")
    named = what["source"] == "chronos" or about.startswith(SIMULATION)
    need(claim != "no" or not named, where, "its source or its subject claims to be a simulation: say valid or false")
    need(claim != "valid" or what["source"] == "chronos" and about.startswith(SIMULATION), where, "chronos has no such simulation")
    need("model" in what or not (what.get("part") or what.get("weights")), where, "part and weights belong to a model")
    need("subject" in what or what.get("binding") != "commit", where, "a commit belongs to a project")
