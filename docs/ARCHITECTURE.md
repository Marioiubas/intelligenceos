# Architecture

Intelligence OS is one binary, `intelos`, and one SQLite file per workspace. It has four layers, and each is a module in `src/`.

```
adapters/   codeproof.rs  neuralsurgeon.rs  computemesh.rs   (+ the envelope in evidence.rs)
              │ normalize a tool's native artifact into a NewRecord
ledger.rs   append-only, hash-chained SQLite table
              │ newest verdict per (source, subject, kind)
posture.rs  staleness → effective → group and contract errors (contracts.rs) → counted_status → operational verdict; gate requirements
              │
main.rs (CLI)   render.rs (text / markdown)   mcp.rs (agents)
```

## 1. The record

Every piece of evidence becomes one record (`src/evidence.rs`):

| Field | Meaning |
|---|---|
| `seq` | Position in the ledger (1, 2, ...) |
| `source` | Tool: `codeproof`, `neuralsurgeon`, `computemesh`, `aegisq`, `manual`, or any `[a-z0-9_.-]{1,64}` name |
| `subject` | What it is about: a project, a training run, a job |
| `kind` | Kind of evidence within the source: `verification`, `training_run`, `mesh_job`, ... |
| `status` | `pass`, `fail`, `inconclusive` or `info` |
| `title` | One-line summary |
| `detail` | Source-specific JSON (requirements, findings, job output) |
| `payload_sha256` | SHA-256 of the raw artifact the record came from. For CodeProof also of the result of `check-proof`, for NeuralSurgeon also of `--fail-on`. A reading whose result comes back after another one gets a derived value ([INTEGRATION_SPEC.md](INTEGRATION_SPEC.md) §2) |
| `recorded_at` | RFC 3339 UTC, seconds |
| `prev_hash`, `hash` | Hash chain (below) |

`info` records something that happened without a verdict (a job was submitted). It never affects the posture.

Records are **idempotent** on `(source, subject, kind, payload_sha256)`: ingesting the same report twice in a row, with the same result, returns the existing record. If another result was recorded in between, a built-in reader or the MCP tool `record_evidence` appends a new record (`Ledger::append_readings`), because the check ran again; an envelope with the same bytes stays the record it was.

## 2. The ledger and its hash chain

`src/ledger.rs`. Table `records`, with SQLite triggers that abort any `UPDATE` or `DELETE`.

```
hash = SHA-256( {"v":1,"prev_hash":…,"recorded_at":…,"source":…,"subject":…,"kind":…,
                 "status":…,"title":…,"payload_sha256":…,"detail":<canonical JSON>} )
```

Strings are JSON-escaped and the field order is fixed, so the material is unambiguous. `detail` is canonical JSON: object keys sorted recursively, no whitespace. The first record's `prev_hash` is 64 zeros.

`intelos verify` walks the chain from the start and recomputes every hash. It detects:
- a modified record (hash mismatch);
- a removed or reordered record (the next record no longer links to the one before it).

It does **not** detect, on its own:
- the newest records being dropped;
- the whole chain being rewritten from the tampered record onward.

Both need the head hash kept outside the file. `verify` prints it, and `verify --expect-head HASH` exits 1 unless the intact chain still holds the record with that hash, so it also works after the ledger has grown. Nothing signs or stores the hash for you; phase 2 signs it.

## 3. Adapters

Adapters read artifacts. They never reimplement the tool.

| Source | Input | `pass` | `fail` | `inconclusive` |
|---|---|---|---|---|
| CodeProof | `.codeproof/report.json` (schema 0.4+) | verdict `pass` and `check-proof` OK | verdict `fail` | any other verdict, or `codeproof check-proof` fails (digest, freshness, signature) |
| NeuralSurgeon | run dir: `meta.json`, `findings.json` | analyzed, no finding ≥ `--fail-on` (default `warning`, like `neuralsurgeon check`) | finding ≥ threshold, or run status `error` | never analyzed, or still `running` |
| ComputeMesh | wraps `cmesh submit --wait` / `cmesh wait` | `--json` only: one `computemesh.cli/v1` document about the job, `state: "succeeded"`, `finished: true`, `durable: true`, all six task counts present as non-negative integers with `succeeded == total > 0` and no failed, cancelled, pending or running task, for `submit` a `tasks` equal to `total`, and exit 0 | job `failed` or `cancelled` (exit 2; exit 0 is also recorded as a protocol inconsistency) | anything else: no or several documents, another schema or kind, missing or mismatched job id, missing state, unknown state, not durable, a contradicting exit code, exit 2 without a document (usage error), an interrupted `cmesh`; and every success read from text output |
| Envelope | JSON: `source, subject, kind, status, title, detail` | as given | as given | as given |

Details:
- Upgrading from the adapter before ComputeMesh 1.3 (exit codes, ledger fields, upgrade order): [MIGRATION-computemesh-1.3.md](MIGRATION-computemesh-1.3.md).
- `cmesh submit` without `--wait` is recorded as `info`. Other `cmesh` subcommands pass through unrecorded.
- With `--json` (ComputeMesh 1.3+) stdout must hold exactly one document of the kind the command prints (`submitted` for `submit`, `job` for `wait`); a later document never replaces an earlier one, and there is no fallback to text or to the exit code. Unknown extra fields are ignored; missing or invalid values of the fields above are not.
- Without `--json` (ComputeMesh 1.2.3 text) the job id comes from `submitted job N (M tasks)` and the outcome from the summary line `job N "name": … succeeded, … failed, … of T (finished in …)`. Failed or cancelled tasks are `fail`; a successful summary is `inconclusive`, because text cannot show that the outcome is durable and the exit codes of older releases are ambiguous (1.2.1 and earlier exited 0 for a cancelled job). Exit 2 without a summary is a usage error, not a failed job.
- The record keeps `interface` (`json` or `text`), `job_state`, `job_finished`, `job_durable`, `json_problem`, `protocol_inconsistency` and every `reasons` entry.
- `intelos mesh` exits with its recorded verdict, as `eval --mesh` does: 0 for `pass` or `info`, 1 for `fail`, 3 for `inconclusive`. `cmesh`'s own exit code is kept in the record (`exit_code`), not returned, so a caller that gates on the exit code never takes a failed, cancelled or inconclusive job for success. For recorded commands, exit 2 is reserved for intelos's own usage and ledger errors: if the ledger cannot be written, `intelos mesh` fails with exit 2 and reports nothing as recorded. Unrecorded commands (for example `cmesh status`) return `cmesh`'s exit code unchanged, which can include 2.
- A document that repeats a key at any level (`"state":"failed","state":"succeeded"`) is not used: JSON parsers disagree on which value wins, so it is `inconclusive`. Stdout that is not valid UTF-8 is not a document either; `intelos mesh` passes the bytes through unchanged, waits for `cmesh` to exit, and records `inconclusive`.
- NeuralSurgeon runs in a directory are ingested in `meta.json` `created` order, so the newest run of a name becomes the latest evidence.
- `codeproof check-proof` runs by default. `--no-check-proof` skips it, and the record is then titled "integrity not checked".
- `INTELOS_CODEPROOF` and `INTELOS_CMESH` override the binary paths.

## 4. Posture

`src/posture.rs`. For each `(source, subject, kind)` the newest non-`info` record is taken. Its *effective* status is `inconclusive` if it is stale:

1. it is older than `max_age` (`intelos.toml` `[posture] max_age`, or `--max-age`), or was recorded more than 5 minutes in the future;
2. it is a CodeProof report with a `git_commit`, its `root_path` exists on this machine, and that checkout's `HEAD` is now a different commit or cannot be read; or
3. its `detail.binds` no longer match or cannot be checked ([INTEGRATION_SPEC.md](INTEGRATION_SPEC.md) §5).

Each entry is then placed in a group by `src/contracts.rs`: `simulation` when it satisfies a registered contract under `contracts/` (today Chronos's simulation evidence), `operational` otherwise. A record that claims a contract and breaks it stays operational and never counts as a pass: its `counted_status` is `inconclusive`, or `fail` when it failed. `status` and `effective` are kept for display. See [POSTURE_GROUPS.md](POSTURE_GROUPS.md).

Each group's verdict, and its counts, use `counted_status`. The verdict is fail-dominant:
- any `fail` → `fail`;
- otherwise any `inconclusive` → `inconclusive`;
- otherwise `pass`;
- **an empty group is `inconclusive`**.

The posture's `verdict` is the operational group's. Simulation evidence keeps its own verdict and never makes the operational one pass or fail.

### Gates

A requirement is `SOURCE` or `SOURCE/SUBJECT`. Every matching subject must have a `counted_status` of `pass` (effective, and no contract error). Missing evidence is `inconclusive`. `intelos gate` exits 0, 1 or 3, the same convention as `codeproof verify`. Requirements match entries in any group, so `-r chronos` gates on simulations explicitly. With no requirements, from the command line or from `[gate] require`, the gate is the operational verdict.

## 5. MCP server

`src/mcp.rs`. JSON-RPC 2.0 over stdio, one message per line. Protocol versions are negotiated as in CodeProof.

| Tool | Writes | Notes |
|---|---|---|
| `posture` | no | Start here |
| `gate` | no | Requirements as an array |
| `query_ledger` | no | Summaries, newest first, up to 200 |
| `get_record` | no | Full detail |
| `verify_ledger` | no | Chain check plus head hash |
| `ingest_codeproof` | yes | Runs `check-proof` unless `check_proof: false` |
| `ingest_neuralsurgeon` | yes | |
| `record_evidence` | yes | Generic evidence (AegisQ, custom checks) |

Write tools are hidden and refused unless `--allow-write`. Paths for ingest tools are resolved against the workspace root and must stay inside it unless `--allow-any-path`.

## 6. Workspace

`intelos init` creates `.intelos/ledger.db`, `.intelos/.gitignore` (for the WAL files) and a commented `intelos.toml`. Commands find the workspace from `-C/--workspace`, `$INTELOS_WORKSPACE`, or the nearest parent directory containing `.intelos/`. Unknown keys in `intelos.toml` are errors.

## 7. Exit codes

| Code | Meaning |
|---|---|
| 0 | Success; `gate` passed; `verify` found the chain intact; `intelos mesh` and `eval` recorded `pass` or `info` |
| 1 | `gate` failed; `verify` found tampering; `intelos mesh` and `eval` recorded `fail` |
| 2 | Usage or runtime error, including a ledger that cannot be written. `intelos mesh` with a command it does not record (for example `cmesh status`) returns `cmesh`'s exit code unchanged, which can be any code, 2 included |
| 3 | `gate` inconclusive; `intelos mesh` and `eval` recorded `inconclusive` |

## 8. Platform: evaluations, router, gateway

```
intelos.toml ─► spec.rs (providers, models, tasks, policy; validated at load)
                   │
 intelos eval ─► eval.rs ──provider.rs──► OpenAI-compatible server
                   │  Wilson interval → model_evaluation record (binds the dataset file)
                   ▼
                ledger ◄── deploy / rollback (kind deployment, needs passing evidence)
                   │
                   ▼  Evidence::load (fresh evaluations + current deployments, re-read every 5 s)
 intelos serve ─► gateway.rs ─► router.rs ─► provider.rs ─► owned / confidential / external
                   │  before sending → kind routing_decision; outcome or refusal → kind inference (no content)
                   ▼
 intelos usage ─► owned share, refusals, cost
```

The router applies its rules in this order:

1. **Hard constraints.** The location must be allowed for the data class. For a task request, the model needs a fresh, passing evaluation of the same weights pin over the whole dataset.
2. **Preference:** `cost`, `quality` or `latency`.
3. **Tie-breaks:** owned before external, then by name.

If no model passes the hard constraints, the request is refused with every model's reasons. The evidence kinds are specified in [INTEGRATION_SPEC.md](INTEGRATION_SPEC.md) §7, and the threats in [THREAT_MODEL.md](THREAT_MODEL.md).

### Recording a decision

Reading the evidence and appending the deployment are separate steps, and other programs write to the same ledger. `deploy`, `rollback` and `promote` therefore note the newest `seq` before they read anything. `Ledger::append_unless_newer` then looks, in the transaction that appends, for a newer evaluation, deployment, training run or policy approval. If there is one, nothing is written and the decision is made again from the start, up to three times.

The gateway serves only while its ledger works; [THREAT_MODEL.md](THREAT_MODEL.md) says what happens when it does not.

### Signed policy

`src/policy.rs`. The policy digest is SHA-256 over the canonical JSON of `{providers, models, tasks, policy, gateway}` from `intelos.toml`; posture and gate settings are excluded because they do not decide routing. `intelos policy approve` appends a `policy_approval` record (source `intelos`, subject `policy`) holding the digest, the approver as given, the full policy document, and optionally an Ed25519 signature over `"intelligence.os/policy/v1\n" + digest` with the public key. Only the newest approval counts, so approving an older policy again is how a change is reverted.

`intelos serve` computes the digest at start and refuses to serve if the newest approval does not match, or if trusted keys were given (`--policy-key`, `$INTELOS_POLICY_KEYS`) and the approval is not signed by one of them. `eval`, `deploy`, `rollback` and `promote` record the digest in `detail.policy`; `deploy`, `rollback` and `promote` refuse an unapproved policy.

### Personalization loop

`src/train.rs`. `intelos train` loads the task's evaluation set and the training file, and refuses to run if any evaluation item appears in the training data (input text compared after collapsing whitespace and case, or the same id). It then runs the given command with `INTELOS_TRAIN_DATA`, `INTELOS_SYSTEM`, `INTELOS_OUT`, `INTELOS_TASK` and `INTELOS_BASE_MODEL` set. The command writes `INTELOS_OUT/manifest.json` naming the weights and the NeuralSurgeon run directory. intelos hashes the weights, ingests the NeuralSurgeon run, and records a `training_run`: pass only if the command exited 0, weights exist and NeuralSurgeon found nothing at warning or above; inconclusive if there was no NeuralSurgeon run.

`intelos promote ALIAS --candidate M` moves a deployment only if every one of these holds:
1. the policy is approved;
2. the candidate has a passing evaluation on the full dataset;
3. the incumbent has a current evaluation of the weights it uses now, on the same dataset digest and under the task's current definition (metric, fields, bar, prompt);
4. if the candidate declares `base`, a passing `training_run` produced exactly its pinned weights;
5. on the paired items, the one-sided exact McNemar test (wins vs losses, Binomial(n, ½)) gives p < alpha (default 0.05);
6. the candidate's weights file, if it is on this machine, still has the pinned digest.

The comparison is recorded in the deployment's `detail.promotion`.

### Evaluation on ComputeMesh

`intelos eval --mesh --shards N` submits one job, `cmesh submit --json --wait --range 0:N-1` (ComputeMesh 1.3+; intelos reads its one `computemesh.cli/v1` `submitted` document and refuses empty or invalid output, several documents and any other schema; the evaluation is conclusive only if the adapter would record the job as `pass`, i.e. exit 0, a durable, finished `succeeded` job whose id is the one submitted), with the intelos binary, `intelos.toml` and the dataset as inputs. Task *i* runs the hidden `intelos eval-shard`, which evaluates items *i*, *i+N*, … and writes `intelos-shard.json`: its item results, the dataset digest, the worker's hostname, the endpoint used, and the weights digest if `INTELOS_WEIGHTS_ROOT` is set. The coordinator side fetches the outputs and merges them into one `model_evaluation`. With `--worker-bin ship` (the default) the intelos binary is an input and the task runs `./intelos` (`.\intelos.exe` from a Windows submitter); with `--worker-bin installed` nothing is shipped and the task runs `intelos` from the worker's PATH, which both `sh -c` and `cmd /C` resolve. Each shard also reports `platform` (OS/arch) and `build`: version, git commit and a dirty flag, embedded by `build.rs`. The merge refuses shards that evaluated a different dataset or weights digest, or whose build differs from the submitter's. A missing shard, a shard that did not score exactly its items, and a failed `cmesh fetch` (recorded under `execution.computemesh.fetch`, even when every file arrived) make the result inconclusive, because a sample that lost a deterministic slice is not a random sample.
