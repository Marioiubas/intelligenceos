# Roadmap

What exists, what is next, and what each engine needs in order for Intelligence OS to rely on it. The engine items come from a read-only audit of each repository on 2026-12-08. File references are to those repositories. The Alpha 001 campaign (2026-12-17) re-audited every engine: current versions, test results and blockers are in [platform/NOETFORM_PLATFORM_STATUS.md](../platform/NOETFORM_PLATFORM_STATUS.md), and items below that it found outdated are marked.

## Built (this repository)

| Area | State |
|---|---|
| Evidence ledger | Hash-chained SQLite, canonical JSON, triggers block UPDATE/DELETE, `verify` |
| Posture and gates | 3-state verdict, `max_age`, `binds.git` and `binds.files` staleness, `gate` exit 0/1/3 |
| Adapters | CodeProof (runs `check-proof`; approved config and required signature supported), NeuralSurgeon, ComputeMesh (wraps `cmesh`), generic envelope v1 |
| MCP | Read-only by default; the agent cannot choose the CodeProof approved config |
| Model registry | Providers with locations, models with weight pins and licenses |
| Evaluations | Pinned JSONL datasets, three metrics, Wilson intervals, `model_evaluation` evidence |
| Router and gateway | OpenAI-compatible; data-class policy; fail closed; streaming; audit with no content; token auth |
| Deployments | Aliases that need passing evidence; rollback re-checks |
| Usage | Owned share, refusals, cost |
| Signed policy | Policy digest, `policy approve` (optionally Ed25519-signed), gateway refuses an unapproved policy, digest recorded with every evaluation and deployment |
| Personalization loop | `train` (contamination check, lineage, NeuralSurgeon verdict) and `promote` (paired exact McNemar test) |
| Control-plane API | `intelos api`: CLI-identical reads, deploy and rollback over HTTP with the same checks, separate operator token, read-only without it, per-day usage ([CONTROL_API.md](CONTROL_API.md)) |
| Agent contracts | `agent check`: `[[agents]]` contracts in the approved policy, checked over recorded runs (JSONL); `agent_contract` evidence per INTEGRATION_SPEC §7.2, bound to the agent config and the traces; gate with `intelos/agent:<name>`; shown on the Studio Agents page (demo and live) |
| Evaluation on ComputeMesh | `eval --mesh --shards N`, merged into one record, weights attested per worker |

## Next, in order

1. **Frontier comparison on the example tasks.** Run the same datasets through a cheap frontier API with its best prompt, and publish cost per correct answer. Needs an API key. [PUBLIC_BENCHMARKS.md](PUBLIC_BENCHMARKS.md) summarises what public leaderboards already say and why they do not replace this.
2. **Agent contracts in CodeProof.** `intelos agent check` covers recorded traces today. Next: a harness that drives the agent on a pinned task set (so `min_trials` means held-out runs, not whatever was recorded), argument-level contracts, and the same checks emitted by CodeProof so the acceptance layer stays independent of the agent's operator.
3. **Multi-machine ComputeMesh evidence.** The mesh evaluation has run on one host with two workers and two model servers; next is two real machines with a 7B model.
4. **AegisQ in the gateway path.** A hybrid post-quantum TLS check on confidential providers, and a CBOM per deployment, once AegisQ has had its review.
5. **Team:** ledger sync, dashboard, SSO. This waits until the pilot shows what customers use.

## What each engine needs

### CodeProof (audited at 0.8.0; now 0.32.0, tagged v0.32.0)

1. **Tag and release v0.8.0.** *Done: tags v0.8.0 to v0.32.0 exist. Whether items 2 to 6 are fixed in 0.32 has not been re-checked.* The Action, `install.sh` and `cargo install --tag v0.8.0` in the README all point at a tag that does not exist.
2. **Policy outside the repository.** `check-proof` should take an expected config digest. Intelos already passes `--config <approved>` as a workaround; config_fresh compares only with the config on disk (`artifact.rs:395`).
3. **Own the test runner.** A `test_command` that prints `... PASSED` makes a requirement `tested` without running anything. This was reproduced. Parse JUnit or JSON reports, not stdout.
4. **Publish a JSON Schema** for `report.json` and `check-proof --format json`.
5. **`confirmed` should need mutation evidence *and* contracts.** Today either is enough (`verifier.rs:1196`).
6. **An evaluation contract kind:** metrics JSON with thresholds, n and confidence. This lets CodeProof gate models the way intelos does.

### ComputeMesh (audited at 1.2.0; main is 1.2.1)

1. ~~**Bug: a user cancel exits 0.**~~ Fixed on branch `claude/intelos-integration`: exit 0 only when the job state is `succeeded`. Needs a release.
2. ~~**`--json`** on submit, job and wait.~~ Done on the same branch; intelos's mesh evaluation uses it. `status --json` is still open.
3. **A slim `computemesh-client` crate**, without the coordinator and rusqlite.
4. **A service job kind** for model servers: restart policy, health probe and ports.
5. **Worker telemetry:** GPU utilization, VRAM and temperature.
6. **Enforced resource limits** (cgroups) and scoped admin tokens. Without them every worker trusts every job.
7. **Multi-machine evidence.** Every recorded test ran on one machine (`docs/V1.1_TEST_REPORT.md`).

### NeuralSurgeon (0.1.0.dev0, not on PyPI)

1. **Freeze `TrainJobSpec` and `TrainingReport` schemas,** and add `check --json`.
2. **Base model loader and dataset versioning** (PERSONALIZATION.md T1 and T4).
3. **LoRA adapters** (T2) with safetensors output and an overfitting detector. None of this exists yet.
4. **Adapter registry and lineage** (T5), so intelos can pin `base weights + adapter`.
5. **GPU overhead measurement.** The published numbers are CPU only: +6% in light mode, +40–74% in standard mode.
6. **Publish to PyPI.**

### AegisQ (1.0.0-rc.1, private, tagged v1.0.0-rc.1)

1. **Independent review before going public.** `docs/REVIEW_STATUS.md` says nothing has been reviewed.
2. **Fix CI** (blocked by account billing).
3. **Emit a `pass|fail|inconclusive` outcome with coverage.** Recall outside Rust is 0.06–0.14, so "no findings" must not read as safe.
4. **Per-target probe outcomes.** An unreachable probe exits 0 with no findings today (`aegisq-probe/src/lib.rs:81`).
5. **Document the AI-egress gateway as a separate product concept from the hybrid-TLS gateway** on the AegisQ roadmap.

## Known limitations of intelos itself

- With ComputeMesh 1.2.0 as released, the adapter records a user-cancelled job as `pass`. Use `cmesh` from the integration branch until it is released.
- The gateway enforces policy only for traffic routed through it (see [THREAT_MODEL.md](THREAT_MODEL.md)).
- Evaluations are single-turn chat. There is no tool-use or multi-turn evaluation yet.
- The demos use one CPU-only 0.5B model on synthetic data.
- The policy trust root is whoever holds the signing key and the list of trusted public keys given to `serve`. Key rotation and multi-party approval are not implemented.
