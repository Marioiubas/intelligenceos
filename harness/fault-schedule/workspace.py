"""The files of one run: the workspace, the data, the projects, and what the stand-in for the model server answers.

All of it follows from the scenario's commands. Nothing here knows of a fault."""
import hashlib
import json
import os
import re
import subprocess

GATEWAY, API, MODELS = 8787, 8788, 8789
TOKEN = "harness-token-of-no-value"
ITEMS, PART = 30, 12
# The commits at which a rollback may name a deployment.
NEWER = ("f9a021b",)
HERE = os.path.dirname(os.path.abspath(__file__))
SIMULATION = os.path.join(HERE, "../../contracts/chronos/simulation-evidence/1/fixtures/valid")
SIMULATION += "/computemesh-partition-scenario-envelope.json"
RAFT = "simulation:computemesh-1.2.1/computemesh-partition"  # what this envelope is about
TRAIN = """mkdir -p "$INTELOS_OUT/run"
printf %s "$WEIGHTS" > "$INTELOS_OUT/w"
echo "$META" > "$INTELOS_OUT/run/meta.json"
echo "$FINDINGS" > "$INTELOS_OUT/run/findings.json"
echo "{\\"weights\\":\\"$INTELOS_OUT/w\\",\\"neuralsurgeon_run\\":\\"$INTELOS_OUT/run\\"}" > "$INTELOS_OUT/manifest.json"
exit "$CODE"
"""
WARNING = [{"severity": "warning", "title": "loss spike", "detector": "spike", "id": "1"}]


def sha256(text):
    return hashlib.sha256(text.encode()).hexdigest()


class Workspace:
    def __init__(self, folder, address, commands, models, max_age, newer):
        self.folder, self.address, self.commands, self.newer = folder, address, commands, newer
        self.root = f"{folder}/workspace"
        self.ledger = f"{self.root}/.intelos/ledger.db"
        self.models, self.max_age = models, max_age
        os.makedirs(self.root)
        self.write(f"{self.root}/other.jsonl", '{"id": "o1", "input": "another item", "expected": "1"}\n')
        self.write(f"{self.root}/train.sh", TRAIN)
        # It stands for `codeproof check-proof`, whose exit status says whether the report still holds.
        self.write(f"{folder}/codeproof", '#!/bin/sh\nexit "$CHECK"\n')
        os.chmod(f"{folder}/codeproof", 0o755)
        # The later of two evaluations is always a little better, so that a promotion can tell them apart.
        evaluations = [n for n, c in enumerate(commands, 1) if c[1] == "evaluate"]
        if len(evaluations) > PART:
            raise ValueError("there are more evaluations than the stand-in can tell apart")
        self.right = {}
        for i, n in enumerate(evaluations):
            result, limit = commands[n - 1][2]["result"], self.items(n)
            best = ITEMS - (len(evaluations) - 1 - i)
            self.right[n] = {"pass": best, "fail": 0, "inconclusive": round(0.3 * limit)}[result]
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
        return where, commits

    def write_config(self):
        text = f'[posture]\nmax_age = "{self.max_age * 100}ms"\n' if self.max_age else ""
        # With `auto` the fastest model answers. Here all are equally fast, so it is the first one in this file.
        text += '[policy]\nprefer = "latency"\n'
        text += f'[gateway]\nlisten = "{self.address}:{GATEWAY}"\n'
        text += f'[[providers]]\nname = "here"\nbase_url = "http://{self.address}:{MODELS}/v1"\n'
        text += 'location = "owned"\napi_key_env = "MODEL_KEY"\n'
        for m in self.models:
            text += f'[[models]]\nname = "{m["name"]}"\nprovider = "here"\nupstream = "up-{m["name"]}"\n'
            text += f'sha256 = "{sha256(m["weights"])}"\n' if m.get("weights") else ""
            text += f'base = "{m["base"]}"\n' if m.get("base") else ""
        text += '[[tasks]]\nname = "t"\ndataset = "data.jsonl"\nmetric = "exact_match"\n'
        text += "min_score = 0.3\nmin_samples = 5\n"
        self.write(f"{self.root}/intelos.toml", text)

    def write_data(self, version):
        text = "".join(
            json.dumps({"id": f"i{k}", "input": f"version {version} item {k}", "expected": str(k)}) + "\n"
            for k in range(1, ITEMS + 1)
        )
        self.write(f"{self.root}/data.jsonl", text)
        return sha256(text)

    def change(self, kind, what):
        if kind == "edit":
            self.models, self.max_age = what["models"], what.get("max_age")
            self.write_config()
            return {"models": self.models, "max_age": self.max_age}
        if kind == "data":
            return {"data": what["version"], "sha256": self.write_data(what["version"])}
        where, commits = self.projects[what["name"]]
        commit, readable = commits[what["commit"] - 1], what.get("readable", True)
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
        if what and "report" in what:
            env["CHECK"] = "1" if what["result"] == "inconclusive" else "0"
        if what and "weights" in what and "source" not in what:
            # A run that fails has a warning as well: who waives that has not waived the failure.
            warned = what["result"] in ("warned", "fail")
            meta = {"format_version": 1, "name": f"run-{n}", "created": "2026-12-08T10:00:00", "steps": 1}
            env |= {
                "WEIGHTS": what["weights"],
                "META": json.dumps(meta | {"status": "ok", "error": None}),
                "FINDINGS": json.dumps(WARNING if warned else []),
                "CODE": "1" if what["result"] == "fail" else "0",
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
                "schema_version": "0.8.0",
                "verdict": "fail" if what["result"] == "fail" else "pass",
                "proof_hash": what["report"],
                "project_name": what["subject"],
                "requirements": [],
                "root_path": root,
                "git_commit": commits[what["commit"] - 1],
            }
            self.write(f"{where}/.codeproof/report.json", json.dumps(report))
            return ["ingest", "codeproof", f"report-{n}"]
        if kind == "envelope":
            self.write(f"{self.root}/envelope-{n}.json", json.dumps(self.envelope(what)))
            return ["ingest", "envelope", f"envelope-{n}.json"]
        if kind == "deploy":
            return ["deploy", alias, "--model", what["model"], "--task", "t", *waive]
        if kind == "rollback":
            return ["rollback", alias, *(["--undo", str(undo)] if what.get("names") and self.newer else [])]
        if kind == "promote":
            # How sure it has to be. With so little data nothing is, and nothing has to be.
            alpha = "0.000000001" if what.get("better") is False else "0.9"
            return ["promote", alias, "--candidate", what["model"], "--task", "t", "--alpha", alpha, *waive]
        if kind == "gate":
            named = [r.replace("simulation:raft", RAFT) for r in what.get("requires", [])]
            return ["gate", *(a for r in named for a in ("-r", r))]
        return ["serve"]

    def envelope(self, what):
        if what.get("simulation") == "valid":
            with open(SIMULATION) as f:
                envelope = json.load(f)
            envelope["detail"]["bundle"]["manifest_sha256"] = sha256(what["id"])
            if what["result"] != "pass":
                raise ValueError("the simulation that is at hand passed")
            return envelope
        detail = {"id": what["id"]}
        if what.get("part"):
            detail |= {"result": {"n": PART}, "dataset": {"n": ITEMS}}
        if what.get("weights"):
            detail["model"] = {"sha256": sha256(what["weights"])}
        binding = what.get("binding", "nothing")
        if binding == "commit":
            where, commits = self.projects[what["subject"]]
            detail["binds"] = {"git": {"repo": where, "commit": commits[0]}}
        elif binding == "wrong":
            detail["binds"] = {"git": {"repo": self.folder}}
        elif binding != "nothing":
            raise ValueError(f"binding {binding}")
        of_a_model = "model" in what
        return {
            "source": what["source"],
            "subject": f"t/{what['model']}" if of_a_model else what["subject"].replace("simulation:raft", RAFT),
            "kind": "model_evaluation" if of_a_model else "check",
            "status": what["result"],
            "title": "evidence of another tool",
            "detail": detail,
        }
