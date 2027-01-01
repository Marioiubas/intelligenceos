"""Reads a scenario (`chronos-scenario/1`). What this harness does not know, it refuses: it never leaves something out."""
import hashlib
import json

CHANGES = ("edit", "data", "project")
# The places for a fault that `witness.py` can confirm.
STEPS = (
    "enter read-config run-check open read-newest read-history read-approval read-evaluations check-inputs "
    "append look write-decision send write-outcome say"
).split()

# The fields of each command: those that it must have, and those that it may have.
COMMANDS = {
    "approve": ((), ()),
    "evaluate": (("model", "result"), ("part",)),
    "train": (("model", "weights", "result"), ()),
    "read": (("subject", "report", "commit", "result"), ()),
    "envelope": (("source", "id", "result"), ("subject", "model", "weights", "part", "binding", "simulation")),
    "deploy": (("model",), ("alias", "waive", "via")),
    "rollback": ((), ("alias", "saw", "names", "via")),
    "promote": (("model",), ("alias", "waive", "better")),
    "gate": ((), ("requires",)),
    "serve": ((), ()),
    "ask": (("model",), ("task",)),
    "edit": (("models",), ("max_age",)),
    "data": (("version",), ()),
    "project": (("name", "commit"), ("readable",)),
}
FAULTS = {
    "kill": (("command", "before", "number"), ()),
    "pause": (("command", "before", "number", "ticks"), ()),
    "unreadable": ((), ("until",)),
    "unwritable": ((), ("until",)),
    "clock": (("by",), ()),
}


class Refused(Exception):
    pass


def fields(where, entry, must, may):
    missing = [k for k in must if k not in entry]
    strange = [k for k in entry if k not in must and k not in may]
    if missing or strange:
        raise Refused(f"{where}: missing {missing}, unknown {strange}")


class Scenario:
    def __init__(self, path):
        with open(path, "rb") as f:
            raw = f.read()
        self.sha256 = hashlib.sha256(raw).hexdigest()
        j = json.loads(raw)
        must = ("schema", "name", "scenario", "model", "seed", "cluster", "workload")
        fields("scenario", j, must, ("faults", "horizon", "conditions", "notes", "description", "space"))
        if j["schema"] != "chronos-scenario/1" or not j["model"].startswith("intelos-control-"):
            raise Refused("this is no scenario of IntelligenceOS's control")
        if any(j.get("conditions", {}).values()):
            raise Refused("here a step of a program takes one tick and nothing is lost: jitter and loss have to be 0")
        self.name, self.horizon = j["name"], j.get("horizon", 1000)
        fields("cluster", j["cluster"], ("models",), ("max_age",))
        self.models, self.max_age = j["cluster"]["models"], j["cluster"].get("max_age")
        self.commands = []  # (tick, kind, what)
        for i, entry in enumerate(j["workload"], 1):
            kinds = [k for k in entry if k not in ("at", "node")]
            if len(kinds) != 1 or kinds[0] not in COMMANDS:
                raise Refused(f"command {i}: {kinds}")
            fields(f"command {i}", entry[kinds[0]], *COMMANDS[kinds[0]])
            self.commands.append((entry["at"], kinds[0], entry[kinds[0]]))
        self.faults = []
        for i, entry in enumerate(j.get("faults", []), 1):
            kind = entry.get("kind")
            if kind not in FAULTS:
                raise Refused(f"fault {i}: {kind}")
            must, may = FAULTS[kind]
            fields(f"fault {i}", entry, ("at", "kind") + must, may)
            if "before" in entry and entry["before"] not in STEPS:
                raise Refused(f"fault {i}: nothing can confirm that a fault is just before {entry['before']!r}")
            self.faults.append(entry)
