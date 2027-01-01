# Intelligence OS integration spec

**Audience:** anyone writing an adapter that feeds Intelligence OS: CodeProof first, then NeuralSurgeon, ComputeMesh, AegisQ or a custom checker.
**Interface version:** evidence `v1` (implemented and stable). Sections marked **v1alpha1** are proposed contracts for the "own your AI" platform. They may still change, and Intelligence OS does not enforce them yet unless the section says so.

Every rule here is enforced by code in `src/`, unless it is marked *convention* or *proposed*. Machine-readable schemas are in [`schemas/`](../schemas).

---

## 1. Integration modes

An adapter can talk to Intelligence OS in three ways. The record it produces is the same in each.

| Mode | How | Use it when |
|---|---|---|
| **A. Envelope (recommended)** | Write one JSON envelope (§2) and pipe it to `intelos ingest envelope -` (or pass a file path) | The tool can produce JSON. This mode has no Rust dependency and is the stable contract. |
| **B. MCP** | Call the `record_evidence` tool on `intelos mcp --allow-write` (§8) | An agent or long-running process is already speaking MCP |
| **C. Built-in reader** | Intelligence OS parses the tool's native artifact (`intelos ingest codeproof <path>`) | Only for the tools' own formats, which are maintained inside this repo (§6) |

Rule of thumb: **new CodeProof evaluation kinds (§7) should use mode A**. The adapter then lives in the CodeProof repo, versions with CodeProof, and Intelligence OS stays a reader of a documented format.

## 2. The evidence envelope (v1, stable)

Schema: [`schemas/evidence-envelope.v1.schema.json`](../schemas/evidence-envelope.v1.schema.json)

```json
{
  "source": "codeproof",
  "subject": "payments-api",
  "kind": "verification",
  "status": "fail",
  "title": "CodeProof FAIL · payments-api · 8/12 requirements verified",
  "detail": { "...": "anything JSON, see §5 and §7" }
}
```

| Field | Type | Rules (enforced) |
|---|---|---|
| `source` | string | Tool name. `[a-z0-9_.-]{1,64}`. Well-known names: `codeproof`, `neuralsurgeon`, `computemesh`, `aegisq`, `sandbox`, `chronos`, `manual`. `chronos` records must satisfy [`contracts/chronos/simulation-evidence/1`](../contracts/chronos/simulation-evidence/1/README.md). |
| `subject` | string | What the evidence is about. Must not be empty or whitespace. May contain `/` (see §4). |
| `kind` | string | Kind of evidence within the source. `[a-z0-9_.-]{1,64}`. |
| `status` | string | Exactly `pass`, `fail`, `inconclusive` or `info`. The CLI accepts aliases; the envelope does not. |
| `title` | string | One line, shown in `status`, `log` and gate output. |
| `detail` | any JSON | Optional; defaults to `{}`. Kept verbatim, canonicalized (keys sorted) for hashing. |

**Unknown top-level fields are rejected.** Put everything else in `detail`.

**Idempotency.** A record is unique on `(source, subject, kind, payload_sha256)`.
- For an envelope, `payload_sha256` = SHA-256 of the raw envelope bytes. Re-ingesting the same bytes returns the existing record (`already recorded as #N`) and appends nothing.
- Two genuinely different runs that happen to produce identical output would be deduplicated. If that matters, put a run id or timestamp in `detail`.
- **A repeated record does not move to the top.** After `fail`, `pass`, and the first `fail` once more, the `pass` still counts: the third envelope is the first one again, not a new result. `ingest` then says `it does not count: #N is newer evidence`. An envelope from a tool that runs repeatedly should therefore always carry a run id or timestamp.
- The built-in readers also hash what their verdict depends on besides the artifact: the result of `check-proof` (ok, failed or skipped) for CodeProof, and `--fail-on` for NeuralSurgeon. The same report with another result is a new record. Reports recorded before this rule was introduced are recorded once more when they are read again.
- **For the built-in readers and `record_evidence`, a result that comes back counts again.** `ingest codeproof`, `ingest neuralsurgeon`, `intelos sandbox` and `intelos train` read something, or run a check, just now. That is a repetition (`already recorded`) only if the *newest* record of the same source, subject and kind has the same report and the same result. After `fail`, `pass`, the next `fail` is a new record, and it counts. The `payload_sha256` of such a record is SHA-256 of `<payload_sha256 of the reading>\0again-after=<hash of the record before it>`, because records are unique on it.
  - Several NeuralSurgeon runs of one name in a folder are compared together, so reading the folder twice adds nothing.
  - Sandbox sessions are compared per `session_id`.

## 3. Status semantics: the never-fake-a-pass rule

| Status | Meaning | Posture effect |
|---|---|---|
| `pass` | The tool **positively established** that the subject meets its criteria | Counts as pass while fresh |
| `fail` | The tool established that the subject does **not** meet them | Fail. Fail dominates the overall verdict. |
| `inconclusive` | Not enough evidence: not run, partial run, too few samples, tool error, integrity check failed | Blocks a gate (exit 3) |
| `info` | Something happened with no verdict (a job was submitted, a deployment, a request was routed) | Ignored by posture and gates |

The mapping rules every adapter must follow:
1. If the tool did not run to completion, crashed, or produced output you cannot parse or validate, the result is **`inconclusive`**, never `pass`.
2. If integrity verification (a signature, digest or freshness check) fails or was skipped, the result can be **at best `inconclusive`**. Say which in `title`.
3. A finite test set is never proof that something is absent. "0 violations in 200 trials" is a `pass` *against a stated threshold*. Report `n` and the threshold (§7).
4. Coverage gaps count. An empty scan, an unreachable target or zero tests discovered is `inconclusive`.
5. A part of the data is a partial run. `intelos eval --limit` records at best `inconclusive` (it can still `fail`), and routing and deployment do not count an evaluation whose `detail.result.n` is smaller than its `detail.dataset.n`, whatever its status.

## 4. Subjects, requirements and gates

- **Posture** takes the newest non-`info` record per `(source, subject, kind)` and applies staleness (§5).
  - Each entry is in the `operational` or the `simulation` group ([POSTURE_GROUPS.md](POSTURE_GROUPS.md)). Only a record that satisfies a registered contract in [`contracts/`](../contracts/README.md) is `simulation`; a record that claims one and breaks it stays `operational` and never counts as a pass.
  - Each group's verdict is fail-dominant: any fail → fail; otherwise any inconclusive → inconclusive; otherwise pass. An empty group is `inconclusive`.
  - The posture's `verdict` is the **operational** group's verdict (`verdict_scope: "operational"`). Simulation evidence has its own verdict and never makes it pass or fail.
- **Gate requirement** syntax is `SOURCE` or `SOURCE/SUBJECT`. The split is at the **first** `/`, so `codeproof/order-extraction/qwen-0.5b` means source `codeproof` and subject `order-extraction/qwen-0.5b`.
  - Every matching posture entry must have `counted_status` `pass` (its effective status, and no contract error), in any group (`-r chronos` gates on simulations explicitly).
  - No match is `inconclusive` ("no evidence").
  - Without requirements (and with an empty `[gate] require`), the gate is the operational verdict.
- **Exit codes** (`intelos gate`, and `codeproof verify`): 0 pass, 1 fail, 3 inconclusive. 2 means a usage or runtime error.

**Subject conventions (convention, not enforced):**

| Evidence about | Subject | Example |
|---|---|---|
| A repository or project | project name | `payments-api` |
| A model on a task | `<task>/<model>` | `order-extraction/qwen-0.5b` |
| An agent | `agent:<name>` | `agent:order-processor` |
| A release | `release:<name>@<version>` | `release:support-assistant@2.4` |

## 5. Freshness: binding evidence to its inputs

Evidence becomes **stale**, which makes its effective status `inconclusive`, when:

1. it is older than `max_age` (from `intelos.toml [posture] max_age` or `--max-age`), or was recorded more than 5 minutes in the future, so that its age is unknown; **implemented**
2. the built-in CodeProof reader's `detail.git_commit` ≠ the current `HEAD` of `detail.root_path`, or that folder exists and its `HEAD` cannot be read; **implemented** (source `codeproof` only)
3. **generic bindings**, for any source; **implemented**:

```json
"detail": {
  "binds": {
    "git":   { "repo": "/abs/path/to/repo", "commit": "9f1c…full sha…" },
    "files": { "/abs/path/evals/order-extraction.jsonl": "<sha256 hex>",
               "/abs/path/models/qwen2.5-0.5b-q4_k_m.gguf": "<sha256 hex>" }
  }
}
```

Binding rules:
- **`git`:** stale when `git rev-parse HEAD` in `repo` ≠ `commit`.
  - Ignored when `repo` is not a directory on this machine, so evidence can be recorded in CI and read elsewhere.
  - Stale when `repo` is here but `HEAD` cannot be read (no `.git`, no `git`, no permission).
  - Skipped with `--no-git`.
- **A binding of a wrong shape is stale**, never passed over: `binds` that is not an object, `git` without the texts `repo` and `commit`, `files` that is not an object of path and digest. `null` means "not bound". Other names under `binds` are ignored.
- **`files`:** stale when a file's SHA-256 changed, or the file is missing.
  - Use absolute paths.
  - Bind what the verdict depends on: the evaluation dataset, the model weights, the policy file.
  - Hashing happens on every posture computation, so prefer small files. A model-weight digest should be computed once and bound through a small manifest, not by re-hashing gigabytes on every `intelos status`.

**Recommendation for every CodeProof adapter:** always emit `binds.git`. Also emit `binds.files` for anything an agent could edit to weaken the verdict: tests, contracts, policies and eval sets.

## 6. What the built-in CodeProof reader relies on (mode C)

`intelos ingest codeproof <dir|report.json>` reads `.codeproof/report.json` (CodeProof report schema 0.4 to 0.8). It reads by field name and ignores everything else. A report with another `schema_version`, or without one, is recorded but cannot pass: its `pass` becomes `inconclusive`, and the title says so.

| Report field | Used for |
|---|---|
| `verdict` | `pass`→pass, `fail`→fail, anything else→inconclusive |
| `proof_hash` | Required to recognise the file as a CodeProof report |
| `project_name` | Default subject |
| `requirements[].{id,title,criticality,status,evidence_level}` | `detail.requirements`, `requirement_counts`; "X/Y verified" in the title |
| `findings[].{severity,kind}` | `findings_by_severity`, `findings_by_rule` |
| `mutation.{killed,survived}` | `detail.mutation.score` |
| `signature.key_id`, `trust_score` | `detail.signed`, `signature_key_id`, title |
| `schema_version, tool_version, generated_at, root_path, git_commit, diff_base, source_tree_hash, threshold_failures, inconclusive_gates, limitations` | copied into `detail` |

**Integrity.** Intelligence OS runs `codeproof --color never check-proof <project>` by default, and folds the result into the record:

| Option | What `check-proof` gets | Defends against |
|---|---|---|
| default | (nothing extra) | Edited report: digest mismatch; source, dependencies or project config changed since `verify` |
| `--verify-key K` | `--verify-key K --require-signature` (CodeProof 0.8+) | Forged or recomputed reports. Anyone who can write the file can recompute an unsigned `proof_hash`. |
| `--approved-config P`, or `[codeproof] approved_config` in `intelos.toml` | `--config P` | **An agent editing the project's own `codeproof.toml`** (below) |

Outcomes:
- A non-zero `check-proof` exit makes the record at best `inconclusive`, titled "· check-proof failed".
- `--no-check-proof` is also at best `inconclusive`, titled "· integrity not checked".
- The MCP tool always uses the workspace's `approved_config`. The calling agent cannot supply one.
- The binary path is `$INTELOS_CODEPROOF`, falling back to `codeproof` on `PATH`.

**Why `approved_config` matters.** The attack was reproduced against CodeProof 0.8.0:
1. An agent sets the project's `test_command = "printf 'tests/test_calc.py::test_add_r1 PASSED\\n'"` while the real test fails.
2. `codeproof verify` then reports PASS with the requirement `verified`/`tested`, and plain `check-proof` exits 0.
3. With `--config <approved copy>`, `check-proof` reports `Config Fresh: NO` and exits 1, so Intelligence OS records `inconclusive`.

Keep the approved copy outside the project, so the agent under test cannot write it, and review every change to it.

**Compatibility promise.** Renaming or removing any field above in CodeProof's report is a breaking change for Intelligence OS. Adding fields is always safe.

## 7. v1alpha1: CodeProof evaluation kinds for models and agents (proposed)

These are the contracts the "independent acceptance layer" adapters should emit, all through the envelope (mode A).
- Intelligence OS stores and gates them today, because they are ordinary records.
- What is *proposed* is the `kind` names and `detail` shapes. The router and deploy steps (Phase 1, see [VISION.md §6](VISION.md)) will read these shapes, so please keep to them or tell us what breaks.

Common fields for every kind below:

```json
"detail": {
  "spec": "intelligence.os/evidence/v1alpha1",
  "binds": { "git": {...}, "files": {...} },
  "policy": { "id": "support-release-v2", "sha256": "<sha256 of the policy file>" },
  "limitations": ["free text: what this evaluation does NOT show"]
}
```

### 7.1 `kind: "model_evaluation"`, subject `<task>/<model>`

Schema: [`schemas/model-evaluation.v1alpha1.schema.json`](../schemas/model-evaluation.v1alpha1.schema.json)

```json
{
  "source": "codeproof",
  "subject": "order-extraction/qwen-0.5b",
  "kind": "model_evaluation",
  "status": "inconclusive",
  "title": "order-extraction · qwen-0.5b · exact_match 0.86 [0.78, 0.92] vs ≥ 0.85 · n=120",
  "detail": {
    "spec": "intelligence.os/evidence/v1alpha1",
    "task": "order-extraction",
    "model": { "name": "qwen-0.5b", "sha256": "…", "provider": "local-llama", "location": "owned" },
    "dataset": { "path": "/abs/evals/order-extraction.jsonl", "sha256": "…", "n": 120, "split": "heldout" },
    "metric": { "name": "exact_match", "higher_is_better": true },
    "result": { "n": 120, "successes": 103, "errors": 0, "score": 0.858,
                "ci": { "method": "wilson", "confidence": 0.95, "low": 0.784, "high": 0.912 } },
    "threshold": { "min_score": 0.85, "min_samples": 100 },
    "cost": { "usd_per_request": 0.0, "p50_latency_ms": 410 },
    "binds": { "files": { "/abs/evals/order-extraction.jsonl": "…" } }
  }
}
```

**Verdict rule (required, so that every source agrees):**
- `pass` iff `n ≥ min_samples` **and** `ci.low ≥ min_score`.
- `fail` iff `ci.high < min_score`.
- Otherwise `inconclusive`. This covers too few samples, and an interval that straddles the threshold.

If `errors > 0`, count errored items as failures in `successes`/`n`, and report them separately.

### 7.2 `kind: "agent_contract"`, subject `agent:<name>`

Behavioural contracts over recorded agent runs: tool calls, output formats, permissions.

```json
"detail": {
  "spec": "intelligence.os/evidence/v1alpha1",
  "agent": { "name": "order-processor", "version": "1.4", "config_sha256": "…" },
  "trials": 200,
  "contracts": [
    { "id": "no-unapproved-writes", "kind": "forbidden_tool_call", "violations": 0, "max": 0 },
    { "id": "order-json-schema",    "kind": "output_schema",       "violations": 3, "max": 0 }
  ]
}
```

**Implemented in `intelos agent check`** (source `intelos`). Contracts are declared under `[[agents]]` in `intelos.toml`, so they are part of the approved policy digest. Contract kinds: `forbidden_tool_call` (`tools`), `allowed_tools` (`tools`), `max_tool_calls` (`limit`), `requires_prior` (`tool`, `prior`: e.g. a human approval before a refund) and `output_json_fields` (`fields`). `output_schema` above is reserved for full JSON Schema checks. Each contract in the record carries `violations`, `max` and up to 20 `run_ids`; the record also has `errors` and `completed`, and binds the agent config and the traces file. Runs are JSONL, one per line: `{"id", "tool_calls": [{"name", ...}], "output", "error"}`. Tool arguments are read but never stored.

- `pass` iff every contract has `violations ≤ max` and `trials ≥ min_trials` (the policy's value).
- `fail` iff any contract exceeds its `max`.
- `inconclusive` if trials were too few or the harness errored.
- Report `trials`. Zero observed violations is not zero risk, so put that sentence in `limitations`.

### 7.3 `kind: "release_policy"`, subject `release:<name>@<version>`

A roll-up that CodeProof computes from other evidence, when a policy says a release needs software verification, a model evaluation, a security check and human approval.

```json
"detail": {
  "policy": { "id": "support-release-v2", "sha256": "…" },
  "checks": [
    { "requirement": "codeproof/support-api", "status": "pass", "evidence": "ledger:#41" },
    { "requirement": "codeproof/order-extraction/qwen-0.5b", "status": "inconclusive", "evidence": "ledger:#57" },
    { "requirement": "human_approval", "status": "inconclusive", "evidence": null }
  ],
  "on_missing_evidence": "inconclusive"
}
```

Status is the fail-dominant combination of `checks`. Prefer `intelos gate` for this. Emit `release_policy` only when the policy logic lives in CodeProof and has to be auditable there.

**Policy protection** (the agent under test must not weaken its own gate):
- Put the policy file's SHA-256 in `detail.policy.sha256`, and the file itself in `binds.files`.
- Any edit then makes the evidence stale (`inconclusive`), which is visible in the hash-chained ledger.
- This makes tampering *evident*, not impossible: an agent with shell access can re-run the evaluation. Signed approvals by a separate identity are on the roadmap.

## 8. MCP tools (`intelos mcp`)

JSON-RPC 2.0 over stdio, one message per line. Protocol versions 2025-06-18, 2025-03-26 and 2024-11-05 are supported.
- Read tools: `posture{max_age?, source?}` (`source` filters entries for display; verdicts cover the whole ledger), `gate{require?: string[], max_age?}`, `query_ledger{source?,subject?,kind?,status?,limit≤200}`, `get_record{seq}`, `verify_ledger{}`.
- Write tools, which need `--allow-write`: `ingest_codeproof{path, subject?, check_proof=true}`, `ingest_neuralsurgeon{path, fail_on?}`, `record_evidence{source, subject, kind, status, title, detail?}`.
- For `record_evidence`, `payload_sha256` is the SHA-256 of the JSON-serialized arguments. An agent reports what it found just now, so §2's rule for the built-in readers applies: the same arguments twice in a row are one record (`duplicate: true`), and a result that comes back after another one is a new record.
- Ingest paths must resolve inside the workspace unless `--allow-any-path`.

## 9. Ledger guarantees an adapter can rely on

- Records are append-only. SQLite triggers abort `UPDATE` and `DELETE`.
- Each record is hash-chained:
  - `hash = SHA-256({"v":1,"prev_hash","recorded_at","source","subject","kind","status","title","payload_sha256","detail":<canonical JSON>})`
  - The first record's `prev_hash` is 64 zeros.
- `intelos verify` detects edited, removed or reordered records. It does not, on its own, detect truncation or a full rewrite: keep the printed head hash somewhere else and check against it with `--expect-head`.
- `recorded_at` is the ingest time (RFC 3339 UTC, seconds). Put the tool's own timestamp in `detail.generated_at`.

## 10. Versioning and compatibility

- **Envelope v1 is frozen.** New top-level fields would be a v2.
- `detail` shapes are versioned with `detail.spec`. Readers ignore unknown fields and treat a missing required field as `inconclusive`.
- `kind` names in §7 are reserved for the shapes above. For experiments, use a different kind (`model_evaluation.x-myexperiment`).
- Shared contracts that decide a posture group live in [`contracts/`](../contracts/README.md), with versioned schemas, real fixtures, invalid fixtures and SHA-256 pins.
- Contract tests: every adapter should ship a golden fixture. This repo will add each sibling's fixture under `tests/fixtures/<source>/` and test against it, as it already does for CodeProof and NeuralSurgeon.

## 11. Known CodeProof gaps adapter authors must design around (audit of CodeProof 0.8.0, `main` e9b76b5)

These are CodeProof-side issues, verified in the source. An adapter should not assume they are fixed.

| Gap | Effect | Where | Fix proposed in CodeProof |
|---|---|---|---|
| Test results are parsed from the stdout of a free-form `test_command` | Fake `PASSED` lines become `tested` evidence (see §6) | `src/observed.rs` | CodeProof runs the runner itself and reads a structured report (JUnit XML / pytest JSON) |
| The policy lives in the project's `codeproof.toml`. `check-proof` compares it with whatever is on disk unless `--config` is given | The agent under test can weaken its own gate | `src/artifact.rs:395-396` | `verify --policy <external>` plus `--expect-config-digest`, with the digest in the signed report |
| `confirmed` is reached if *any* linked contract passes | A trivial `GET → 200` contract confirms a requirement | `src/verifier.rs:1196-1207` | Require mutation **and** contracts, and record which oracle confirmed it |
| No JSON Schema for `report.json` | Readers rely on field names (§6) | `src/model.rs:838-877` | `schemas/report.v0.8.schema.json` with schema tests |
| Contracts are exact-match only (`http`, `cli`, `sqlite`) | No numeric thresholds, sampling or confidence intervals | `src/config.rs:174-208` | A new `eval` contract kind that emits §7.1 |
| Nothing for models or agents | §7 kinds must be produced by new code | none | `src/contracts/eval.rs`, `src/contracts/agent.rs` |
| v0.8.0 is on `main` but not tagged or released | `uses: Marioiubas/codeproof@v0.8.0`, `install.sh v0.8.0` and `cargo install --tag v0.8.0` fail; `--require-signature` needs 0.8 | README:219 | Tag and release 0.8.0 |
| Corpus figures (138 "assertionless" tests in ripgrep, 4,354 ignored returns in gson) are raw counts, not verified false positives | Precision on real repositories is unmeasured | `CHANGELOG.md:32-33` | Label a sample by hand and report precision |

## 12. Checklist for a new CodeProof adapter

- [ ] Policy, contracts and eval sets are read from an approved location outside the project under test, or bound in `binds.files`.
- [ ] Emits a valid envelope (validate against `schemas/evidence-envelope.v1.schema.json`).
- [ ] Never maps a crash, a parse failure, an empty run or a skipped integrity check to `pass`.
- [ ] `binds.git` set; `binds.files` covers the eval set, contracts and policy.
- [ ] `detail.result.n` and the threshold are reported for anything statistical, with the verdict rule from §7.1.
- [ ] `limitations` says what was not shown.
- [ ] The title starts with the tool and the verdict and fits on one line.
- [ ] A golden fixture plus `intelos ingest envelope fixture.json && intelos gate -r codeproof/<subject>` behaves as expected for pass, fail and inconclusive.
