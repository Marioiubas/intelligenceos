"""Runs the real `intelos` through a scenario, one step of one program at a time, and writes down what happens.

The library `points.c` stops each program where it is about to do something and asks. This is the one that answers. One
tick of the scenario is one step of each program, as in the model: a program that reaches a step at tick 7 goes on at
tick 8, and a fault that names the step kills it there or keeps it waiting. Nothing else decides when a program runs, so
what happens is the same each time; only what a service does to take a second request can be a line earlier or later in the
log. Programs never wait for time to pass: they are told that it has.

What is written down (`log.jsonl`) is all that the witness and the checks get to see.
"""
import heapq
import json
import mmap
import os
import re
import selectors
import signal
import socket
import sqlite3
import struct
import subprocess
import time

from scenario import CHANGES
from workspace import API, GATEWAY, MODELS, NEWER, TOKEN, Workspace

TICK = 100_000_000  # nanoseconds: 0.1 s, so the gateway's refresh of 5 s is 50 ticks
MONOTONIC, REALTIME = 10**17, 1_790_000_000 * 10**9
PATIENCE = 30  # seconds until a program that says nothing is a problem of the harness

LATEST = re.compile(r"SELECT \* FROM records WHERE seq IN \( ?SELECT MAX\(seq\)")
QUERIES = [
    ("read-newest", re.compile(r"SELECT COALESCE\(MAX\(seq\), 0\) FROM records")),
    ("read-approval", re.compile(r"SELECT .*kind = 'policy_approval' ORDER BY seq DESC LIMIT 1$")),
    ("read-evaluations", LATEST),
    ("read-history", re.compile(r"SELECT .*subject = .*kind = 'deployment' ORDER BY seq DESC LIMIT")),
    ("read-deployments", re.compile(r"SELECT .*source = 'intelos' AND kind = 'deployment' ORDER BY seq DESC LIMIT")),
    ("read-training", re.compile(r"SELECT .*source = 'intelos' .*kind = 'training_run' ORDER BY seq DESC LIMIT 1$")),
]
# What a program says before its answer.
REMARKS = re.compile(r"waived on |warning: |intelos: |recorded #\d+: NeuralSurgeon |.* \d+/\d+ vs .* on the same items")


class Trouble(Exception):
    """The harness could not do what the scenario says: the run is inconclusive."""


class Line:
    """The connection of one thread of a program."""

    def __init__(self, sock):
        self.sock, self.buffer, self.pid, self.tid = sock, b"", 0, 0

    def go(self):
        try:
            self.sock.send(b"g")
        except OSError:
            pass  # it was killed


class Program:
    def __init__(self, kind, popen, out):
        self.kind, self.popen, self.pid, self.out = kind, popen, popen.pid, out
        self.over = self.remark = False
        self.line_over = True
        self.pidfd = os.pidfd_open(popen.pid)


# A program asks for the lock to read and then for the one to write. If the ledger cannot be read it does not get that far.
BEFORE_A_WRITE = (("locks", "write"), ("failed", "read"))


class Task:
    """What works on one command."""

    def __init__(self, n, kind, what):
        self.n, self.kind, self.what = n, kind, what
        self.program = None
        self.client = None  # its connection, if it asks a service
        self.step = None
        self.line = None  # who waits for an answer at this step; none if the step cannot be seen
        self.arrived = self.over = False
        self.reached = {}
        self.asked = self.opened = self.sent = self.failed = self.routed = self.asked_waiver = False
        self.appends = 0
        self.then = None  # the step after one that cannot be seen


class Client:
    def __init__(self, sock, n):
        self.sock, self.n, self.answer, self.over = sock, n, b"", False
        self.request = b""

    def go(self):
        self.sock.sendall(self.request)


class Machine:
    def __init__(self, scenario, commit, program, library, folder, faults=None):
        self.scenario, self.commit, self.library = scenario, commit, library
        self.faults = scenario.faults if faults is None else faults
        self.repaired = commit in NEWER
        self.folder = folder
        os.makedirs(folder)
        self.program = os.path.realpath(program)
        self.log_file = open(f"{folder}/log.jsonl", "w")
        self.tick = self.ahead = self.small = self.order = 0
        self.queue, self.struck, self.active = [], set(), set()
        self.tasks, self.programs, self.lines, self.threads = {}, {}, set(), {}
        self.gateway = self.api = self.driven = None
        self.writes = self.about_to_write = None
        self.auto = True
        self.newest = 0
        self.recorded = {}  # the deployment that each command recorded
        self.waiting = []  # requests to the control API that are not let in yet
        self.let_in = None  # the last one that was
        self.selector = selectors.DefaultSelector()
        with open(f"{folder}/shared", "wb") as f:
            f.write(bytes(32))
        self.shared_file = open(f"{folder}/shared", "r+b")
        self.shared = mmap.mmap(self.shared_file.fileno(), 32)
        self.clock()
        self.points = socket.socket(socket.AF_UNIX)
        here = os.open(folder, os.O_RDONLY)  # the name of a socket has to be short
        self.points.bind(f"/proc/self/fd/{here}/harness")
        os.close(here)
        self.points.listen(64)
        self.points.setblocking(False)
        self.selector.register(self.points, selectors.EVENT_READ, self.a_thread)
        self.address = self.models = None
        self.stand_in()
        # It gets everything but the faults.
        its = scenario.commands, scenario.ways, scenario.models, scenario.max_age
        self.workspace = Workspace(folder, self.address, *its, self.repaired, os.path.dirname(library))

    # ---------- the record of the run ----------

    def log(self, event, n=None, **more):
        entry = {"t": self.tick, "e": event}
        if n is not None:
            entry["n"] = n
        entry.update(more)
        self.log_file.write(json.dumps(entry, ensure_ascii=False) + "\n")

    def clock(self):
        self.shared[0:16] = struct.pack(
            "<qq", MONOTONIC + self.tick * TICK, REALTIME + (self.tick + self.ahead) * TICK + self.small
        )

    # ---------- the stand-in for the model server ----------

    def stand_in(self):
        """It answers from the scenario's commands alone, and never learns of a fault."""
        for i in range(200):
            k = (os.getpid() * 7 + i * 251 + 1) % 60000
            address = f"127.{1 + k // 250 // 250}.{k // 250 % 250}.{1 + k % 250}"
            self.models = socket.socket()
            self.models.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                self.models.bind((address, MODELS))
            except OSError:
                self.models.close()
                continue
            self.address = address
            break
        else:
            raise Trouble("there is no free address")
        self.models.listen(128)
        self.models.setblocking(False)
        self.selector.register(self.models, selectors.EVENT_READ, self.a_customer)

    def a_customer(self, _):
        try:
            sock, _ = self.models.accept()
        except BlockingIOError:
            return
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        buffer = bytearray()

        def reads(_):
            try:
                more = sock.recv(65536)
            except OSError:
                more = b""
            if not more:
                self.selector.unregister(sock)
                sock.close()
                return
            buffer.extend(more)
            while b"\r\n\r\n" in buffer:
                head, body = bytes(buffer).split(b"\r\n\r\n", 1)
                length = int(re.search(rb"content-length: (\d+)", head.lower())[1])
                if len(body) < length:
                    return
                del buffer[: len(head) + 4 + length]
                key = re.search(rb"authorization: bearer (\S+)", head.lower())
                text, n = self.workspace.answer(json.loads(body[:length]), key and key[1].decode())
                if n is not None:
                    self.log("model", n, model=json.loads(body[:length])["model"])
                reply = json.dumps(
                    {
                        "choices": [{"message": {"role": "assistant", "content": text}}],
                        "usage": {"prompt_tokens": 1, "completion_tokens": 1},
                    }
                ).encode()
                sock.sendall(
                    b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: %d\r\n\r\n" % len(reply)
                    + reply
                )

        self.selector.register(sock, selectors.EVENT_READ, reads)

    # ---------- what the programs report ----------

    def a_thread(self, _):
        try:
            sock, _ = self.points.accept()
        except BlockingIOError:
            return
        line = Line(sock)
        self.lines.add(line)
        self.selector.register(sock, selectors.EVENT_READ, lambda _: self.hears(line))

    def hears(self, line):
        try:
            more = line.sock.recv(65536)
        except OSError:
            more = b""
        if not more:
            self.selector.unregister(line.sock)
            line.sock.close()
            self.lines.discard(line)
            return
        line.buffer += more
        if line.buffer.endswith(b"\n"):
            pid, tid, now, what, text = (line.buffer.decode("utf-8", "replace")[:-1] + " ").split(" ", 4)
            line.buffer, line.pid, line.tid = b"", int(pid), int(tid)
            line.now = (int(now) - REALTIME) // TICK
            text = text[:-1]  # the one that was added above
            if what == "says" and (program := self.programs.get(line.pid)):
                # It may write a line in pieces. Whether this is a remark shows at its beginning.
                begins = program.line_over
                program.line_over = text.endswith("\v")
                if begins:
                    program.remark = bool(REMARKS.match(text))
            self.point(line, what, " ".join(text.split()))

    def owner(self, line, what, text):
        """Whose point this is."""
        program = self.programs.get(line.pid)
        if program is None:
            return None
        if program.kind not in ("api", "gateway") or program.over:
            return program.task
        if what == "asked":
            return self.driven  # a request is sent when nothing else goes on
        if program.kind == "api":
            if what == "config" and self.waiting:
                task = self.waiting.pop(0)
                self.threads[line.tid] = task
                return task
            task = self.threads.get(line.tid)
            if task and not task.over and not what == "says":
                return task
        driven = self.driven
        return driven if driven and driven.program is program else None

    def point(self, line, what, text):
        task = None if self.auto else self.owner(line, what, text)
        if not self.auto:
            self.log("point", task and task.n, what=what, text=text, now=line.now)
        if self.writes is not None and line.pid == self.writes and (what, text) in BEFORE_A_WRITE:
            self.about_to_write = line
            return
        step = task and not task.over and self.step_of(task, what, text)
        if not step:
            line.go()
            return
        if task.line is not None or task.then is not None:
            raise Trouble(f"command {task.n} is at two places at once: {task.step} and {step}")
        if task.step == "enter" and task is not self.driven:
            # It was let in behind the back of the one that is working. Its own tick is still to come.
            task.line, task.then = line, step
            return
        task.line, task.step, task.arrived = line, step, False
        if task.kind == "ask" and not task.routed and step in ("write", "send", "say"):
            # It decides who may answer, from what it has in memory. Nothing shows that, and it takes its tick.
            task.routed, task.then, task.step = True, step, "route"

    def step_of(self, task, what, text):
        """The step that begins at this point, if one does."""
        service = task.program.kind in ("api", "gateway") and task.client is not None
        if what == "asked":
            task.asked = True
            return None  # its first step was to send it
        if what == "config":
            return None if task.step == "read-config" else "read-config"
        if what == "data":
            return "run-check" if task.kind == "evaluate" and not task.opened else None
        if what == "ledger":
            task.opened, task.asked_waiver, task.failed = True, False, False
            return "open"
        if what == "spawn":
            wanted = {"train": "train.sh", "read": " check-proof "}.get(task.kind)
            return "run-check" if wanted and wanted in text else None
        if what == "sends":
            if task.kind != "ask":
                return None
            task.sent = True
            return "send"
        if what == "failed":
            task.failed = True
            return None
        if what == "done":
            return "check-inputs" if LATEST.match(text) and not task.failed else None
        if what == "sql":
            return self.statement(task, text)
        if what == "says":
            if service:
                return "say" if text.startswith("HTTP/") else None
            return "say" if text and task.step != "say" and self.answers(task, text) else None
        return None

    def answers(self, task, text):
        if text.startswith(("error", "refused")):
            return True
        return not task.program.remark and (task.opened or task.kind not in ("evaluate", "train"))

    def statement(self, task, text):
        if text == "BEGIN IMMEDIATE":
            if task.kind == "ask":
                return "write"
            task.appends += 1
            # A training has two records. NeuralSurgeon's comes first, and the one that counts after it.
            return None if task.kind == "train" and task.appends == 1 else "append"
        for step, pattern in QUERIES:
            if pattern.match(text):
                break
        else:
            return None
        task.failed = False
        if step == "read-training" and task.kind == "rollback" and self.repaired and not task.asked_waiver:
            task.asked_waiver = True
            model = re.search(r"subject = 't/([^']*)'", text)[1]
            if self.had_a_training(task.what.get("alias", "x"), model):
                return "read-waiver"
        return step

    def had_a_training(self, alias, model):
        found = self.query(
            "SELECT 1 FROM records WHERE kind = 'deployment' AND subject = ? AND json_extract(detail, '$.model') = ?"
            " AND json_type(detail, '$.training') = 'object'",
            alias,
            model,
        )
        return bool(found)

    def write_is(self, task):
        """Which record a request is about to write: its decision, or its outcome. The gateway says it itself."""
        if not self.repaired or task.sent:
            return "write-outcome"
        if any(self.faults[i]["kind"] == "unreadable" for i in self.active):
            # It would read its evidence again to answer, and that waits for this very request.
            raise Trouble("while the ledger cannot be read, nobody says which record this is")
        body = {"model": task.what["model"], "messages": []}
        if task.what.get("task"):
            body["task"] = "t"
        self.auto = True
        try:
            client = self.connect(GATEWAY, "/v1/route", body, 0)
            client.go()
            self.until(lambda: client.over, "the gateway does not explain its choice")
        finally:
            self.auto = False
        status, _, answer = parse(client.answer)
        routed = status == 200 and json.loads(answer).get("selected")
        self.log("route", task.n, selected=routed or None)
        return "write-decision" if routed else "write-outcome"

    # ---------- one thing at a time ----------

    def pump(self, seconds):
        ready = self.selector.select(seconds)
        for key, _ in ready:
            key.data(key)
        return bool(ready)

    def until(self, done, why):
        end = time.monotonic() + PATIENCE
        while not done():
            self.pump(0.05)
            if time.monotonic() > end:
                raise Trouble(why)

    def quiet(self, program):
        """Whether no thread of this program does anything, for a while."""

        def state():
            seen = []
            for tid in sorted(os.listdir(f"/proc/{program.pid}/task")):
                with open(f"/proc/{program.pid}/task/{tid}/status") as f:
                    text = f.read()
                seen.append((tid, re.search(r"State:\s+(\S)", text)[1], re.findall(r"ctxt_switches:\s+(\d+)", text)))
            return seen

        before = state()
        for _ in range(3):
            if self.pump(0.01):
                return False
        after = state()
        return before == after and all(s == "S" for _, s, _ in after)

    def settles(self, task):
        """Lets the program of this task run until it is at its next step, or is over, or has to wait for another."""
        self.driven = task
        end = time.monotonic() + PATIENCE
        others = [t for t in self.tasks.values() if t is not task and not t.over and t.program is task.program]
        while not (task.line or task.over):
            busy = self.pump(0.002 if others else 0.05)
            if task.client is None:
                if task.program.over:
                    task.over = True
            elif task.program.over:
                raise Trouble(f"the {task.program.kind} ended by itself")
            if not busy and others and (task.asked or not task.client) and self.quiet(task.program) and not task.line:
                break
            if time.monotonic() > end:
                raise Trouble(f"command {task.n} says nothing after {task.step}")
        self.driven = None

    def start(self, kind, arguments, more):
        out = open(f"{self.folder}/{kind}-{len(self.programs)}.out", "w+b")
        env = {
            "PATH": os.environ["PATH"],
            "HOME": self.folder,
            "LD_PRELOAD": self.library,
            "FAULT_SCHEDULE": self.folder,
            "FAULT_SCHEDULE_PROGRAM": self.program,
            "INTELOS_API_TOKEN": TOKEN,
            **more,
        }
        popen = subprocess.Popen(
            [self.program, *arguments], cwd=self.workspace.root, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=out
        )
        program = Program(kind, popen, out)
        program.task = None
        self.programs[popen.pid] = program
        self.selector.register(program.pidfd, selectors.EVENT_READ, lambda _: self.ended(program))
        return program

    def ended(self, program):
        if not program.over:
            program.popen.wait()
            program.over = True
            self.selector.unregister(program.pidfd)
            os.close(program.pidfd)
            # What it said last may still be on its way.
            while any(line.pid == program.pid for line in self.lines) and self.pump(0.05):
                pass

    def plainly(self, *arguments):
        """A command that belongs to the harness and not to the scenario."""
        self.auto = True
        program = self.start("harness", arguments, self.workspace.env(0, None))
        self.until(lambda: program.over, f"{arguments} does not end")
        self.auto = False
        return program.popen.returncode, said(program)

    def query(self, text, *values):
        """A look at the ledger from outside."""
        c = sqlite3.connect(f"file:{self.workspace.ledger}?mode=ro", uri=True, timeout=10)
        try:
            c.row_factory = sqlite3.Row
            return [dict(r) for r in c.execute(text, values)]
        finally:
            c.close()

    def look(self, n):
        """Writes down the records that are new since the last look."""
        rows = self.query("SELECT * FROM records WHERE seq > ? ORDER BY seq", self.newest)
        for row in rows:
            self.newest = row["seq"]
            row["detail"] = json.loads(row["detail"])
            self.log("row", n, row=row)
            if row["kind"] == "deployment":
                self.recorded[n] = row["seq"]

    # ---------- the scenario ----------

    def later(self, tick, what, *more):
        self.order += 1
        heapq.heappush(self.queue, (tick, self.order, what, more))

    def run(self):
        """Runs the scenario. Raises Trouble if it could not."""
        try:
            self.plainly("init", self.workspace.root)
            self.workspace.write_config()
            self.log("files", models=self.scenario.models, max_age=self.scenario.max_age)
            self.log("files", data=1, sha256=self.workspace.write_data(1))
            if any(what.get("via") == "api" for _, _, what in self.scenario.commands):
                self.start_api()
            self.auto = False
            for i, f in enumerate(self.faults):
                if f["kind"] in ("unreadable", "unwritable", "clock"):
                    self.later(f["at"], self.fault, i)
                    if f.get("until"):
                        self.later(f["until"], self.fault_over, i)
            for n, (at, kind, what) in enumerate(self.scenario.commands, 1):
                self.later(at, self.begins, n, kind, what)
            while self.queue and self.queue[0][0] <= self.scenario.horizon:
                self.tick, _, what, more = heapq.heappop(self.queue)
                self.clock()
                what(*more)
            self.end()
        except (Trouble, OSError, sqlite3.Error, ValueError, KeyError, TypeError) as e:
            self.log("trouble", why=f"{type(e).__name__}: {e}")
        finally:
            self.close()
        return f"{self.folder}/log.jsonl"

    def start_api(self):
        before, self.auto = self.auto, True
        self.api = self.start("api", ["api", "--listen", f"{self.address}:{API}"], self.workspace.env(0, None))
        self.until(lambda: self.api.over or "writes" in said(self.api), "the control API does not start")
        while not self.quiet(self.api):
            pass
        self.auto = before
        if self.api.over:
            raise Trouble("the control API does not start: " + said(self.api))

    def fault(self, i):
        f = self.faults[i]
        self.struck.add(i)
        self.log("fault", fault=i + 1, kind=f["kind"])
        if f["kind"] == "clock":
            self.ahead += f["by"]
            self.clock()
        else:
            self.active.add(i)
            self.disk()

    def fault_over(self, i):
        self.active.discard(i)
        self.log("fault", fault=i + 1, kind="over")
        self.disk()

    def disk(self):
        kinds = {self.faults[i]["kind"] for i in self.active}
        self.shared[16:32] = struct.pack("<qq", "unreadable" in kinds, "unwritable" in kinds)

    def begins(self, n, kind, what):
        if kind in CHANGES:
            self.log("begins", n, kind=kind)
            self.log("files", n, **self.workspace.change(n, kind, what))
            return
        task = self.tasks[n] = Task(n, kind, what)
        self.log("begins", n, kind=kind)
        if kind == "ask" or what.get("via") == "api":
            task.client = self.request(n, kind, what)
            if task.client is None:
                task.step = "say"  # nobody is there
                self.later(self.tick + 1, self.work, task)
                return
            task.program = self.gateway if kind == "ask" else self.api
            # The connection is there, and the request goes out when this step has its tick. So no thread of the service
            # has to be held for it, which could be the one that looks for new requests.
            task.step, task.line = "look" if kind == "ask" else "enter", task.client
            self.next(task)
            return
        else:
            undo = self.recorded.get(what.get("saw"), 0)
            arguments = self.workspace.arguments(n, kind, what, undo)
            task.program = self.start(kind, arguments, self.workspace.env(n, what))
            task.program.task = task
        self.settles(task)
        self.next(task)

    def request(self, n, kind, what):
        if kind == "ask":
            body = {"model": what["model"], "messages": [{"role": "user", "content": f"request {n}"}]}
            return self.connect(GATEWAY, "/v1/chat/completions", body, n, task=what.get("task"))
        alias = what.get("alias", "x")
        if kind == "deploy":
            return self.connect(API, "/api/v1/deployments", {"alias": alias, "model": what["model"], "task": "t"}, n)
        named = {"undo": self.recorded.get(what.get("saw"), 0)} if what.get("names") and self.repaired else {}
        return self.connect(API, f"/api/v1/deployments/{alias}/rollback", named, n)

    def connect(self, port, path, body, n, task=False):
        sock = socket.socket()
        try:
            sock.connect((self.address, port))
        except ConnectionRefusedError:
            sock.close()
            return None
        body = json.dumps(body).encode()
        head = f"POST {path} HTTP/1.1\r\nhost: {self.address}\r\nconnection: close\r\n"
        head += f"authorization: Bearer {TOKEN}\r\ncontent-type: application/json\r\ncontent-length: {len(body)}\r\n"
        head += "x-intelos-task: t\r\n" if task else ""
        client = Client(sock, n)
        client.request = head.encode() + b"\r\n" + body

        def reads(_):
            try:
                more = sock.recv(65536)
            except OSError:
                more = b""
            client.answer += more
            if not more:
                client.over = True
                self.selector.unregister(sock)
                sock.close()

        self.selector.register(sock, selectors.EVENT_READ, reads)
        return client

    def next(self, task):
        """The task is at a step, or its program has ended without a word, or it waits for another one."""
        if task.over and task.step != "say":
            task.step, task.arrived = "say", False
        self.later(self.tick + 1, self.work, task)

    def work(self, task):
        """The tick of a step has come."""
        if task.step == "killed":
            return
        if not task.arrived:
            task.arrived = True
            if task.step == "write":
                if any(f.get("command") == task.n and f.get("before", "").startswith("write-") for f in self.faults):
                    task.step = self.write_is(task)
            number = task.reached.get(task.step, 0)
            task.reached[task.step] = number + 1
            for i, f in enumerate(self.faults):
                place = (f.get("command"), f.get("before"), f.get("number"))
                if i not in self.struck and place == (task.n, task.step, number) and f["at"] <= self.tick:
                    self.struck.add(i)
                    self.log("fault", task.n, fault=i + 1, kind=f["kind"], step=task.step, number=number)
                    if f["kind"] == "pause":
                        self.later(self.tick + f["ticks"], self.work, task)
                    else:
                        self.kill(task)
                    return
        before = self.let_in
        if task.step == "enter" and task.then and before and before.step == "say" and not before.over:
            # The one right before it is done but has not answered yet. Whether this one is let in by now or a moment later
            # is up to the threads of the control API; its turn comes after that answer. An older answer that is still
            # held up has nothing to do with it.
            self.log("goes", task.n, step=task.step)
            self.later(self.tick + 1, self.work, task)
            return
        self.small += 1000  # no two records are of the same moment
        self.clock()
        self.log("goes", task.n, step=task.step)
        if task.then:
            if task.step == "enter":
                self.let_in = task
            task.step, task.then, task.arrived = task.then, None, False
            self.later(self.tick + 1, self.work, task)
            return
        if task.step == "say":
            self.says(task)
            self.look(task.n)
            return
        line, task.line, entering = task.line, None, task.step == "enter"
        if line:
            if entering:
                self.waiting.append(task)
            line.go()
            self.settles(task)
            if entering and task.line:
                self.let_in = task
        self.look(task.n)
        if task.line or task.over:
            self.next(task)
        elif task.step == "enter":
            self.later(self.tick + 1, self.work, task)  # another one is being worked on
        else:
            raise Trouble(f"command {task.n} waits for another one in the {task.program.kind} after {task.step}")

    def says(self, task):
        line, task.line = task.line, None
        if task.client is None and task.program is None:
            self.log("answer", task.n, nobody=True)
        elif task.client:
            self.driven = task
            line.go()
            self.until(lambda: task.client.over, f"command {task.n} gets no answer")
            self.driven = None
            status, head, body = parse(task.client.answer)
            self.log("answer", task.n, http=status, model=head.get("x-intelos-model"), body=body)
            first = self.waiting[0] if task.program is self.api and self.waiting else None
            while first and not first.line and not self.quiet(self.api):
                pass
        elif task.kind == "serve" and not task.program.over:
            if line:
                line.go()
            up = lambda: task.program.over or re.search(r"deployment\(s\)\)\n", said(task.program))
            self.until(up, "the gateway does not start")
            if task.program.over:
                self.log("answer", task.n, exit=task.program.popen.returncode, text=said(task.program))
            else:
                self.log("answer", task.n, serves=True, text=said(task.program))
                self.gateway, task.program.kind = task.program, "gateway"
                while not self.quiet(task.program):
                    pass
        else:
            if line:
                line.go()
            self.until(lambda: task.program.over, f"command {task.n} does not end")
            self.log("answer", task.n, exit=task.program.popen.returncode, text=said(task.program))
        task.over = True

    def kill(self, task):
        """SIGKILL. With a service die all commands that it works on."""
        program = task.program
        if program is None:
            raise Trouble(f"there is no program to kill for command {task.n}")
        if task.step in ("append", "write-decision", "write-outcome"):
            # Up to where it asks the kernel for the lock to write. It does not get it, and the log shows the place.
            self.driven, self.writes = task, program.pid
            task.line.go()
            self.until(lambda: self.about_to_write or program.over, "a program does not write")
            self.driven = self.writes = self.about_to_write = None
        dead = [t for t in self.tasks.values() if t.program is program and not t.over]
        program.popen.send_signal(signal.SIGKILL)
        self.until(lambda: program.over, "a killed program lives on")
        for t in dead:
            t.over, t.step, t.line, t.then = True, "killed", None, None
            self.look(t.n)
        self.log("killed", task.n, commands=[t.n for t in dead], gateway=program is self.gateway)
        if program is self.gateway:
            self.gateway = None
        if program is self.api:
            self.waiting.clear()
            self.start_api()

    def end(self):
        """After the last tick: what is in the ledger now, and does the program itself find it in order?"""
        self.tick = self.scenario.horizon
        self.stop()
        self.shared[16:32] = bytes(16)
        code, text = self.plainly("verify")
        rows = self.query("SELECT seq, prev_hash, hash FROM records ORDER BY seq")
        self.log("end", verify=code, text=text, rows=[[r["seq"], r["prev_hash"], r["hash"]] for r in rows])

    def stop(self):
        for program in self.programs.values():
            if not program.over:
                program.popen.kill()
                program.popen.wait()
                self.ended(program)

    def close(self):
        try:
            self.stop()
        finally:
            self.selector.close()
            for line in self.lines:
                line.sock.close()
            for s in (self.points, self.models):
                s.close()
            for program in self.programs.values():
                program.out.close()
            self.shared.close()
            self.shared_file.close()
            self.log_file.close()


def said(program):
    size = os.fstat(program.out.fileno()).st_size
    return os.pread(program.out.fileno(), size, 0).decode("utf-8", "replace")


def parse(answer):
    """Status, headers and body of an HTTP answer."""
    if b"\r\n\r\n" not in answer:
        raise Trouble(f"this is no answer: {answer[:80]!r}")
    head, body = answer.split(b"\r\n\r\n", 1)
    first, *rest = head.decode().split("\r\n")
    headers = dict(h.lower().split(": ", 1) for h in rest)
    return int(first.split()[1]), headers, body.decode("utf-8", "replace")
