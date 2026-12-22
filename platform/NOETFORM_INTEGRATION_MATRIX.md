# Noetform integration matrix: Alpha 001

**Pins:** the revisions in [`noetform.lock.yaml`](noetform.lock.yaml).
**Written:** 2026-12-17.

Each row names a contract between two components. It says where the contract
lives, and whether data really crosses it today on the locked revisions.

**How to read it:**
- "Verified here" means the Alpha 001 campaign ran the two real binaries
  against each other.
- "Unit-tested only" means the consumer is tested with hand-written fixtures.
- "None" means nothing connects the two yet.
- An unmerged branch is named as such. It is never counted as integrated.

## Integrations

| # | Producer → consumer | Contract (owner) | Locked state | Verified here | Gaps and risks |
|---|---|---|---|---|---|
| 1 | NeuralSurgeon → IntelligenceOS | run format v1: `meta.json`, `findings.json` (NeuralSurgeon) | live on both default branches | **Yes.** `intelos train` ran NeuralSurgeon LoRA tuning on Qwen2.5-0.5B and ingested the run (pilot ledger #1, #2) | Python writes `NaN`/`Infinity`. intelos rejected them before this campaign; it now maps them to null and records `non_finite_values` (commit 07028f6). NeuralSurgeon should still write strict JSON (`allow_nan=False`) in `store.py:82`, `analysis.py:1455`, `tune/lora.py:590` |
| 2 | NeuralSurgeon → llama.cpp (serving) | merged safetensors → GGUF via `convert_hf_to_gguf.py` | works with the locked commits | **Yes.** The personalized candidate was converted to Q8_0 and served | The conversion is a pilot script step (`train_lora.py`). No component owns it |
| 3 | ComputeMesh → IntelligenceOS | `computemesh.cli/v1` (`cmesh submit --json --wait`, `wait`, `job`) | **unmerged**: ComputeMesh draft PR #8 (`pivot/services`) | **Yes**, `intelos eval --mesh` across two worker processes on one host (`pilot/results/mesh/`) | Before this campaign intelos parsed only the unversioned JSON of the superseded `claude/intelos-integration` branch. It now reads v1 and refuses unknown schemas. The released 1.2.1 has no `--json` at all, and exits 0 for a cancelled job |
| 4 | ComputeMesh → IntelligenceOS | `intelos mesh -- <cmesh args>` (exit codes) | live | **Yes**: cancelled job → nonzero → `fail` record | The verdict depends on cmesh's exit code; the 1.2.1 bug above turns a cancellation into `pass` |
| 5 | Sandbox → ComputeMesh | `broker.exec/v1` request/result | Sandbox: on main. ComputeMesh side: **unmerged** (draft PR #9, `sandbox-backend`) | **No**: PR #9 conflicts with PR #8 and is not in the lock | ComputeMesh CI skips every broker test without `CMESH_TEST_BROKER`. With a real broker (Sandbox 1893840) `broker_jobs_run_sandboxed_end_to_end` **passes** on the PR #9 branch here: outputs collected, outside writes denied, environment isolated, wrong digest never placed, timeout enforced. The broker result is deleted after each attempt. `restrictions_digest` is ignored. No silent native fallback (`worker.rs:906-925`) |
| 6 | Sandbox → CodeProof | `broker.exec/v1` | CodeProof side **unmerged** (PR #35, based on 0.26) | Its test suite only (434 tests on main, all passing; the PR suite also passes) | HTTP/SQLite contracts still run on the host in brokered mode. The broker policy digest is not pinned. Integration tests return early without `CODEPROOF_BROKER` |
| 7 | Sandbox → IntelligenceOS | `broker.evidence/v1`, `broker.exec/v1` capabilities | IntelligenceOS side **unmerged** (PR #7) | **No**: the PR is not in the lock. It was compiled and tested here at fc75aa9 (37 s, passing) | `intelos sandbox` trusts the broker's own `audit.verified` and does not pin the broker binary. Evidence is unsigned. The tests use hand-written JSON |
| 8 | CodeProof → IntelligenceOS | report 0.8.0 + `check-proof`; envelope export v1alpha1 | live on both | Unit-tested only (`src/adapters/codeproof.rs` fixtures) | The Studio register cites CodeProof 0.13.0; the code is 0.32.0. Compatibility of 0.32 reports with the adapter was not re-run against a real 0.32 report in this campaign |
| 9 | CodeProof (gate) → release decision | `codeproof gate` with policy digest, protected paths, approvals v2 | live (CLI) | **No** | Pins are optional (warnings only) unless `--policy-digest` and `--diff` are given. Key roles wait for 0.33 |
| 10 | AegisQ → IntelligenceOS Studio | `aegisq-report.v1` (`AEGISQ_REPORT` bridge) | live, read-only | Unit-tested only | `normalizeAegisq` checks no `schema_version` and back-fills missing fields. The Studio probe and policy shapes match no AegisQ output |
| 11 | AegisQ → Sandbox | external restriction overlay (ADR-052) | Sandbox side on main; **no producer** | **No** | The AegisQ export is review-gated (P0a, G-CRYPTO) |
| 12 | AegisQ → gateway (DLP, pseudonymisation, vault, signed ledger) | design documents only | **design-only, review-gated** | **No** | No code exists on any branch |
| 13 | IntelligenceOS → Studio | control API `/api/v1/*` | live | **Yes**: Playwright against a real `intelos api` | Studio is not built or tested in CI (the CI runs `cargo` only) |
| 14 | Agent traces → IntelligenceOS | `intelos agent check` (`agent_contract`) | **unmerged** (PR #8) | **Yes**: adversarial case `unauthorized-tool-call` | Semantics differ from CodeProof's `eval agent`: glob vs exact match, errored runs, embedded vs whole-output JSON, no `max_tool_calls` |
| 15 | Chronos → any | none (text traces and CSV only) | research | **No** | There is no JSON and no API. The Rust port has never run in CI (billing block) |
| 16 | Constellation → ComputeMesh | `constellation-topology-probe/1` (Windows) | research, frozen | **No** | The validator is specific to one bench. G1 benches are not built |

## Shared contract names (context2 §12)

Only four of the names have real implementations, and two of those mean
something different from §12:

| §12 name | Status |
|---|---|
| ModelSpec | Exists in intelos `spec.rs`. It is narrower than §12: name, provider, upstream, weights, sha256, license and base. The pilot needed a serving-template digest it could not hold (see the pilot README) |
| PolicySpec | Exists in intelos, but as the **routing** policy, not §12's identity/expiry policy. AegisQ `aegisq-policy.v2` is a separate schema |
| ArtifactRef, AuditEvent | Exist in Sandbox (`execspec`, `audit`) |
| WorkloadSpec | The closest is Sandbox `broker.exec/v1` ExecutionRequest |
| DatasetSpec, NodeSpec, ExecutionGrant, InterventionSpec, EvidenceReport, DeploymentSpec, SimulationScenario, SimulationEvidence | None |

## What changed in this campaign

1. **intelos reads `computemesh.cli/v1`** (row 3). Before, a v1 document was
   rejected as "printed no job".
2. **intelos ingests NeuralSurgeon runs that hold non-finite numbers**
   (row 1). Before, a diverged run, which is the run most worth recording,
   could not be ingested at all.
3. **Pinned identities across the pilot.** Every artifact in the pilot has a
   recorded digest: the model weights (Hugging Face LFS ids checked), the
   dataset, the serving template and the LoRA output.
4. **Findings recorded, not fixed** (other repositories are read-only here):
   - ComputeMesh 1.2.1 `wait` exits 0 on a cancelled job (fixed on the unmerged alpha line, which exits 2).
   - ComputeMesh `attempts` is not incremented on a requeue after a worker leaves.
   - intelos evidence binds absolute dataset paths, so a relocated workspace is checked against the original files.
