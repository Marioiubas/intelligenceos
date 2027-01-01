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
# The steps that the program has only since f9a021b.
NEW_STEPS = ("read-newest", "write-decision")
NEWEST = "f9a021b"
SIMULATION = "simulation:"
EVALUATIONS = 12  # the stand-in for the model server has to tell them apart
RESULTS = ("pass", "inconclusive", "fail")


def name(v):
    return isinstance(v, str) and bool(ONE_WORD.fullmatch(v))


def flag(v):
    return isinstance(v, bool)


def subject(v):
    return isinstance(v, str) and bool(re.fullmatch(r"[^\s/]+", v))


def title(v):
    """The name of a scenario. It is the name of a folder as well."""
    return isinstance(v, str) and bool(re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", v))


def word(v):
    return isinstance(v, str) and bool(re.fullmatch(r"\S+", v))


def text(v):
    return isinstance(v, str)


def entries(v):
    return isinstance(v, list) and all(isinstance(e, dict) for e in v)


def conditions(v):
    """Here a step of a program takes one tick and nothing is lost."""
    return isinstance(v, dict) and set(v) == {"jitter", "loss"} and all(number(0, 0)(x) for x in v.values())


def number(least, most):
    return lambda v: isinstance(v, int) and not isinstance(v, bool) and least <= v <= most


def one_of(*words):
    return lambda v: isinstance(v, str) and v in words


def requirements(v):
    return isinstance(v, list) and all(isinstance(r, str) and re.fullmatch(r"[a-z0-9_.][a-z0-9_.-]{0,63}(/\S+)?", r) for r in v)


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
# `ways.json` says how something comes about, where it can in more than one way: way -> the command it is for, and what this
# has to say. The model does not know of it. `a-file-of-it`: the evidence is bound to a file that only this commit has.
# `in-the-...`: the model sees another list of models, and here another part of what has to be approved changes.
WAYS = {
    "too-few-items": ("evaluate", {"result": "inconclusive"}),
    "unknown-schema": ("read", {"result": "inconclusive"}),
    "nobody-checked": ("read", {"result": "inconclusive"}),
    "a-file-of-it": ("envelope", {"binding": "commit"}),
    "no-object": ("envelope", {"binding": "wrong"}),
    "files-that-are-none": ("envelope", {"binding": "wrong"}),
    "a-digest-that-is-none": ("envelope", {"binding": "wrong"}),
    "a-contract-that-nobody-knows": ("envelope", {"simulation": "false"}),
    "another-warning": ("train", {"result": "fail"}),
    "an-error": ("train", {"result": "fail"}),
    "a-critical-one": ("train", {"result": "fail"}),
    "too-many-findings": ("train", {"result": "fail"}),
    "only-its-exit-status": ("train", {"result": "fail"}),
    "no-weights": ("train", {"result": "fail"}),
    "in-the-providers": ("edit", {}),
    "in-the-tasks": ("edit", {}),
    "in-the-policy": ("edit", {}),
    "in-the-gateway": ("edit", {}),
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


SCENARIO = {"schema": text, "name": title, "scenario": word, "model": text, "seed": number(0, 2**63 - 1), "cluster": anything}
SCENARIO |= {"workload": entries, "conditions": conditions, "horizon": TICKS}


class Scenario:
    def __init__(self, path):
        with open(path, "rb") as f:
            raw = f.read()
        self.sha256 = hashlib.sha256(raw).hexdigest()
        try:
            j = json.loads(raw)
        except ValueError as e:
            raise Refused(f"{path}: {e}") from None
        fields("scenario", j, SCENARIO, {"faults": entries, "description": text})
        if j["schema"] != "chronos-scenario/1" or not j["model"].startswith("intelos-control-"):
            raise Refused("this is no scenario of IntelligenceOS's control")
        self.name, self.horizon = j["name"], j["horizon"]
        fields("cluster", j["cluster"], *CONFIG)
        self.models, self.max_age = j["cluster"]["models"], j["cluster"].get("max_age")
        self.commands = []  # (tick, kind, what)
        for i, entry in enumerate(j["workload"], 1):
            kinds = [k for k in entry if k not in ("at", "node")]
            need(len(kinds) == 1 and kinds[0] in COMMANDS, f"command {i}", f"{kinds} is no command")
            fields(f"command {i}", entry, {"at": number(1, self.horizon), "node": one_of("n1"), kinds[0]: anything}, {})
            fields(f"command {i}", entry[kinds[0]], *COMMANDS[kinds[0]])
            self.commands.append((entry["at"], kinds[0], entry[kinds[0]]))
        need(self.commands, "workload", "there is no command")
        self.together()
        self.faults = []
        for i, entry in enumerate(j.get("faults", []), 1):
            kind = entry.get("kind")
            need(text(kind) and kind in FAULTS, f"fault {i}", f"{kind!r} is no fault")
            must, may = FAULTS[kind]
            when = {"at": number(1, self.horizon), "kind": anything}
            fields(f"fault {i}", entry, when | must, may)  # `before`: only what something can confirm
            until = entry.get("until", self.horizon)
            need("until" not in entry or entry["at"] < until <= self.horizon, f"fault {i}", "it ends before it begins, or after the run")
            struck = self.commands[entry["command"] - 1 : entry["command"]] if "command" in entry else None
            need(struck is None or struck and struck[0][1] not in CHANGES, f"fault {i}", "there is no such program")
            self.faults.append(entry)
        self.ways = self.read_ways()

    def fits(self, commit):
        """A fault before a step that this version does not have would never strike."""
        for i, fault in enumerate(self.faults, 1):
            missing = fault.get("before") in NEW_STEPS and not commit.startswith(NEWEST)
            need(not missing, f"{self.name}, fault {i}", f"{commit[:7]} has no {fault.get('before')}")

    def together(self):
        """What is wrong with values that are fine one by one. The model refuses the same."""
        files, reports, claims, aliases, known = {}, {}, {}, set(), {m["name"] for m in self.models}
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
                need("neuralsurgeon" not in asked, where, "nothing has tried a gate on what NeuralSurgeon says alone")
            if kind == "envelope":
                envelope(where, what)
                need(files.setdefault(what["id"], what) == what, where, "the same id is the same file")
                # Here the two have different kinds, so the second would not take the place of the first.
                about, claim = (what["source"], what.get("subject")), what.get("simulation", "no")
                need(claims.setdefault(about, claim) == claim, where, "one simulation is valid and another one of it is not")
            if kind == "read":
                file, says = (what["subject"], what["report"], what["commit"]), what["result"] == "fail"
                need(reports.setdefault(file, says) == says, where, "one report does not say two things")
        about = [what for _, kind, what in self.commands if kind in ("evaluate", "envelope") and "model" in what]
        need(len(about) <= EVALUATIONS, "evaluate", "too many to tell them apart")
        # Which evaluations a promotion compares depends on what happens before. Two models that are each better than
        # the other cannot be had from answers that are made before the run.
        need(len(promoted(self.commands)) <= 1, "promote", "two models cannot both be the better one")
        configured = self.models
        for _, i in sorted((at, i) for i, (at, _, _) in enumerate(self.commands)):
            _, kind, what = self.commands[i]
            configured = what["models"] if kind == "edit" else configured
            bases = [m["name"] for m in configured if "base" in m]
            need(kind != "train" or what["model"] in bases, f"command {i + 1}", "it trains a model that has no base then")
        need(not aliases & known, "the deployments", f"{sorted(aliases & known)} is the name of a model as well")

    def read_ways(self):
        """command -> how its result comes about, if not in the usual way."""
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "ways.json")) as f:
            entry = json.load(f).get(self.name)
        if entry is None:
            return {}
        need(entry["scenario"] == self.sha256, "ways.json", f"this is another {self.name}")
        ways = {int(n): way for n, way in entry["ways"].items()}
        for n, way in ways.items():
            where = f"ways.json, command {n}"
            need(0 < n <= len(self.commands) and way in WAYS, where, "there is no such command or way")
            kind, says = WAYS[way]
            _, is_kind, what = self.commands[n - 1]
            need(is_kind == kind and says.items() <= what.items(), where, f"{way} leads to something else")
            if way == "a-file-of-it":
                hidden = [w for _, k, w in self.commands if k == "project" and w["name"] == what["subject"] and not w.get("readable", True)]
                need(not hidden, where, "a file can be read although git cannot read the project")
            if way == "a-contract-that-nobody-knows":
                named = what["source"] == "chronos" or what.get("subject", "").startswith(SIMULATION)
                need(not named, where, "something else says already that it is a simulation")
            if way.startswith("in-the-"):
                self.only_more_models(where, n)
        few = {n for n, way in ways.items() if way == "too-few-items"}
        need(not few or few == {n for n, c in enumerate(self.commands, 1) if c[1] == "evaluate"}, "ways.json", "too few for all or none")
        return ways

    def only_more_models(self, where, n):
        """The model is told of models that are not there. So nothing may use them."""
        what = self.commands[n - 1][2]
        more = [m for m in what["models"] if m not in self.models]
        fine = more and all(m in what["models"] for m in self.models) and what.get("max_age") == self.max_age
        need(fine, where, "this does more than to add models")
        used = {w.get("model") for _, _, w in self.commands} | {m.get("base") for m in self.models}
        need(not used & ({m["name"] for m in more} | {"auto"}), where, "something uses what is not there")


def promoted(commands):
    """The models that a scenario calls better than whatever is in use."""
    return {what["model"] for _, kind, what in commands if kind == "promote" and what.get("better") is not False}


def envelope(where, what):
    about, claim = what.get("subject", ""), what.get("simulation", "no")
    need(("model" in what) != ("subject" in what), where, "it is about a model or about a subject")
    need(what["source"] not in ("intelos", "codeproof"), where, "this source has its own commands")
    named = what["source"] == "chronos" or about.startswith(SIMULATION)
    need(claim != "no" or not named, where, "its source or its subject claims to be a simulation: say valid or false")
    need(claim != "valid" or what["source"] == "chronos" and about.startswith(SIMULATION), where, "chronos has no such simulation")
    need(claim != "valid" or name(about.removeprefix(SIMULATION)), where, "its contract does not allow this name")
    need("model" in what or not (what.get("part") or what.get("weights")), where, "part and weights belong to a model")
    need("subject" in what or what.get("binding") != "commit", where, "a commit belongs to a project")
