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
| `source` | string | Tool name. `[a-z0-9_.-]{1,64}`. Well-known names: `codeproof`, `neuralsurgeon`, `computemesh`, `aegisq`, `manual`. |
| `subject` | string | What the evidence is about. Must not be empty or whitespace. May contain `/` (see §4). |
| `kind` | string | Kind of evidence within the source. `[a-z0-9_.-]{1,64}`. |
| `status` | string | Exactly `pass`, `fail`, `inconclusive` or `info`. The CLI accepts aliases; the envelope does not. |
| `title` | string | One line, shown in `status`, `log` and gate output. |
| `detail` | any JSON | Optional; defaults to `{}`. Kept verbatim, canonicalized (keys sorted) for hashing. |

**Unknown top-level fields are rejected.** Put everything else in `detail`.

**Idempotency.** A record is unique on `(source, subject, kind, payload_sha256)`.
- For an envelope, `payload_sha256` = SHA-256 of the raw envelope bytes. Re-ingesting the same bytes returns the existing record (`already recorded as #N`) and appends nothing.
- Two genuinely different runs that happen to produce identical output would be deduplicated. If that matters, put a run id or timestamp in `detail`.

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

## 4. Subjects, requirements and gates

- **Posture** takes the newest non-`info` record per `(source, subject, kind)` and applies staleness (§5).
  - The overall verdict is fail-dominant: any fail → fail; otherwise any inconclusive → inconclusive; otherwise pass.
  - An empty ledger is `inconclusive`.
- **Gate requirement** syntax is `SOURCE` or `SOURCE/SUBJECT`. The split is at the **first** `/`, so `codeproof/order-extraction/qwen-0.5b` means source `codeproof` and subject `order-extraction/qwen-0.5b`.
  - Every matching posture entry must be effectively `pass`.
  - No match is `inconclusive` ("no evidence").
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

1. it is older than `max_age` (from `intelos.toml [posture] max_age` or `--max-age`); **implemented**
2. the built-in CodeProof reader's `detail.git_commit` ≠ the current `HEAD` of `detail.root_path`; **implemented** (source `codeproof` only)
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
  - Skipped with `--no-git`.
- **`files`:** stale when a file's SHA-256 changed, or the file is missing.
  - Use absolute paths.
  - Bind what the verdict depends on: the evaluation dataset, the model weights, the policy file.
  - Hashing happens on every posture computation, so prefer small files. A model-weight digest should be computed once and bound through a small manifest, not by re-hashing gigabytes on every `intelos status`.

**Recommendation for every CodeProof adapter:** always emit `binds.git`. Also emit `binds.files` for anything an agent could edit to weaken the verdict: tests, contracts, policies and eval sets.

## 6. What the built-in CodeProof reader relies on (mode C)

`intelos ingest codeproof <dir|report.json>` reads `.codeproof/report.json` (CodeProof report schema 0.4 and later; the tested fixture is 0.8.0). It reads by field name and ignores everything else.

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

**Integrity:**
- By default Intelligence OS runs `codeproof --color never check-proof <project> [--verify-key K]`.
- A non-zero exit combines the status with `inconclusive` and appends "· check-proof failed".
- `--no-check-proof` records "· integrity not checked".
- The binary path comes from `$INTELOS_CODEPROOF`, falling back to `codeproof` on `PATH`.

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
- Read tools: `posture{max_age?}`, `gate{require?: string[], max_age?}`, `query_ledger{source?,subject?,kind?,status?,limit≤200}`, `get_record{seq}`, `verify_ledger{}`.
- Write tools, which need `--allow-write`: `ingest_codeproof{path, subject?, check_proof=true}`, `ingest_neuralsurgeon{path, fail_on?}`, `record_evidence{source, subject, kind, status, title, detail?}`.
- For `record_evidence`, `payload_sha256` is the SHA-256 of the JSON-serialized arguments.
- Ingest paths must resolve inside the workspace unless `--allow-any-path`.

## 9. Ledger guarantees an adapter can rely on

- Records are append-only. SQLite triggers abort `UPDATE` and `DELETE`.
- Each record is hash-chained:
  - `hash = SHA-256({"v":1,"prev_hash","recorded_at","source","subject","kind","status","title","payload_sha256","detail":<canonical JSON>})`
  - The first record's `prev_hash` is 64 zeros.
- `intelos verify` detects edited, removed or reordered records. It does not, on its own, detect truncation or a full rewrite: keep the printed head hash somewhere else.
- `recorded_at` is the ingest time (RFC 3339 UTC, seconds). Put the tool's own timestamp in `detail.generated_at`.

## 10. Versioning and compatibility

- **Envelope v1 is frozen.** New top-level fields would be a v2.
- `detail` shapes are versioned with `detail.spec`. Readers ignore unknown fields and treat a missing required field as `inconclusive`.
- `kind` names in §7 are reserved for the shapes above. For experiments, use a different kind (`model_evaluation.x-myexperiment`).
- Contract tests: every adapter should ship a golden fixture. This repo will add each sibling's fixture under `tests/fixtures/<source>/` and test against it, as it already does for CodeProof and NeuralSurgeon.

## 11. Checklist for a new CodeProof adapter

- [ ] Emits a valid envelope (validate against `schemas/evidence-envelope.v1.schema.json`).
- [ ] Never maps a crash, a parse failure, an empty run or a skipped integrity check to `pass`.
- [ ] `binds.git` set; `binds.files` covers the eval set, contracts and policy.
- [ ] `detail.result.n` and the threshold are reported for anything statistical, with the verdict rule from §7.1.
- [ ] `limitations` says what was not shown.
- [ ] The title starts with the tool and the verdict and fits on one line.
- [ ] A golden fixture plus `intelos ingest envelope fixture.json && intelos gate -r codeproof/<subject>` behaves as expected for pass, fail and inconclusive.
