# Intelligence OS

**One tamper-evident ledger of what your agents, code and training runs have actually proven.**

Your coding agent says the feature is done. CodeProof says whether the claim is backed by evidence. NeuralSurgeon says whether the training run is healthy. ComputeMesh says whether the batch of work actually ran. Today those are three tools, three formats and three places to look, and nothing remembers what was true yesterday.

Intelligence OS (`intelos`) is the layer above them:

- **One ledger.** Every verdict from every tool becomes a normalized record in an append-only, hash-chained SQLite file. `intelos verify` detects any record that was edited, removed or reordered.
- **One posture.** The newest evidence per subject, reduced to `pass` / `fail` / `inconclusive`. Stale evidence (older than `max_age`, or a CodeProof report for a commit that is no longer `HEAD`) is inconclusive, and so is no evidence at all.
- **One gate.** `intelos gate -r codeproof -r neuralsurgeon/gpt-small` exits 0 / 1 / 3 for CI.
- **One MCP server.** Agents ask Intelligence OS what is true instead of running three tools. Read-only by default.

> **Honest scope.** Intelligence OS records and combines evidence; it does not produce it. A record is only as good as the tool behind it, and the hash chain detects tampering *inside* the ledger file, but not a rewritten or truncated file unless you keep the head hash elsewhere (see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)). Missing, stale or unverifiable evidence is `inconclusive`, never `pass`.

See [docs/VISION.md](docs/VISION.md) for the product vision, business model and roadmap.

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
Intelligence OS posture: FAIL  (1 pass, 1 fail, 1 inconclusive)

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

## Commands

| Command | Purpose |
|---|---|
| `intelos init [PATH]` | Create `.intelos/` (ledger) and `intelos.toml` |
| `intelos ingest codeproof <PATH>` | Record a CodeProof report; runs `codeproof check-proof` first (`--verify-key` to require a signature, `--approved-config` to pin the project's policy, `--no-check-proof` to skip, which can then never pass) |
| `intelos ingest neuralsurgeon <PATH>` | Record a run directory or a directory of runs (`--fail-on info\|warning\|error\|never`) |
| `intelos ingest envelope <FILE\|->` | Record evidence from any other tool (below) |
| `intelos record --source … --subject … --kind … --status … --title …` | Record evidence by hand or from a script |
| `intelos mesh [--subject S] -- <cmesh args>` | Run `cmesh` and record the job outcome; `cmesh`'s exit code is passed through |
| `intelos status [--format text\|json\|markdown] [--max-age 7d]` | Current posture |
| `intelos gate [-r SOURCE[/SUBJECT]]...` | Exit 0 pass, 1 fail, 3 inconclusive |
| `intelos log [--source] [--subject] [--status] [-n 20]` | Records, newest first |
| `intelos show <SEQ>` | One record with full detail and hashes |
| `intelos verify` | Recompute the hash chain; exit 1 on tampering |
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
