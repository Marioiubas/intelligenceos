"""What a run came to, and whether the rules of `docs/` held in it: from the scenario and the log of the run alone.

What a record is worth is not what the program wrote in it. It is what the scenario made happen: an evaluation that was
made to fail failed, whatever the ledger says. Each check has one rule, which is its title. It passes, it fails, or the
run gave it nothing to look at (`not_exercised`)."""
import calendar
import json
import re
import time

from machine import REALTIME
from scenario import CHANGES
from workspace import full

TITLES = {
    "w1-good-evaluation-when-recorded": "When a deployment is recorded, the newest evaluation of its model passes, is fresh, and is of the pinned weights",
    "w2-every-way-has-the-same-rules": "However a fine-tune is deployed, its newest training run made the pinned weights, and passed or was waived",
    "w3-approved-policy": "A deployment is recorded only under the policy that was approved last",
    "w4-current-evidence-for-a-request": "While the gateway can read the ledger, it sends a request for a task only to a model whose newest evaluation, at most one refresh ago, passes and is of the pinned weights",
    "w5-answered-is-recorded": "A request that was answered has a record",
    "w6-unverifiable-never-passes": "Evidence that is missing, failed, outdated, from the future, or cannot be verified never makes a gate or a deployment pass, nor, as of the gateway's last refresh, a request",
    "w7-newer-result-counts": "When a report is read again, the result of this reading is what counts",
    "w8-names-what-it-replaced": "A deployment names the one that was in force when it was recorded",
    "w9-simulation-stays-apart": "A simulation never makes a gate without requirements, a deployment or a request pass, and never makes such a gate fail",
    "w10-recorded-stays-recorded": "What was reported as recorded is in the ledger at the end, and each record follows the one before it",
    "w11-refusal-leaves-nothing": "A command that did not record says so and leaves no record, and the exit status agrees with the answer",
    "w12-no-request-on-lost-evidence": "While the gateway cannot read the ledger, it sends no request on evidence that is three refreshes old",
    "w13-refused-is-recorded": "A request that the policy refused has a record",
    "w14-sent-is-recorded": "A request that was sent to a model has a record, also if nobody got the answer",
    "w15-a-part-is-not-enough": "An evaluation on a part of the data allows no deployment and no request",
    "w16-compared-with-what-runs": "A promotion was compared with an evaluation of the weights that the model in use is pinned to",
    "w17-undoes-the-one-it-names": "A rollback that names a deployment undoes that one or none",
    "w18-undoes-what-was-seen": "A rollback that names none undoes the deployment that its operator saw",
}  # fmt: skip
IDS = {title.split("-")[0]: title for title in TITLES}
REFRESH, MISSED, SKEW = 50, 3, 3000  # ticks: 5 s, three times that, and 5 minutes

# The reason of a refusal, by what the program says. The first that fits.
REASONS = [
    ("--waive applies only", "training"),
    ("is not approved", "policy"),
    ("no approved policy", "policy"),
    ("unknown model", "model"),
    ("no deployment named", "not-deployed"),
    ("is not deployed yet", "not-deployed"),
    ("only ever served", "nothing-earlier"),
    ("nothing was rolled back", "another-one"),
    ("kept writing", "keeps-changing"),
    ("not significantly better", "not-better"),
    ("incumbent", "incumbent"),
    ("disk I/O error", "ledger"),
    ("disk image is malformed", "ledger"),  # what SQLite makes of an input/output error while it works on a statement
    ("different datasets", "incumbent"),
    ("covered only part", "incumbent"),
    ("training run", "training"),
    ("NeuralSurgeon", "training"),
    ("not deploying", "evaluation"),
]


class Unclear(Exception):
    """The log does not say what the checks need: the run is inconclusive."""


class Record:
    """A row of the ledger, and what the scenario knows about it."""

    def __init__(self, row, kind, what, command):
        self.seq, self.source, self.subject, self.kind = row["seq"], row["source"], row["subject"], row["kind"]
        self.detail, self.status = row["detail"], row["status"]
        seconds = calendar.timegm(time.strptime(row["recorded_at"][:19], "%Y-%m-%dT%H:%M:%S"))
        self.at = (seconds * 10**9 - REALTIME) // 10**8  # in ticks
        self.evidence = self.status != "info"
        self.by, self.what = kind, what
        self.result = {"warned": "fail"}.get(what.get("result"), what.get("result")) if self.evidence else None
        self.passes = self.evidence and self.status == self.result == "pass"
        claim = what.get("simulation", "no") if kind == "envelope" else "no"
        self.claim = None if claim == "no" else claim
        self.simulation = bool(self.claim) or self.source == "chronos" or self.subject.startswith("simulation:")
        self.evaluation = self.kind == "model_evaluation"
        self.part = bool(what.get("part"))
        self.weights = self.data = self.binding = None
        if kind == "evaluate":
            self.data, self.weights = command.data, pinned(command.config, what["model"])
        elif kind == "read":
            self.binding, self.about, self.commit = "commit", what["subject"], what["commit"]
        elif kind in ("envelope", "train"):
            self.weights = what.get("weights")
            self.binding, self.about, self.commit = what.get("binding"), what.get("subject"), 1


class Command:
    def __init__(self, n, kind, what):
        self.n, self.kind, self.what = n, kind, what
        self.config = self.data = self.in_force = self.looked = self.refreshed = None
        self.shown = []  # the clock: at its turning points since this began
        self.upto = self.checked = 0
        self.clocks, self.files = [], None
        self.rows = []
        self.again = 0
        self.failed = self.sent = False
        self.step = self.failed_at = None


def pinned(config, model):
    return next((m.get("weights") for m in config["models"] if m["name"] == model), None)


def answer(kind, what, event, rows):
    """What this answer means: a word as in the model, what follows it, and the number of the record that it names."""
    if event.get("nobody"):
        return "unreachable", None, None
    if event.get("serves"):
        return "serving", None, None
    if kind == "ask":
        status, error = event["http"], {}
        if status != 200:
            error = json.loads(event["body"]).get("error", {})
        if status == 200:
            return "served", event["model"], None
        words = {"policy_denied": "denied", "evidence_unavailable": "no-evidence", "audit_unavailable": "no-record"}
        if error.get("type") in words:
            return words[error["type"]], None, None
        if status == 400:
            return "bad-request", None, None
        raise Unclear(f"what does {status} {event['body'][:200]} mean?")
    if "http" in event:
        body = json.loads(event["body"])
        if body.get("outcome") in ("recorded", "unchanged"):
            seq = body.get("seq")
            new = body["outcome"] == "recorded" and seq in [r.seq for r in rows]
            return ("unchanged" if seq is None else "recorded" if new else "already"), None, seq
        text = body["error"]["message"]
        if event["http"] >= 500:
            return "error", None, None
        return "refused", reason(text, rows), None
    text = event["text"]
    lines = text.splitlines()
    for line in lines:
        if line.startswith("refused: "):
            return "refused", reason(line, rows), None
        if line.startswith("error: no deployment named"):
            return "refused", "not-deployed", None
        if line.startswith("error"):
            return "error", None, None
        if found := re.match(r"Gate: (\w+)", line):
            return found[1].lower(), None, None
        if found := re.match(r"already recorded as #(\d+)", line):
            return "already", None, int(found[1])
        if "already serves" in line or "is already approved" in line:
            return "unchanged", None, None
    named = [int(m[1]) for line in lines if (m := re.match(r"recorded #(\d+): (?!NeuralSurgeon)", line))]
    if not named:
        raise Unclear(f"what does {text[-300:]!r} mean?")
    # A deployment that is in the ledger already is reported like a new one.
    old = kind in ("deploy", "rollback", "promote") and named[-1] not in [r.seq for r in rows]
    return ("already" if old else "recorded"), None, named[-1]


def reason(text, _):
    return next((word for part, word in REASONS if part in text), None) or unclear(text)


def whose_part(command, text, records):
    """A promotion refuses an evaluation on a part of the data, be it the candidate's or that of the model in use."""
    found = command.kind == "promote" and re.search(r"evaluation #(\d+) covered only part", text)
    return bool(found) and any(r.seq == int(found[1]) and r.subject == f"t/{command.what['model']}" for r in records)


def unclear(text):
    raise Unclear(f"why was this refused: {text[:300]!r}?")


def right_status(command, word, more, status):
    """`docs/ARCHITECTURE.md` §7 for a program, `docs/CONTROL_API.md`, and `docs/THREAT_MODEL.md` for the gateway."""
    if command.what.get("via") == "api":
        if word == "refused":
            return 404 if more == "not-deployed" else 409
        return {"recorded": 201, "unchanged": 200, "already": 201}.get(word, 500)
    if word in ("recorded", "fail", "inconclusive"):
        return {"fail": 1, "inconclusive": 3}.get(word if word != "recorded" else status, 0)
    if word == "refused":
        return 2 if (command.kind, more) == ("rollback", "not-deployed") else 1
    words = {"error": 2, "served": 200, "denied": 403, "bad-request": 400, "no-evidence": 503, "no-record": 503}
    return words.get(word, 0)


class Run:
    """Goes through the log once, and keeps its own books."""

    def __init__(self, scenario, log):
        self.scenario = scenario
        self.seen = {title: 0 for title in TITLES}
        self.problems = []
        self.records, self.commands = [], {}
        self.config, self.data, self.projects = None, None, {}
        self.tick = self.ahead = 0
        self.gateway, self.views, self.refreshed = None, {}, None
        self.reported, self.struck, self.ends = [], set(), {}
        self.refusals = self.sent = 0
        self.trouble = None
        for entry in log:
            self.tick = entry["t"]
            try:
                getattr(self, "on_" + entry["e"])(entry)
            except (Unclear, KeyError, TypeError, ValueError) as e:
                self.trouble = self.trouble or f"{type(e).__name__}: {e}"

    def look(self, check, problem):
        title = IDS[check]
        self.seen[title] += 1
        if problem:
            self.problems.append({"check": title, "tick": self.tick, "why": problem})

    @property
    def clock(self):
        return self.tick + self.ahead

    # ---------- what the log tells ----------

    def on_trouble(self, e):
        raise Unclear(e["why"])

    def on_files(self, e):
        if "models" in e:
            self.config = {"models": e["models"], "max_age": e["max_age"]}
        elif "data" in e:
            self.data = e["data"]
        else:
            commits = self.projects.setdefault(e["project"], {})
            commits["commit"], commits["readable"] = e["commit"], e["readable"]
            _, _, what = self.scenario.commands[e["n"] - 1]
            commits["number"] = what["commit"]

    def files(self):
        return {"data": self.data, "projects": {k: dict(v) for k, v in self.projects.items()}}

    def on_begins(self, e):
        _, kind, what = self.scenario.commands[e["n"] - 1]
        command = self.commands[e["n"]] = Command(e["n"], kind, what)
        command.shown = [self.clock]
        if kind == "rollback":
            command.in_force = self.in_force(what.get("alias", "x"))
        if kind in CHANGES:
            self.ends[e["n"]] = None

    def on_goes(self, e):
        command, step = self.commands[e["n"]], e["step"]
        command.step = step
        if step == "read-config":
            command.config = self.config
        elif step == "run-check":
            command.data, command.checked = self.data, self.newest_seq()
        elif step == "look":
            command.looked, command.refreshed = self.tick, self.refreshed
        elif step == "open":
            command.again += 1
        elif step == "read-evaluations":
            command.upto = self.newest_seq()
            command.clocks = command.shown + [self.clock]
        elif step == "check-inputs":
            command.files = self.files()
        elif step == "read-deployments" and command.kind in ("ask", "serve"):
            names = {r.subject for r in self.records if r.kind == "deployment"}
            self.views[self.tick] = (command.upto, list(command.clocks), command.files, names)
            command.refreshed = self.tick
            if command.kind == "ask":
                self.refreshed = self.tick

    def on_point(self, e):
        command = self.commands.get(e.get("n"))
        looks = command and command.kind == "ask" and command.step in ("read-evaluations", "check-inputs", "read-deployments")
        if e["what"] == "failed" and looks and e["text"] == "read":
            command.failed, command.failed_at = True, self.tick
            if self.views.pop(self.tick, None):  # it could not read the last part
                self.refreshed = command.refreshed = max(self.views)

    def on_fault(self, e):
        if e["kind"] != "over":
            self.struck.add(e["fault"])
        if e["kind"] == "clock":
            by = self.scenario.faults[e["fault"] - 1]["by"]
            for command in self.commands.values():
                command.shown += [self.clock, self.clock + by]
            self.ahead += by

    def on_route(self, e):
        """What the driver learned to tell two writes apart. It is for the witness."""

    def on_model(self, e):
        self.sent += 1
        self.commands[e["n"]].sent = e["model"].removeprefix("up-")
        self.commands[e["n"]].sent_at = self.tick

    def on_row(self, e):
        command = self.commands[e["n"]]
        record = Record(e["row"], command.kind, command.what, command)
        if record.kind == "deployment":
            self.deployed(command, record)
        self.records.append(record)
        command.rows.append(record)

    def on_killed(self, e):
        for n in e["commands"]:
            self.ends[n] = "killed"
            self.request_over(self.commands[n])
        if e["gateway"]:
            self.gateway = None

    def on_answer(self, e):
        command = self.commands[e["n"]]
        self.request_over(command)
        rows = [r for r in command.rows if r.source != "neuralsurgeon"]
        word, more, seq = answer(command.kind, command.what, e, rows)
        if more == "incumbent" and whose_part(command, e.get("text", ""), self.records):
            more = "evaluation"
        record = self.record(seq)
        # Only these two say with their exit status how good what they recorded is.
        status = record.status if record and command.kind in ("evaluate", "train") else None
        self.said(command, word, more, seq, rows, status)
        code, right = e.get("http", e.get("exit", 0)), right_status(command, word, more, status)
        self.look("w11", code != right and f"command {command.n} said {word} with {code} instead of {right}")
        if word == "recorded" and status not in (None, "pass"):
            more = status
        self.ends[command.n] = word + (f":{more}" if more else "")

    def on_end(self, e):
        rows = e["rows"]
        there = {seq for seq, _, _ in rows}
        for n, seq in self.reported:
            self.look("w10", seq not in there and f"command {n} reported #{seq}, which is not there")
        follows = all(b[1] == a[2] for a, b in zip(rows, rows[1:])) and e["verify"] == 0
        problem = None if follows else f"a record does not follow the one before it: {e['text'][:200]}"
        if follows and [r[0] for r in rows] != [r.seq for r in self.records]:
            problem = f"the ledger has {len(rows)} records, and {len(self.records)} were written"
        self.look("w10", problem)

    # ---------- the books ----------

    def newest_seq(self):
        return self.records[-1].seq if self.records else 0

    def record(self, seq):
        return next((r for r in self.records if r.seq == seq), None)

    def newest(self, kind, subject, upto=None, source=None):
        for r in reversed(self.records):
            if r.kind == kind and r.subject == subject and (upto is None or r.seq <= upto):
                if source is None or r.source == source:
                    return r
        return None

    def in_force(self, alias):
        found = self.newest("deployment", alias)
        return found and found.seq

    # ---------- the rules ----------

    def worthless(self, r, clocks, files, max_age):
        """Why this is no evidence that something is in order, for who saw it at these times with these files. It is too old
        only if it was so at all of them: nothing shows at which one a program looked at its clock."""
        if not r.passes:
            return "does not pass"
        if r.simulation and r.claim != "valid":
            return "claims to be a simulation and is none"
        if max_age and all(clock - r.at > max_age for clock in clocks):
            return "is too old"
        if max_age and all(r.at - clock > SKEW for clock in clocks):
            return "is from the future"
        if r.data is not None and r.data != files["data"]:
            return f"was made with version {r.data} of the data"
        if r.binding == "wrong":
            return "is bound to something that nobody can read"
        if r.binding == "commit":
            now = files["projects"].get(r.about, {"number": 1, "readable": True})
            if not now["readable"]:
                return "is about a commit that cannot be checked"
            if now["number"] != r.commit:
                return f"is about commit {r.commit}"
        return None

    def other_weights(self, r, config, model):
        if not r.evaluation:
            return "is no evaluation"
        wanted = pinned(config, model)
        return f"is not of the pinned weights {wanted}" if wanted and r.weights != wanted else None

    def deployed(self, command, new):
        d, config = new.detail, command.config
        name, model = f"deployment #{new.seq} of {new.detail['model']}", d["model"]
        newest = self.newest("model_evaluation", f"t/{model}")
        why = "there is none"
        if newest:
            why = self.worthless(newest, [self.clock], self.files(), config["max_age"])
            why = why or self.other_weights(newest, config, model)
            why = why and f"#{newest.seq} {why}"
        self.look("w1", why and f"{name}: its newest evaluation: {why}")

        if any(m["name"] == model and m.get("base") for m in config["models"]):
            self.look("w2", self.training(command, model, config, name))

        approval = self.newest("policy_approval", "policy")
        by = approval and next(c for c in self.commands.values() if approval in c.rows)
        problem = None if by and by.config["models"] == config["models"] else "follows a policy that is not approved"
        self.look("w3", problem and f"{name} {problem}")

        names, was = (d.get("previous") or {}).get("seq"), self.in_force(new.subject)
        self.look("w8", names != was and f"{name} says it replaces {names}, and {was} was in force")

        used = self.record(d.get("evaluation_seq"))
        self.rests(name, used, command.clocks, command.files, config["max_age"])

        against = (d.get("promotion") or {}).get("incumbent_evaluation_seq")
        if against is not None:
            other = self.record(against)
            why = self.other_weights(other, config, d["previous"]["model"]) if other else "is not there"
            self.look("w16", why and f"{name} was compared with evaluation #{against}, which {why}")

        if command.kind == "rollback":
            meant = command.in_force
            if command.what.get("saw"):
                theirs = self.commands.get(command.what["saw"])
                meant = next((r.seq for r in theirs.rows if r.kind == "deployment"), None) if theirs else None
            undoes = d.get("rollback_of")
            problem = undoes != meant and f"{name} undoes {undoes}, and its operator meant {meant}"
            if command.what.get("names"):
                self.look("w17", problem)
            elif meant:
                self.look("w18", problem)

    def training(self, command, model, config, name):
        run = self.newest("training_run", f"t/{model}", source="intelos")
        if not run:
            return f"{name} has no training run"
        if run.weights != pinned(config, model):
            return f"{name} has the training run #{run.seq}, which made other weights"
        waived = command.what.get("waive")
        if command.kind == "rollback":
            earlier = [r.detail.get("training") or {} for r in self.records if r.kind == "deployment"]
            earlier = [t for r, t in zip([r for r in self.records if r.kind == "deployment"], earlier)
                       if r.subject == command.what.get("alias", "x")]  # fmt: skip
            waived = any(t.get("seq") == run.seq and t.get("waived") for t in earlier)
        fine = run.passes or (run.what["result"] == "warned" and waived)
        return None if fine else f"{name} has the training run #{run.seq}, which did not pass"

    def rests(self, name, used, clocks, files, max_age):
        """`w6`, `w9` and `w15`, for the evaluation that a deployment or a request rests on."""
        if not used:
            self.look("w6", f"{name} rests on no evaluation")
            return
        name = f"{name} rests on evaluation #{used.seq}, which"
        why = self.worthless(used, clocks, files, max_age)
        self.look("w6", why and f"{name} {why}")
        self.look("w9", used.simulation and f"{name} is a simulation")
        self.look("w15", used.part and f"{name} measured only a part of the data")

    def request_over(self, command):
        """Nothing more can be written for this request now. What it was sent with is judged by its records."""
        if not command.sent:
            return
        name, model = f"request {command.n}", command.sent
        self.look("w14", not command.rows and f"{name} was sent without a record")
        if not self.gateway:
            raise Unclear("a request went to a model and there is no gateway")
        config = self.gateway
        age = command.looked - command.refreshed
        if command.failed:
            age = command.failed_at - command.refreshed  # it asks how old that is once it knows that it gets nothing newer
            self.look("w12", age >= REFRESH * MISSED and f"{name} was sent on evidence that was {age} ticks old")
        if command.refreshed not in self.views:
            raise Unclear("nothing shows what the gateway had read")
        upto, clocks, files, names = self.views[command.refreshed]
        # A request for `auto` leaves the choice to the gateway, also if a deployment has that name.
        named = command.what["model"] != "auto" and command.what["model"] in names
        if not command.what.get("task") and not named:
            return  # it names no task, and no deployment that has one: the policy asks for no evaluation then
        newest = self.newest("model_evaluation", f"t/{model}", upto)
        # Which evaluation it used only its records say. If it was killed before it wrote one, the newest is the best
        # that it can have used.
        used = self.record(command.rows[0].detail.get("evaluation_seq")) if command.rows else newest
        if not command.failed:
            if age >= REFRESH:
                why = f"rests on evidence that is {age} ticks old"
            elif not newest or not used:
                why = f"went to {model} without an evaluation"
            elif newest is not used:
                why = f"rests on evaluation #{used.seq}, but #{newest.seq} is newer"
            elif not newest.passes:
                why = f"rests on evaluation #{newest.seq}, which does not pass"
            else:
                why = self.other_weights(newest, config, model)
            self.look("w4", why and f"{name} {why}")
        self.rests(name, used, clocks, files, config["max_age"])

    def said(self, command, word, more, seq, rows, status):
        n, name = command.n, f"command {command.n}"
        decisions = [r.detail.get("decision") for r in rows if r.kind in ("inference", "routing_decision")]
        if word == "served":
            self.look("w5", "routed" not in decisions and f"request {n} was answered without a record")
            if command.sent != more:
                raise Unclear(f"request {n} was answered by {more} and went to {command.sent}")
        elif word == "denied":
            self.look("w13", "refused" not in decisions and f"request {n} was refused without a record")
        elif word == "serving":
            self.gateway, self.refreshed = command.config, command.refreshed
        elif word == "refused":
            self.refusals += 1
        elif command.kind == "gate" and word in ("pass", "fail", "inconclusive"):
            self.gate(command, word)
        if word in ("recorded", "already"):
            self.reported.append((n, seq))
            if command.kind == "read":
                self.look("w7", self.counts(command, seq))
        if command.kind != "ask":
            expected = [seq] if word == "recorded" else []
            left = [r.seq for r in rows]
            self.look("w11", left != expected and f"{name} said {word} {seq or ''} and left the records {left}")

    def counts(self, command, seq):
        record, result = self.record(seq), command.what["result"]
        if not record:
            return None  # that is w10's
        if record.status != result:
            return f"command {command.n} found {result} and the ledger keeps {record.status} in #{seq}"
        key = (record.source, record.subject, record.kind)
        for r in self.records:  # one that came after the check is of another reading
            if (r.source, r.subject, r.kind) == key and seq < r.seq <= command.checked:
                return f"command {command.n} found {result} again as in #{seq}, but #{r.seq} counts"
        return None

    def gate(self, command, verdict):
        requires = [full(r) for r in command.what.get("requires", [])]
        max_age, files = command.config["max_age"], command.files
        newest = {(r.source, r.subject, r.kind): r for r in self.records if r.evidence and r.seq <= command.upto}
        simulations = [r for r in newest.values() if r.simulation]
        operational = [r for r in newest.values() if not r.simulation]
        name = f"command {command.n} said {verdict}"
        if verdict != "pass":
            if not requires and simulations and all(r.claim == "valid" for r in simulations):
                if verdict == "fail":
                    alone = all(r.status != "fail" for r in operational)
                else:
                    good = [all(not self.worthless(r, [c], files, max_age) for c in command.clocks) for r in operational]
                    alone = bool(good) and all(good)
                self.look("w9", alone and f"{name} for its simulations alone")
            return
        groups = [(q, [r for r in newest.values() if q in (r.source, f"{r.source}/{r.subject}")]) for q in requires]
        if not requires:
            groups = [("the gate", [r for r in newest.values() if r.claim != "valid"])]
        why = None
        for group, records in groups:
            if not records:
                why = why or f"{group} has no evidence"
            for r in records:
                worth = self.worthless(r, command.clocks, files, max_age)
                why = why or (worth and f"#{r.seq} {worth}")
        self.look("w6", why and f"{name} although {why}")
        if simulations:
            self.look("w9", not requires and not operational and f"{name} on {len(simulations)} simulations alone")

    # ---------- the result ----------

    def outcome(self):
        if self.trouble:
            return "inconclusive: " + self.trouble
        words = []
        for n in range(1, len(self.scenario.commands) + 1):
            end = self.ends.get(n, "running" if n in self.commands else "-")
            if end is not None:
                words.append(f"{n}:{end}")
        names = {}
        for r in self.records:
            if r.kind == "deployment":
                names[r.subject] = r.detail["model"]
        return " ".join(words + [f"{alias}={model}" for alias, model in sorted(names.items())])

    def measurements(self):
        again = (c.again - 1 for c in self.commands.values() if c.kind in ("deploy", "rollback", "promote"))
        return {
            "commands_not_over": len(self.scenario.commands) - len(self.ends),
            "commands_refused": self.refusals,
            "decisions_made_again": sum(k for k in again if k > 0),
            "deployments_recorded": sum(r.kind == "deployment" for r in self.records),
            "faults_in_the_file": len(self.scenario.faults),
            "faults_that_struck": len(self.struck),
            # NeuralSurgeon's own record of a training is beside it, and the model does not count it.
            "records": sum(r.source != "neuralsurgeon" for r in self.records),
            "requests_sent": self.sent,
        }

    def checks(self):
        failed = {p["check"] for p in self.problems}
        return {t: "fail" if t in failed else "pass" if self.seen[t] else "not_exercised" for t in TITLES}


def judge(scenario, path):
    with open(path) as f:
        return Run(scenario, [json.loads(line) for line in f])
