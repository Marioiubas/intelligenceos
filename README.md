# Intelligence OS

> **Brand note (2026-12-14).** The commercial name is **Noetform**; this repository is the engineering control plane behind **Noetform Studio**. Repository, binary (`intelos`), schema, API and deployment names are unchanged on purpose. Trademark and domain clearance are pending. Portfolio-wide context for agents and collaborators: [context2.md](context2.md).

**Infrastructure for companies to own their AI: run open models on hardware you control, prove they are good enough, and enforce where your data goes.**

Intelligence OS (`intelos`) is the control plane over four open engines: ComputeMesh (compute), NeuralSurgeon (personalization), CodeProof (verification) and AegisQ (security). It adds:

- **A model registry with pinned weights.** Each model has a provider, a location (`owned`, `confidential` or `external`), a license and a sha256.
- **Task evaluations with confidence intervals.** A model passes a task only if the lower bound of its score clears the bar on enough samples.
- **A policy-enforcing, OpenAI-compatible gateway.** The data class decides where a request may run, and passing evidence decides which model may serve a task. When nothing qualifies, the request is refused.
- **Evidence-gated deployments,** and usage reports showing how much traffic ran on owned hardware.
- **One tamper-evident ledger** for all of it, plus CodeProof, NeuralSurgeon and ComputeMesh verdicts. `intelos verify` detects any record that was edited, removed or reordered.
- **One posture and one gate.** `intelos gate` exits 0 / 1 / 3 for CI. Simulation evidence (Chronos) has its own verdict beside the operational one and never decides it ([docs/POSTURE_GROUPS.md](docs/POSTURE_GROUPS.md)).
- **One MCP server for agents.** It is read-only by default.

> **Honest scope.** Intelligence OS records and combines evidence; it produces some (evaluations) and reads the rest from the engines. A pass means "cleared the bar on this dataset at this confidence", nothing more. Missing, stale or unverifiable evidence is `inconclusive`, never `pass`. The gateway enforces policy on the traffic that goes through it; it is not a firewall ([docs/THREAT_MODEL.md](docs/THREAT_MODEL.md)).

Further reading:
- [docs/VISION.md](docs/VISION.md): product and business model
- [docs/ROADMAP.md](docs/ROADMAP.md): what is built and what each engine still needs
- [examples/order-extraction](examples/order-extraction): a real run on a local open model

## Install

```bash
cargo install --locked --git https://github.com/Marioiubas/intelligenceos
```

This installs a single binary, `intelos`. To use each adapter, install the corresponding tool: [CodeProof](https://github.com/Marioiubas/codeproof), [NeuralSurgeon](https://github.com/Marioiubas/NeuralSurgeon) or [ComputeMesh](https://github.com/Marioiubas/computemesh).

## Thirty seconds

```bash
intelos init

# CodeProof: verify the project, then record the report (check-proof runs first)
codeproof verify ./service --sign-key keys/codeproof-ed25519.pem
intelos ingest codeproof ./service --verify-key keys/codeproof-ed25519.pub.pem

# NeuralSurgeon: check a training script, then record the run(s)
neuralsurgeon check train.py --steps 200
intelos ingest neuralsurgeon runs/

# ComputeMesh: run a job through intelos to record its outcome
intelos mesh --subject sweep -- submit -r 1:300 --wait -- python sim.py --seed {i}

intelos status
intelos gate -r codeproof/service -r neuralsurgeon -r computemesh/sweep
```

A real session, unedited except that one progress-bar line was removed and the workspace path was shortened to `/work`. It covers CodeProof on its `demo-auth` fixture, NeuralSurgeon on its `buggy_train.py` example and then on the fixed script, and an 8-task job on a local coordinator and worker where task 5 fails. The project is then changed after it was verified.

```text
$ intelos init
Intelligence OS workspace at /work
  ledger: /work/.intelos/ledger.db
  config: /work/intelos.toml (created)

Next: intelos ingest codeproof <project>  ·  intelos status

$ codeproof verify ./service --sign-key keys/codeproof-ed25519.pem   # (output omitted)
$ intelos ingest codeproof ./service --verify-key keys/codeproof-ed25519.pub.pem
recorded #1: CodeProof FAIL · demo-auth · 2/5 requirements verified · 6 findings · score 5

$ neuralsurgeon check buggy_train.py --steps 100 --run mlp-classifier   # (output omitted)
$ neuralsurgeon check fixed_train.py --steps 100 --run mlp-classifier   # (output omitted)
$ intelos ingest neuralsurgeon runs/
recorded #2: NeuralSurgeon FAIL · mlp-classifier · 100 steps · 1 finding(s) at or above warning · e.g. Optimizer steps run while the model is in eval mode
recorded #3: NeuralSurgeon PASS · mlp-classifier · 100 steps · no findings at or above the threshold

$ intelos mesh --subject sweep -- submit -r 1:8 --wait -- 'python3 -c "import sys; sys.exit({i} == 5)"'
submitted job 1 (8 tasks)

[##############################] 7/8 done, 0 running, 1 failed, 68ms   
job 1 "python3 -c "import sys; sys.exit({i} == ": 7 succeeded, 1 failed, 0 running, 0 pending of 8 (finished in 68ms)
  inspect failures: cmesh job 1 --failed --output
intelos: recorded #4: ComputeMesh FAIL · sweep (job 1, 8 tasks) · a task failed or the job was cancelled

$ git -C service commit -am "refactor"   # the code changes after verification

$ intelos status
Intelligence OS posture: FAIL  (1 pass, 1 fail, 1 inconclusive operational)

  ? codeproof/demo-auth           #1    2026-12-08T15:49:30Z  CodeProof FAIL · demo-auth · 2/5 requirements verified · 6 findings · score 5
                                  stale: report is for commit 2e54d04a02d1, HEAD is now a07836051b51
  ✘ computemesh/sweep             #4    2026-12-08T15:49:37Z  ComputeMesh FAIL · sweep (job 1, 8 tasks) · a task failed or the job was cancelled
  ✔ neuralsurgeon/mlp-classifier  #3    2026-12-08T15:49:37Z  NeuralSurgeon PASS · mlp-classifier · 100 steps · no findings at or above the threshold

$ intelos gate -r codeproof -r neuralsurgeon
Gate: INCONCLUSIVE
  ? codeproof                    demo-auth is stale (report is for commit 2e54d04a02d1, HEAD is now a07836051b51)
  ✔ neuralsurgeon                1 subject(s) pass
(exit 3)

$ intelos log --subject mlp-classifier
#3    2026-12-08T15:49:37Z  ✔ PASS         neuralsurgeon/mlp-classifier NeuralSurgeon PASS · mlp-classifier · 100 steps · no findings at or above the threshold
#2    2026-12-08T15:49:37Z  ✘ FAIL         neuralsurgeon/mlp-classifier NeuralSurgeon FAIL · mlp-classifier · 100 steps · 1 finding(s) at or above warning · e.g. Optimizer steps run while the model is in eval mode

$ intelos verify
ledger OK: 4 records, chain intact
head: 080cbe9628e3b12d6b212f02af1f158dac76f10b094e34610a91c6b9c55a3914
```

From an earlier session: when a signed CodeProof report is edited (its verdict flipped from `fail` to `pass`), `check-proof` rejects it, and Intelligence OS records `inconclusive`, not `pass`:

```text
$ intelos ingest codeproof demo-auth --verify-key keys/codeproof-ed25519.pub.pem
recorded #3: CodeProof PASS · demo-auth · 2/5 requirements verified · 6 findings · score 5 · check-proof failed
$ intelos status
  ? codeproof/demo-auth  #3  ...  CodeProof PASS · demo-auth · ... · check-proof failed
```

## Own your models: evaluate, deploy, serve

```toml
# intelos.toml
[[providers]]
name = "workstation"
base_url = "http://127.0.0.1:8081/v1"      # llama.cpp, vLLM, Ollama: any OpenAI-compatible server
location = "owned"

[[providers]]
name = "frontier-api"
base_url = "https://api.openai.com/v1"
location = "external"
api_key_env = "OPENAI_API_KEY"
cost_per_1k_input = 0.00015
cost_per_1k_output = 0.0006

[[models]]
name = "qwen-0.5b"
provider = "workstation"
upstream = "qwen2.5-0.5b-instruct"
weights = "models/qwen2.5-0.5b-instruct-q4_k_m.gguf"
sha256 = "74a4da8c…"                        # intelos models --hash checks it
license = "apache-2.0"

[[tasks]]
name = "order-extraction"
dataset = "orders.jsonl"                    # {"id","input","expected"} per line
dataset_sha256 = "…"                        # a changed dataset is refused
metric = "json_fields"
fields = ["sku", "quantity"]
min_score = 0.80
min_samples = 100

[policy]
default_class = "confidential"              # a request without a class is treated as confidential
[policy.classes]
public = ["owned", "confidential", "external"]
confidential = ["owned", "confidential"]
restricted = ["owned"]
```

```text
$ intelos policy approve --by "ops lead" --key keys/policy.key
recorded #1: policy 4bd1bc737c6a… approved (signed) by ops lead

$ intelos eval --task order-extraction --model qwen-0.5b
recorded #2: order-extraction · qwen-0.5b · json_fields 0.980 [0.950, 0.992] vs ≥ 0.8 · n=200 · PASS

$ intelos deploy orders --model qwen-0.5b --task order-extraction
recorded #3: deploy orders → qwen-0.5b for order-extraction (evidence #2)

$ intelos serve --policy-key keys/policy.pub
```

The policy is the digest of everything that decides routing in `intelos.toml`: providers, models, tasks, classes and gateway settings. `intelos serve` refuses to start unless the newest `policy_approval` in the ledger matches the file on disk; with `--policy-key` (or `$INTELOS_POLICY_KEYS`) the approval must also be signed by one of those Ed25519 keys. Every evaluation and deployment records the policy digest it ran under. Edit the file and the gateway will not start again until someone approves the change; `intelos policy status` shows what changed. Keys come from `intelos policy keygen keys/policy`; the trusted public keys are never read from `intelos.toml`, since anyone who can edit the policy could otherwise add their own.

```bash
curl http://127.0.0.1:8787/v1/chat/completions \
  -H 'x-intelos-data-class: restricted' \
  -d '{"model": "orders", "messages": [{"role": "user", "content": "..."}]}'
```

The `model` field can be one of three things:
- a deployment alias such as `orders`;
- a registered model name;
- `auto`, which routes by `x-intelos-task`.

You can also put the hints in the body as `"intelos": {"task": …, "data_class": …}`; they are removed before forwarding.

Responses carry `x-intelos-model`, `x-intelos-location` and `x-intelos-data-class`. A request no eligible model can serve gets `403 policy_denied` with the reasons. `POST /v1/route` explains a decision without sending anything.

Each decision is recorded in the ledger before the request is sent, and its outcome afterwards: class, model, location, tokens, latency and cost. No prompt or completion text is stored. If the ledger cannot be written, or not read for 15 seconds, the gateway answers 503 instead of serving, and `/healthz` says `degraded` ([docs/THREAT_MODEL.md](docs/THREAT_MODEL.md)).

The gateway listens on loopback by default. To listen on any other address it needs `[gateway] token_env`. The client's `Authorization` header is never passed to a provider; provider keys stay in the gateway's environment.

## Personalize: fine-tune, then promote only on evidence

```bash
# Train on company data. intelos refuses training data that overlaps the task's
# held-out set, runs the script, and records a training_run with the base model,
# data digest, output weights digest and the NeuralSurgeon verdict of the run.
intelos train --task ticket-routing --base qwen-0.5b --as qwen-0.5b-tickets \
    --data train.jsonl -- python finetune.py --base models/qwen2.5-0.5b-instruct

# Register the printed [[models]] entry, approve the policy, evaluate.
intelos policy approve --by "ops lead"
intelos eval --task ticket-routing --model qwen-0.5b-tickets

# Replace the deployed model only if the candidate is significantly better on
# the same items (one-sided exact McNemar test, default alpha 0.05).
intelos promote tickets --candidate qwen-0.5b-tickets --task ticket-routing
```

`promote` needs a passing training run whose weights digest matches the candidate's pin, a passing full evaluation of the candidate, and a current evaluation of the incumbent on the same dataset digest and under the task's current definition. After a change to the task, evaluate both models again. Two overlapping confidence intervals are not enough: it counts items only the candidate got right against items only the incumbent got right. [examples/ticket-routing](examples/ticket-routing) is a real run.

## Evaluate on ComputeMesh

```bash
export CMESH_COORDINATOR=… CMESH_FINGERPRINT=… CMESH_ADMIN_TOKEN=…
intelos eval --task order-extraction --model qwen-0.5b --mesh --shards 4
```

intelos submits one ComputeMesh job with a task per shard. It ships its own binary, `intelos.toml` and the pinned dataset; each worker evaluates every Nth item against its own model server, and the results are merged into one `model_evaluation` record that lists each shard, the worker and the endpoint it used. A worker's endpoint can be overridden with `INTELOS_PROVIDER_URL_<PROVIDER>` in the worker's environment. With `INTELOS_WEIGHTS_ROOT` set, a worker hashes its local copy of the weights, and a mismatch with the pin refuses the merge. A lost shard makes the result inconclusive rather than a smaller sample.

By default intelos ships its own binary, so every worker must have the same OS and CPU as the submitting machine. For a mixed mesh (say a Mac and a Windows PC), build `intelos` on each worker from the same commit, put it on the PATH of the `cmesh worker` process, and pass `--worker-bin installed`:

```bash
intelos eval --task order-extraction --model qwen-0.5b --mesh --shards 8 --worker-bin installed
```

Each shard reports the build it ran (version, git commit, uncommitted changes) and its platform; a shard whose build differs from the submitter's is refused. This needs ComputeMesh 1.3 or later: intelos reads its versioned `--json` output (`computemesh.cli/v1`) and refuses any other schema, including the unversioned JSON of the pre-1.3 `claude/intelos-integration` branch. Upgrading from an earlier intelos or ComputeMesh? Read [docs/MIGRATION-computemesh-1.3.md](docs/MIGRATION-computemesh-1.3.md): `intelos mesh` now exits with its verdict, and a PASS needs `--json`.

## Commands

| Command | Purpose |
|---|---|
| `intelos init [PATH]` | Create `.intelos/` (ledger) and `intelos.toml` |
| `intelos ingest codeproof <PATH>` | Record a CodeProof report; runs `codeproof check-proof` first (`--verify-key` to require a signature, `--approved-config` to pin the project's policy, `--no-check-proof` to skip, which can then never pass) |
| `intelos ingest neuralsurgeon <PATH>` | Record a run directory or a directory of runs (`--fail-on info\|warning\|error\|never`) |
| `intelos ingest envelope <FILE\|->` | Record evidence from any other tool (below) |
| `intelos record --source … --subject … --kind … --status … --title …` | Record evidence by hand or from a script |
| `intelos mesh [--subject S] -- <cmesh args>` | Run `cmesh` and record the job outcome; exits with the recorded verdict (0 pass/info, 1 fail, 3 inconclusive; `cmesh`'s own code is in the record), or 2 for an intelos usage or ledger error. Unrecorded commands (e.g. `status`) return `cmesh`'s exit code unchanged, which can include 2 |
| `intelos sandbox [--limit N]` | Import the Sandbox broker's evidence (`broker evidence`, `broker capabilities --json`; `INTELOS_BROKER` names the binary): one `sandbox_host` record and one `sandbox_session` record per session. Ids, digests, decision counts, hosts, MCP tools, approvals and credential names only; never a credential value, a body or tool arguments. An exec that succeeded is `pass`, one that failed is `fail`, a refusal or an unverified audit chain is `inconclusive`, agent sessions are `info`. Re-importing adds only what changed since the last import |
| `intelos status [--format text\|json\|markdown] [--max-age 7d] [--source S]` | Current posture: operational verdict, simulation evidence beside it; `--source` filters the list only |
| `intelos gate [-r SOURCE[/SUBJECT]]...` | Exit 0 pass, 1 fail, 3 inconclusive; without `-r`, operational evidence only |
| `intelos log [--source] [--subject] [--status] [-n 20]` | Records, newest first |
| `intelos show <SEQ>` | One record with full detail and hashes |
| `intelos verify [--expect-head SHA256]` | Recompute the hash chain; exit 1 on tampering. With a head hash that an earlier `verify` printed and that was kept elsewhere, also exit 1 if the chain was rewritten or its newest records were dropped |
| `intelos models [--hash]` | Registered models, weight pins and evaluation status |
| `intelos eval --task T --model M [-j 4] [--limit N] [--answers FILE] [--mesh --shards N [--worker-bin ship|installed]]` | Evaluate a model on a task and record the result, optionally sharded on ComputeMesh. `--answers` also writes every item's expected and actual answer to a new file, so the score can be recomputed; that file holds the dataset's content. With `--limit` the result can fail but never pass: it measured only a part of the data |
| `intelos policy status` / `approve --by NAME [--key K]` / `keygen PREFIX` | Show, approve or sign the routing policy |
| `intelos train --task T --base M --as NAME --data F -- <command>` | Run a fine-tune and record it with its lineage |
| `intelos promote ALIAS --candidate M --task T [--alpha 0.05]` | Move an alias to a candidate only if it is significantly better on the same items |
| `intelos route [--task T] [--class C] [--model M]` | Explain which model a request would go to, and why the others were rejected |
| `intelos serve [--listen ADDR] [--policy-key PUB]` | OpenAI-compatible gateway; refuses an unapproved policy |
| `intelos deploy ALIAS --model M --task T` / `rollback ALIAS [--undo SEQ]` / `deployments` | Evidence-gated aliases. The evaluation must be of the pinned weights, on the pinned dataset, under the task's current definition; weights that are on this machine are hashed again. `--undo` names the deployment to undo and refuses if another one is in force by now |
| `intelos usage [--since 7d]` | Routed and refused requests, owned share, cost, per day, and requests whose outcome was not recorded |
| `intelos agent check NAME --traces runs.jsonl` | Check an agent's recorded runs against its `[[agents]]` contracts (forbidden or allowed tools, step limit, approval before a tool, output fields) and record `agent_contract` evidence |
| `intelos api [--listen ADDR]` | Control-plane HTTP API for Noetform Studio: reads, plus deploy and rollback with the CLI's checks. Writes need `$INTELOS_API_TOKEN` ([docs/CONTROL_API.md](docs/CONTROL_API.md)) |
| `intelos mcp [--allow-write] [--allow-any-path]` | MCP server on stdio |

`intelos status --format markdown` produces a table ready for a PR comment or a job summary.

## CI gate

```yaml
- run: codeproof verify . --diff origin/main
  continue-on-error: true   # the gate below decides
- run: intelos ingest codeproof .
- run: intelos gate -r codeproof
- run: intelos status --format markdown >> "$GITHUB_STEP_SUMMARY"
  if: always()
```

## Configuration: `intelos.toml`

```toml
[posture]
max_age = "7d"                 # older evidence is inconclusive

[gate]
require = ["codeproof", "neuralsurgeon/gpt-small", "computemesh/nightly-render"]
```

## Evidence envelope

Any tool can write to the ledger. This is the integration point for AegisQ and for custom checks:

```json
{
  "source": "aegisq",
  "subject": "api-gateway",
  "kind": "pq_readiness",
  "status": "pass",
  "title": "All TLS endpoints offer a hybrid post-quantum key exchange",
  "detail": {"endpoints": 4}
}
```

```bash
my-checker --json | intelos ingest envelope -
```

`status` is `pass`, `fail`, `inconclusive` or `info`. `source` and `kind` are lowercase identifiers. Unknown fields are rejected. `detail.binds` ties the evidence to a git commit and to file digests, so it goes stale when they change. The full contract for adapter authors is [docs/INTEGRATION_SPEC.md](docs/INTEGRATION_SPEC.md), with JSON Schemas in [`schemas/`](schemas).

## MCP

```json
{ "mcpServers": { "intelligenceos": { "command": "intelos", "args": ["mcp", "-C", "/path/to/workspace"] } } }
```

| Tool | Description |
|---|---|
| `posture` | Read-only |
| `gate` | Read-only |
| `query_ledger` | Read-only |
| `get_record` | Read-only |
| `verify_ledger` | Read-only |
| `ingest_codeproof` | Write; needs `--allow-write` |
| `ingest_neuralsurgeon` | Write; needs `--allow-write` |
| `record_evidence` | Write; needs `--allow-write` |

Ingest paths must stay inside the workspace unless the server runs with `--allow-any-path`.

## Development

```bash
cargo test         # unit tests, plus end-to-end tests on real CodeProof / NeuralSurgeon artifacts
cargo clippy --all-targets -- -D warnings
```

The fixtures in `tests/fixtures` are genuine outputs of `codeproof verify` and `neuralsurgeon check`. The ComputeMesh adapter was exercised against a real local coordinator and worker; the test suite uses a stand-in script for `cmesh`.
