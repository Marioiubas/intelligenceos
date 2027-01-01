"""Was each fault where the scenario names it? A second opinion, from the log alone.

`machine.py` finds the place by the text of SQL statements, and names it. This does not read that: no statement, no
name of a step. It looks at what the program asked of the system: which files it opened, how often it opened the ledger,
which locks it asked for, what it wrote and sent, and what the records show that a look from outside found. If the two
do not agree, the run is inconclusive."""
import calendar
import json
import time

EPOCH = 1_790_000_000  # the harness's tick 0, in seconds since 1970
LEDGER = ("read-newest", "read-history", "read-approval", "read-evaluations", "append", "write-decision", "write-outcome")
DECISIONS = ("deploy", "promote", "rollback")


def reads_before(step, kind, newer):
    """How often a program has asked for a lock to read, between opening the ledger and this step."""
    order = []
    if kind in DECISIONS and newer:
        order.append("read-newest")
    if kind == "rollback":
        order.append("read-history")
    if kind not in ("gate", "ask"):
        order.append("read-approval")
    order += ["read-evaluations", "check-inputs"]
    return order.index(step) if step in order else None


class Witness:
    def __init__(self, scenario, log, newer):
        self.scenario, self.newer = scenario, newer
        self.log = [e for e in log if e["e"] not in ("goes", "trouble")]
        for e in self.log:
            if e["e"] == "point" and e["what"] in ("sql", "done"):
                e["what"] = {"sql": "statement", "done": "has read"}[e["what"]]
                e["text"] = ""
        self.complaints = []
        self.unfelt = []
        self.clock()
        for i, fault in enumerate(scenario.faults, 1):
            lines = [k for k, e in enumerate(self.log) if e["e"] == "fault" and e["fault"] == i]
            if not lines:
                continue  # it did not strike. `faults_that_struck` says so
            wrong = self.placed(fault, lines) if "before" in fault else self.lasting(fault, lines)
            if wrong:
                self.complaints.append(f"fault {i} ({fault['kind']}): {wrong}")
        self.failures()

    def of(self, n, lines):
        """What the program did for this command: [what, text]. Statements are left out."""
        return [
            (e["what"], e["text"])
            for e in lines
            if e["e"] == "point" and e.get("n") == n and e["what"] not in ("statement", "has read", "starts")
        ]

    # ---------- a fault at a place ----------

    def placed(self, fault, lines):
        at, n, step, number = lines[0], fault["command"], fault["before"], fault["number"]
        entry = self.log[at]
        if len(lines) > 1:
            return "it struck twice"
        if (entry["kind"], entry.get("n")) != (fault["kind"], n):
            return f"it struck command {entry.get('n')} as {entry['kind']}"
        if entry["t"] < fault["at"]:
            return f"it struck at {entry['t']}, before {fault['at']}"
        before, after = self.log[:at], self.log[at + 1 :]
        later = [e for e in after if e.get("n") == n and e["e"] in ("point", "row", "answer", "model")]
        if fault["kind"] == "pause":
            due = entry["t"] + fault["ticks"]
            held = next((e for e in after if e["e"] == "killed" and n in e["commands"] and e["n"] != n), None)
            if held and held["t"] <= due and not later:
                return self.place(n, step, number, before, None)  # killed with its service, for another command's sake
            if later and later[0]["t"] != due:
                return f"the program went on at {later[0]['t']} instead of {due}"
            if not later and due < self.scenario.horizon:
                return "the program never went on"
            return self.place(n, step, number, before, later)
        killed = next((k for k, e in enumerate(after) if e["e"] == "killed"), None)
        if killed is None or n not in after[killed]["commands"]:
            return "the program was not killed"
        # To write, it was let go until it asked for the lock.
        last, later = after[:killed], after[killed:]
        if any(e.get("n") == n and e["e"] in ("point", "row", "answer", "model") for e in later):
            return "the program lives on"
        if any(e["e"] == "row" for e in last):
            return "a record was written before the program was killed"
        last = [e for e in last if e["e"] == "point" and e.get("n") == n]
        return self.place(n, step, number, before, last)

    def place(self, n, step, number, before, later):
        """`later` is None if nobody can say what it would have done next."""
        kind = self.scenario.commands[n - 1][1]
        did, then = self.of(n, before), self.of(n, later or [])
        whats = [what for what, _ in did]
        # Each attempt opens the ledger again. What matters is since the last time.
        opens = whats.count("ledger")
        since = did[len(whats) - whats[::-1].index("ledger") :] if opens else did
        ready = next((k for k, (what, text) in enumerate(since) if what == "file" and text.endswith("/.intelos")), None)
        locks = [text for what, text in (since if kind == "ask" else since[(ready or 0) :]) if what == "locks"]
        sent = any(e["e"] == "model" and e["n"] == n for e in before)
        # It asks for the lock to read first. If the ledger cannot be read, that is as far as it gets.
        writes_next = later is None or [x for x in then if x[0] != "says"][:2] in (
            [("locks", "read"), ("locks", "write")],
            [("locks", "read"), ("failed", "read")],
        )
        last = whats[-1] if whats else None
        # Whoever is about to read or write the ledger has said to SQLite what, and is at no other place. Before it looks at
        # its inputs it has just read, and has not yet begun with something else.
        mine = [e["what"] for e in before if e["e"] == "point" and e.get("n") == n]
        about_to = step in LEDGER
        if step != "say" and about_to != (mine[-1:] == ["statement"]):
            return "the program was " + ("not " if about_to else "") + "about to use the ledger"
        if (step == "check-inputs") != (mine[-1:] == ["has read"]) and step != "say":
            return "the program had " + ("not " if step == "check-inputs" else "") + "just read the ledger"

        if step == "append":
            wrote = locks.count("write")
            if opens != number + 1 or ready is None:
                return f"the program had opened the ledger {opens} times"
            if wrote != (1 if kind == "train" else 0):
                return f"the program had asked to write {wrote} times since it opened the ledger"
            return None if writes_next else "the program did not ask to write next"
        if step in ("write-decision", "write-outcome"):
            earlier = locks.count("write")
            if number or earlier != (1 if sent and self.newer else 0):
                return f"the program had asked to write {earlier} times"
            if step == "write-decision" and (sent or not self.newer):
                return "a decision is not recorded at this moment"
            if step == "write-outcome" and (then.count(("locks", "read")) > 1 or any(what == "sends" for what, _ in then)):
                return "the request was not over after this record"
            if not sent and self.newer:
                # Asked at that moment which model it would take, the gateway named one, or none.
                route = [e["selected"] for e in before if e["e"] == "route" and e["n"] == n]
                if not route or (route[-1] is not None) != (step == "write-decision"):
                    return f"the gateway had chosen {route[-1:]}"
                written = ("failed", "write") not in then and then[2:]
                if written and (step == "write-decision") != any(what == "sends" for what, _ in then):
                    return "the request was sent after a refusal, or not after a decision"
            return None if writes_next else "the program did not ask to write next"
        if number and step not in ("open", "read-newest", "read-history", "read-approval", "read-evaluations", "check-inputs"):
            return f"there is no {step} number {number}"
        if step == "say":
            if any(what == "locks" for what, _ in then):
                return "the program went on with the ledger"
            return None if last == "says" else f"the last thing that it did was {last}"
        if step in ("enter", "look"):
            right = not whats and (not then or then[0][0] == "asked")
            return None if right else f"the program had done {whats[:9]}"
        if step == "read-config":
            return None if whats in (["config"], ["asked", "config"]) else f"the program had done {whats[:9]}"
        if step == "run-check":
            right = {"evaluate": "data", "train": "spawn", "read": "spawn"}[kind]
            first = whats.count(right) == 1 and "sends" not in whats and opens == (1 if kind == "read" else 0)
            return None if last == right and first else f"the last thing that it did was {last}"
        if step == "send":
            if sent or last != "sends":
                return "the program was not about to send"
            return None
        if step == "open":
            return None if last == "ledger" and opens == number + 1 else f"it had opened the ledger {opens} times"
        wanted = reads_before(step, kind, self.newer)
        if kind == "ask":
            ok = number == 0 and whats[:1] == ["asked"]
        else:
            ok = opens == number + 1 and ready is not None
        if not ok or wanted != len(locks) or "write" in locks:
            return f"the program had opened the ledger {opens} times and then asked for {len(locks)} locks"
        busy = [what for what, _ in since[(ready or 0) + 1 :] if what in ("data", "spawn", "says")]
        if step == "check-inputs" and busy:
            return "the program had begun to look at the files, or to answer"
        if step != "check-inputs" and then and then[0] != ("locks", "read"):
            return f"the next thing that it did was {then[0]}"
        return None

    # ---------- a fault that lasts ----------

    def lasting(self, fault, lines):
        ticks = [self.log[k]["t"] for k in lines]
        wanted = [fault["at"]] + ([fault["until"]] if fault.get("until") else [])
        return None if ticks == wanted else f"it was there from {ticks} instead of {wanted}"

    def failures(self):
        """Reads and writes of the ledger fail while the scenario says so, all of them, and no others."""
        # A program that is killed as it asks for the lock does not hear the answer.
        unheard = set()
        for k, e in enumerate(self.log):
            for n in e["commands"] if e["e"] == "killed" else []:
                last = [x for x in self.log[:k] if x["e"] == "point" and x.get("n") == n][-1:]
                unheard |= {(x["t"], n, x["text"]) for x in last if x["what"] == "locks"}
        for kind, what in (("unreadable", "read"), ("unwritable", "write")):
            spans = [(f["at"], f.get("until") or self.scenario.horizon) for f in self.scenario.faults if f["kind"] == kind]
            # Nothing can be written either while nothing can be read.
            lost = [(f["at"], f.get("until") or self.scenario.horizon) for f in self.scenario.faults if f["kind"] == "unreadable"]
            asked, failed = set(), set()
            for e in self.log:
                if e["e"] == "point" and (e["what"], e["text"]) == ("locks", what):
                    asked.add((e["t"], e.get("n")))
                elif e["e"] == "point" and (e["what"], e["text"]) == ("failed", what):
                    failed.add((e["t"], e.get("n")))
            due = {(t, n) for t, n in asked if any(a <= t < b for a, b in spans)}
            heard = {(t, n) for t, n in due if (t, n, what) not in unheard}
            # At `until` itself the order in the tick decides. The fault is over before the commands go on.
            # Not every read follows such a question: a program that opens the ledger reads before it, and so does one
            # that closes it.
            for t, n in sorted({(t, n) for t, n in failed if not any(a <= t < b for a, b in spans + lost)}, key=str):
                self.complaints.append(f"command {n} failed to {what} the ledger at {t}, and no fault was there")
            for t, n in sorted(heard - failed, key=str):
                self.complaints.append(f"command {n} could {what} the ledger at {t} in spite of the fault")
            if spans and not due | failed:
                self.unfelt.append(kind)

    def clock(self):
        """Each record has the time that the scenario gives its writer. A program takes the time first and then waits for
        its turn to write, so this is the tick at which it came to the place, also if it was held there."""
        jumps = [(f["at"], f["by"]) for f in self.scenario.faults if f["kind"] == "clock"]
        points = {}
        for e in self.log:
            if e["e"] == "point":
                # What the program would be told if it asked for the time at this moment.
                due = e["t"] + sum(by for at, by in jumps if at <= e["t"])
                if e["now"] != due:
                    self.complaints.append(f"command {e.get('n')} had the time {e['now']} at {e['t']}, and not {due}")
            if e["e"] == "point" and "n" in e:
                mine = points.setdefault(e["n"], [])
                if (e["what"], e["text"]) == ("locks", "write") and mine and mine[-1][1:] == ("locks", "read"):
                    came = mine[-2][0]
                    points[e["n"], "came"] = came
                mine.append((e["t"], e["what"], e["text"]))
            elif e["e"] == "row":
                came = points.get((e["n"], "came"))
                if came is None:
                    self.complaints.append(f"record #{e['row']['seq']} is there, but command {e['n']} did not ask to write")
                    continue
                ticks = came + sum(by for at, by in jumps if at <= came)
                seconds = calendar.timegm(time.strptime(e["row"]["recorded_at"][:19], "%Y-%m-%dT%H:%M:%S"))
                if seconds != EPOCH + ticks // 10:
                    self.complaints.append(f"record #{e['row']['seq']} says {e['row']['recorded_at']} at tick {ticks}")


def confirm(scenario, path, newer):
    with open(path) as f:
        return Witness(scenario, [json.loads(line) for line in f], newer)
