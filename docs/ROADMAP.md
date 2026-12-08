# Roadmap

What exists, what is next, and what each engine needs in order for Intelligence OS to rely on it. The engine items come from a read-only audit of each repository on 2026-12-08. File references are to those repositories.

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

## Next, in order

1. **Frontier comparison on the order-extraction example.** This puts the economics claim on measured numbers: cost per correct extraction for owned vs external.
2. **Signed policy.** Record a digest of `intelos.toml` in the ledger with each evaluation and deployment. The gateway refuses to start on an unrecorded policy.
3. **Evaluation on ComputeMesh.** Shard `intelos eval` items across workers, so evaluating a 7B model is practical on a few workstations. This needs ComputeMesh items 1–3 below.
4. **Personalization loop.** Run a NeuralSurgeon LoRA job, then a training report, then `intelos eval`, then deploy only if it beats the current model. This needs NeuralSurgeon items 1–4.
5. **Agent contracts** (`agent_contract` evidence kind, already specified in INTEGRATION_SPEC §7.2): CodeProof checks of agent traces.
6. **AegisQ in the gateway path.** A hybrid post-quantum TLS check on confidential providers, and a CBOM per deployment, once AegisQ has had its review.
7. **Team:** ledger sync, dashboard, SSO. This waits until the pilot shows what customers use.

## What each engine needs

### CodeProof (0.8.0 on main, latest tag v0.7.1)

1. **Tag and release v0.8.0.** The Action, `install.sh` and `cargo install --tag v0.8.0` in the README all point at a tag that does not exist.
2. **Policy outside the repository.** `check-proof` should take an expected config digest. Intelos already passes `--config <approved>` as a workaround; config_fresh compares only with the config on disk (`artifact.rs:395`).
3. **Own the test runner.** A `test_command` that prints `... PASSED` makes a requirement `tested` without running anything. This was reproduced. Parse JUnit or JSON reports, not stdout.
4. **Publish a JSON Schema** for `report.json` and `check-proof --format json`.
5. **`confirmed` should need mutation evidence *and* contracts.** Today either is enough (`verifier.rs:1196`).
6. **An evaluation contract kind:** metrics JSON with thresholds, n and confidence. This lets CodeProof gate models the way intelos does.

### ComputeMesh (1.2.0)

1. **Bug: a user cancel exits 0.** `exit_code()` in `src/bin/cmesh.rs:1087` returns 2 only for failures or a cancel reason. As a result, intelos records a cancelled job as `pass`. **This affects intelos today.**
2. **`--json` / NDJSON** on submit, status, job and wait. Intelos currently scrapes `submitted job N` text.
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

### AegisQ (1.0.0-rc.1, private, untagged)

1. **Independent review before going public.** `docs/REVIEW_STATUS.md` says nothing has been reviewed.
2. **Fix CI** (blocked by account billing).
3. **Emit a `pass|fail|inconclusive` outcome with coverage.** Recall outside Rust is 0.06–0.14, so "no findings" must not read as safe.
4. **Per-target probe outcomes.** An unreachable probe exits 0 with no findings today (`aegisq-probe/src/lib.rs:81`).
5. **Document the AI-egress gateway as a separate product concept from the hybrid-TLS gateway** on the AegisQ roadmap.

## Known limitations of intelos itself

- The ComputeMesh adapter inherits the cancel bug above. It can be fixed only properly on the ComputeMesh side.
- The gateway enforces policy only for traffic routed through it (see [THREAT_MODEL.md](THREAT_MODEL.md)).
- Evaluations are single-turn chat. There is no tool-use or multi-turn evaluation yet.
- The demo's only real model is CPU-only and 0.5B, run on synthetic data.
