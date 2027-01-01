"""The files of one run: the workspace, the data, the projects, and what the stand-in for the model server answers.

All of it follows from the scenario's commands. Nothing here knows of a fault."""
import hashlib
import json
import os
import re
import subprocess

from scenario import promoted

GATEWAY, API, MODELS = 8787, 8788, 8789
TOKEN = "harness-token-of-no-value"
ITEMS, PART = 30, 12
# The commits at which a rollback may name a deployment.
NEWER = ("f9a021b",)
SPEC = "chronos.simulation-evidence/1"
# Examples of its contract in the pinned commit, where build.sh takes them from.
SIMULATIONS = {"pass": "prevote-lossy", "fail": "power-later-torn"}
MANY = 51  # more findings than the program keeps of a training run
TRAIN = """mkdir -p "$INTELOS_OUT/run"
"$KEEP" && printf %s "$WEIGHTS" > "$INTELOS_OUT/w"
echo "$META" > "$INTELOS_OUT/run/meta.json"
echo "$FINDINGS" > "$INTELOS_OUT/run/findings.json"
echo "{\\"weights\\":\\"$INTELOS_OUT/w\\",\\"neuralsurgeon_run\\":\\"$INTELOS_OUT/run\\"}" > "$INTELOS_OUT/manifest.json"
exit "$CODE"
"""
WARNING = {"severity": "warning", "title": "loss spike", "detector": "spike", "id": "1"}


def sha256(text):
    return hashlib.sha256(text.encode()).hexdigest()


def full(subject):
    """What a subject or a requirement is called in the workspace: a simulation is of a model and has a name."""
    return subject + "/run" if "simulation:" in subject else subject


class Workspace:
    def __init__(self, folder, address, commands, ways, models, max_age, newer, build):
        self.folder, self.address, self.commands, self.newer, self.build = folder, address, commands, newer, build
        self.ways = ways
        self.root = f"{folder}/workspace"
        self.ledger = f"{self.root}/.intelos/ledger.db"
        self.models, self.max_age, self.changed = models, max_age, None
        os.makedirs(self.root)
        self.write(f"{self.root}/other.jsonl", '{"id": "o1", "input": "another item", "expected": "1"}\n')
        self.write(f"{self.root}/train.sh", TRAIN)
        # It stands for `codeproof check-proof`, whose exit status says whether the report still holds.
        self.write(f"{folder}/codeproof", '#!/bin/sh\nexit "$CHECK"\n')
        os.chmod(f"{folder}/codeproof", 0o755)
        # A promotion counts who is right more often. So no two evaluations are equally good: those of the model that a
        # scenario calls better are better than all others, and of the rest the later one.
        better = promoted(commands)
        evaluations = [n for n, c in enumerate(commands, 1) if c[1] in ("evaluate", "envelope") and "model" in c[2]]
        evaluations.sort(key=lambda n: (commands[n - 1][2]["model"] in better, n))
        self.right = {}
        for i, n in enumerate(evaluations):
            result, limit = commands[n - 1][2]["result"], self.items(n)
            best = ITEMS - (len(evaluations) - 1 - i)
            self.right[n] = {"pass": best, "fail": 0, "inconclusive": round(0.3 * limit)}[result]
            if self.ways.get(n) == "too-few-items":
                self.right[n] = best
        self.projects = {}
        about = {}
        for _, kind, what in commands:
            if kind == "read":
                about.setdefault(what["subject"], []).append(what["commit"])
            elif kind == "project":
                about.setdefault(what["name"], []).append(what["commit"])
            elif what.get("binding") == "commit":
                about.setdefault(what.get("subject"), []).append(1)
        for name, commits in about.items():
            self.projects[name] = self.project(f"{folder}/project-{len(self.projects)}", max(commits))

    def items(self, n):
        return PART if self.commands[n - 1][2].get("part") else ITEMS

    @staticmethod
    def write(path, text):
        """All at once: a program reads the old file or the new one."""
        with open(path + ".new", "w") as f:
            f.write(text)
        os.rename(path + ".new", path)

    def git(self, where, *arguments, **more):
        env = {"PATH": os.environ["PATH"], "HOME": self.folder, **more}
        done = subprocess.run(["git", "-C", where, *arguments], env=env, capture_output=True, text=True, check=True)
        return done.stdout.strip()

    def project(self, where, count):
        os.makedirs(where)
        self.git(where, "init", "-q")
        commits = []
        for i in range(1, count + 1):
            when = f"2026-01-01T00:00:{i:02}Z"
            self.git(where, "-c", "user.name=harness", "-c", "user.email=harness@example.invalid", "commit", "-q",
                     "--allow-empty", "-m", str(i), GIT_AUTHOR_DATE=when, GIT_COMMITTER_DATE=when)  # fmt: skip
            commits.append(self.git(where, "rev-parse", "HEAD"))
        self.git(where, "checkout", "-q", "--detach", commits[0])
        self.write(f"{where}/only-in-the-first", "here")
        return where, commits

    def write_config(self):
        text = f'[posture]\nmax_age = "{self.max_age * 100}ms"\n' if self.max_age else ""
        # With `auto` the fastest model answers. Here all are equally fast, so it is the first one in this file.
        text += '[policy]\nprefer = "latency"\n'
        text += 'default_class = "restricted"\n' if self.changed == "in-the-policy" else ""
        port = GATEWAY + 10 * (self.changed == "in-the-gateway")
        text += f'[gateway]\nlisten = "{self.address}:{port}"\n'
        text += f'[[providers]]\nname = "here"\nbase_url = "http://{self.address}:{MODELS}/v1"\n'
        text += 'location = "owned"\napi_key_env = "MODEL_KEY"\n'
        text += 'timeout = "77s"\n' if self.changed == "in-the-providers" else ""
        for m in self.models:
            text += f'[[models]]\nname = "{m["name"]}"\nprovider = "here"\nupstream = "up-{m["name"]}"\n'
            text += f'sha256 = "{sha256(m["weights"])}"\n' if m.get("weights") else ""
            text += f'base = "{m["base"]}"\n' if m.get("base") else ""
        text += '[[tasks]]\nname = "t"\ndataset = "data.jsonl"\nmetric = "exact_match"\n'
        few = "too-few-items" in self.ways.values()
        text += f"min_score = 0.3\nmin_samples = {ITEMS + 1 if few else 5}\n"
        text += "max_tokens = 77\n" if self.changed == "in-the-tasks" else ""
        self.write(f"{self.root}/intelos.toml", text)

    def write_data(self, version):
        text = "".join(
            json.dumps({"id": f"i{k}", "input": f"version {version} item {k}", "expected": str(k)}) + "\n"
            for k in range(1, ITEMS + 1)
        )
        self.write(f"{self.root}/data.jsonl", text)
        return sha256(text)

    def change(self, n, kind, what):
        if kind == "edit":
            self.changed = self.ways.get(n)
            if not self.changed:
                self.models, self.max_age = what["models"], what.get("max_age")
            self.write_config()
            return {"models": what["models"], "max_age": self.max_age}
        if kind == "data":
            return {"data": what["version"], "sha256": self.write_data(what["version"])}
        where, commits = self.projects[what["name"]]
        commit, readable = commits[what["commit"] - 1], what.get("readable", True)
        if what["commit"] == 1:
            self.write(f"{where}/only-in-the-first", "here")
        elif os.path.exists(f"{where}/only-in-the-first"):
            os.remove(f"{where}/only-in-the-first")
        self.write(f"{where}/.git/HEAD", commit + "\n" if readable else "ref: refs/heads/none\n")
        return {"project": what["name"], "commit": commit, "readable": readable}

    def answer(self, request, key):
        """What the model says, and the number of the request that a command sent through the gateway."""
        text = request["messages"][-1]["content"]
        if m := re.fullmatch(r"request (\d+)", text):
            return "an answer", int(m[1])
        k = int(re.fullmatch(r"version \d+ item (\d+)", text)[1])
        return (str(k) if k <= self.right[int(key.removeprefix("command-"))] else "no"), None

    def env(self, n, what):
        env = {"MODEL_KEY": f"command-{n}", "INTELOS_CODEPROOF": f"{self.folder}/codeproof", "CHECK": "0"}
        way = self.ways.get(n)
        if what and "report" in what:
            env["CHECK"] = "1" if what["result"] == "inconclusive" and not way else "0"
        if what and "weights" in what and "source" not in what:
            # A run that fails has a warning as well: who waives that has not waived the failure.
            findings = {
                None: [WARNING] if what["result"] in ("warned", "fail") else [],
                "another-warning": [WARNING, WARNING | {"detector": "drift", "id": "2"}],
                "an-error": [WARNING, WARNING | {"severity": "error", "id": "2"}],
                "a-critical-one": [WARNING, WARNING | {"severity": "critical", "id": "2"}],
                "too-many-findings": [WARNING | {"id": str(i)} for i in range(MANY)],
                "only-its-exit-status": [],
                "no-weights": [WARNING],
            }[way]
            meta = {"format_version": 1, "name": f"run-{n}", "created": "2026-12-08T10:00:00", "steps": 1}
            env |= {
                "WEIGHTS": what["weights"],
                "META": json.dumps(meta | {"status": "ok", "error": None}),
                "FINDINGS": json.dumps(findings),
                "CODE": "1" if what["result"] == "fail" and way in (None, "only-its-exit-status") else "0",
                "KEEP": "false" if way == "no-weights" else "true",
            }
        return env

    def arguments(self, n, kind, what, undo):
        """The command line. `undo` is the number of the deployment that a rollback names."""
        alias = what.get("alias", "x")
        waive = ["--waive", "spike", "--reason", "known", "--waived-by", "h"] if what.get("waive") else []
        if kind == "approve":
            return ["policy", "approve", "--by", "h"]
        if kind == "evaluate":
            part = ["--limit", str(PART)] if what.get("part") else []
            return ["eval", "--task", "t", "--model", what["model"], *part]
        if kind == "train":
            base = next(m["base"] for m in self.models if m["name"] == what["model"])
            names = ["--task", "t", "--base", base, "--as", what["model"]]
            return ["train", *names, "--data", "other.jsonl", "--", "sh", "train.sh"]
        if kind == "read":
            where = f"{self.root}/report-{n}"
            os.makedirs(f"{where}/.codeproof")
            root, commits = self.projects[what["subject"]]
            report = {
                "schema_version": "99.0.0" if self.ways.get(n) == "unknown-schema" else "0.8.0",
                "verdict": "fail" if what["result"] == "fail" else "pass",
                "proof_hash": what["report"],
                "project_name": what["subject"],
                "requirements": [],
                "root_path": root,
                "git_commit": commits[what["commit"] - 1],
            }
            self.write(f"{where}/.codeproof/report.json", json.dumps(report))
            unchecked = ["--no-check-proof"] if self.ways.get(n) == "nobody-checked" else []
            return ["ingest", "codeproof", f"report-{n}", *unchecked]
        if kind == "envelope":
            self.write(f"{self.root}/envelope-{n}.json", json.dumps(self.envelope(n, what)))
            return ["ingest", "envelope", f"envelope-{n}.json"]
        if kind == "deploy":
            return ["deploy", alias, "--model", what["model"], "--task", "t", *waive]
        if kind == "rollback":
            return ["rollback", alias, *(["--undo", str(undo)] if what.get("names") and self.newer else [])]
        if kind == "promote":
            # How sure it has to be. With so little data nothing is, not even all against nothing; and nothing has to be.
            alpha = "0.000000000001" if what.get("better") is False else "0.9"
            return ["promote", alias, "--candidate", what["model"], "--task", "t", "--alpha", alpha, *waive]
        if kind == "gate":
            return ["gate", *(a for r in what.get("requires", []) for a in ("-r", full(r)))]
        return ["serve"]

    def envelope(self, n, what):
        of_a_model, claim = "model" in what, what.get("simulation", "no")
        if claim == "valid":
            envelope = self.simulation(what)
        else:
            envelope = {
                "source": what["source"],
                "subject": f"t/{what['model']}" if of_a_model else full(what["subject"]),
                "kind": "model_evaluation" if of_a_model else "check",
                "status": what["result"],
                "title": "evidence of another tool",
                "detail": {"id": what["id"]},
            }
            if claim == "false" and what["source"] != "chronos" and "simulation:" not in what.get("subject", ""):
                # Nothing else says that it claims to be one.
                unknown = self.ways.get(n) == "a-contract-that-nobody-knows"
                envelope["detail"]["spec"] = "chronos.something-new/1" if unknown else SPEC
        detail = envelope["detail"]
        if of_a_model and claim != "valid":
            # For a promotion, which reads nothing else of it.
            detail["result"] = {"failed_ids": [f"i{k}" for k in range(self.right[n] + 1, ITEMS + 1)]}
        if what.get("part"):
            detail["result"]["n"], detail["dataset"] = PART, {"n": ITEMS}
        if what.get("weights"):
            detail["model"] = {"sha256": sha256(what["weights"])}
        binding = what.get("binding", "nothing")
        if self.ways.get(n) == "a-file-of-it":
            detail["binds"] = {"files": {f"{self.projects[what['subject']][0]}/only-in-the-first": sha256("here")}}
        elif binding == "commit":
            where, commits = self.projects[what["subject"]]
            detail["binds"] = {"git": {"repo": where, "commit": commits[0]}}
        elif binding == "wrong":
            detail["binds"] = {
                None: {"git": {"repo": self.folder}},
                "no-object": "a text",
                "files-that-are-none": {"files": ["a text"]},
                "a-digest-that-is-none": {"files": {f"{self.root}/other.jsonl": 1}},
            }[self.ways.get(n)]
        return envelope

    def simulation(self, what):
        """An envelope that satisfies the contract, made from an example of it."""
        result = what["result"]
        with open(f"{self.build}/simulations/{SIMULATIONS.get(result, SIMULATIONS['pass'])}.json") as f:
            envelope = json.load(f)
        model, name = full(what["subject"]).removeprefix("simulation:").split("/")
        detail = envelope["detail"]
        was, called = detail["model"], detail["scenario"]["name"]
        envelope["subject"] = f"simulation:{model}/{name}"
        envelope["title"] = envelope["title"].replace(f" of {was} · {called} · ", f" of {model} · {name} · ")
        envelope["status"] = result
        detail["model"], detail["scenario"]["name"] = model, name
        manifest = f"{name}-scenario-evidence.json"
        detail["bundle"] |= {"manifest": manifest, "verify": f"chronos verify-evidence {manifest}"}
        detail["bundle"]["manifest_sha256"] = sha256(what["id"])
        if result == "inconclusive":  # what was not built from a clean checkout proves nothing
            detail["build"]["tree"] = "dirty"
            envelope["title"] = envelope["title"].replace("Chronos PASS", "Chronos INCONCLUSIVE")
        return envelope
