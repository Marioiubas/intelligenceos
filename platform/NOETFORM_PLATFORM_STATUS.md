# Noetform platform status: Alpha 001

**Written:** 2026-12-17. The verdict and the "Independent acceptance" blocker were updated on 2026-12-31. The rest describes the state in the week it was written.
**Revisions:** pinned in [`noetform.lock.yaml`](noetform.lock.yaml).
**Integration contracts:** [`NOETFORM_INTEGRATION_MATRIX.md`](NOETFORM_INTEGRATION_MATRIX.md).
**Pilot and acceptance results:** [`ALPHA_001_ACCEPTANCE.md`](ALPHA_001_ACCEPTANCE.md).

**Verdict: the owner accepted Alpha 001 on 2026-12-31, for revision 6 of the acceptance package only.**
- An independent run against owner-signed pins reported `ELIGIBLE` the same day. The reviewer was a separate session of the same kind of AI agent as the implementer.
- No human security or cryptographic review was done. The owner waived both for this release only.
- Everything ran on one host with synthetic data. Placement on two machines is still not demonstrated.
- Details and known limits are in [`ALPHA_001_ACCEPTANCE.md`](ALPHA_001_ACCEPTANCE.md).

## How this was established

Every statement below comes from one of three sources:
- source at the locked commit;
- a command run in this campaign, with its log kept;
- the repository's own CI record.

Claims made only in a repository's documentation are marked **[docs]**. The test runs were made in one cloud container:
- 4 vCPU, 15 GB RAM, no GPU;
- Linux 6.18, Rust stable;
- `bubblewrap` and `sqlite3` installed for the second runs.

## Component state

| Component | Locked revision | Released? | Tests run here | CI on GitHub | Maturity for Alpha 001 |
|---|---|---|---|---|---|
| IntelligenceOS | default `cc06e28`, Alpha work on PR #8 | no tags | 90 Rust tests pass on PR #8 (fmt and clippy clean); Studio Playwright 51 pass | Self-hosted runner green at `8234978`; PR #7 never built (billing) | Ledger, eval, deploy, rollback, gateway, control API: **live**. Agent contracts: unmerged |
| ComputeMesh | released `4108eea` (v1.2.1); Alpha uses `0a8c35c` (draft PR #8) | v1.2.1 | main 279/279; pivot/services 304/304; sandbox-backend 292/292, **but its broker tests skip without a broker** | green at the pinned commits | Batch jobs: **live**. `--json`, services and llama.cpp runtime: **experimental (unmerged)**. Broker backend: **experimental (unmerged)** |
| Sandbox | `1893840` (main, 0.1.0) | no tags | Without bwrap: every sandboxed case **refused** (fail closed, exit 125). With bwrap: **485 passed, 4 failed**: 2 from this container's global git commit-signing hook, 1 because the tests run as root here, 1 not diagnosed | green at `1893840` (49464808106) | `broker exec` / `broker.exec/v1`: **bridge**. Linux isolation: **live**. Evidence export: **bridge**, unsigned |
| CodeProof | `b704fd1` (v0.32.0 = main code) | v0.32.0 | main **434/434** | main green; run 50157280514 failed on macOS (non-deterministic) | Reports, signing, gate: **live**. Brokered execution: **review-gated** (PR #35; its suite passes 334/334 here) |
| NeuralSurgeon | `ccb263f` (main, 0.1.0.dev0) | no | used for real in the pilot: LoRA on Qwen2.5-0.5B, 45 steps, no findings | green (213 passed, 2 skipped) | Recorder, diagnosis, LoRA tuning: **live (library/CLI)**. Personalization research: **experimental** (study 2 failed its own rule) |
| AegisQ | `bb412bc` (release/1.0, v1.0.0-rc.1) | pre-release | dev/2.x `a7631a2`: 982/982 | dev/2.x self-hosted last failed on a full disk and a macOS probe test; Perf and Fuzz billing-blocked | Scan, CBOM, SARIF, policy check: **bridge, unreviewed**. Signing: **review-gated**. Gateway, DLP, vault, signed ledger: **design-only, review-gated** |
| Chronos | `441e6fb` (R21, branch) | no | Rust 442/442 | **Never run in CI**: billing block since 2026-12-14 | **Research only**; no machine interface |
| Constellation | `e17169a` | no | not run (by its ground rules) | none configured | **Design-only** for Noetform; benches not built |

### Correcting the record

The Studio register, the ROADMAP and `context2.md` disagree with the source in these places:

| Claim | Fact at the locked revisions | Fixed where |
|---|---|---|
| CodeProof is 0.13.0 (Studio), 0.8.0 / v0.7.1 (ROADMAP) | 0.32.0, tagged | Studio register updated in this campaign |
| AegisQ is untagged (ROADMAP) | `v1.0.0-rc.1` exists | ROADMAP updated |
| `mesh-connect` is live | It renders a command; no engine response backs it | register: bridge |
| `mesh-workers` is bridge | It shows demonstration data only | register: design-only |
| `mesh-jobs` is bridge on `job --json` | `--json` exists only on unmerged branches | register basis reworded |
| `agent-contracts` is live | It exists only on PR #8 | register basis says "on PR #8" |
| Register counts 12/7/2/8/3 (context2) | 15/7/2/8/3 on PR #8 before this campaign | counted by `pnpm gen:matrix` |
| Chronos CI cause "unknown" (context2) | GitHub billing block: 0 steps run, with the billing annotation | — |
| AegisQ dev/2.x at 37622d3 (context2) | a7631a2, 30 commits later, with the AQ-01..AQ-16 work, all unreviewed | — |

## What works end to end (measured)

These ran in this campaign. Details and logs are in `ALPHA_001_ACCEPTANCE.md` and `pilot/results/`.

1. **Real model service.**
   - Qwen2.5-0.5B-Instruct Q4_K_M, digest checked against Hugging Face, served by llama.cpp at a pinned commit.
2. **Personalization with diagnosis.**
   - `intelos train` ran NeuralSurgeon's LoRA trainer on 400 synthetic examples, after checking they do not overlap the evaluation set.
   - It recorded NeuralSurgeon's diagnosis and the lineage.
   - The merged model was converted to GGUF and pinned by digest.
3. **Evaluation of four candidates**: unmodified, prompted, personalized and a deliberately broken control.
   - Quality, latency, peak memory and cost per correct answer were all measured (n=120 each).
   - The selection rule was committed before the first measurement.
   - Measured: base 0.708 [0.622, 0.782]; prompted 0.675 [0.587, 0.752]; LoRA 0.983 [0.941, 0.995] at 761 ms median and 1216 MiB peak RSS; broken control 0.000. Only the LoRA candidate met the bar.
   - The first broken control (`-n 8`) was not broken; see `pilot/results/DEVIATIONS.md`.
4. **Gated deployment.**
   - The selected candidate was deployed.
   - The broken control was refused by the deployment gate.
   - Requests ran through the gateway.
   - Rollback restored the previous deployment.
5. **ComputeMesh.**
   - A sharded evaluation ran across two worker processes, each under its own OS user.
   - Killing a worker mid-job left the job to finish on the other (the coordinator logged `requeued=1`).
   - On the alpha build (`pivot/services`), a cancelled job exits nonzero (2), and intelos records it as a failure. **On released 1.2.1, `wait` on a cancelled job exits 0** (acceptance case FAIL).
   - A repeated request id returns the same job.
6. **Fail-closed isolation.**
   - With bubblewrap unusable (hidden in a private mount namespace), the Sandbox broker refuses the workload (exit 125, `launch_refused`), after a control in which the same request runs.
   - An earlier version of this check passed for the wrong reason (a world-writable workspace); see `acceptance/README.md`.
   - The workload does not run.

## Blockers

| Blocker | Effect | Who can clear it |
|---|---|---|
| No two physical workers or GPU in this campaign | Placement across machines and GPU serving are not demonstrated. Everything ran on one host | The owner provides two machines (ROADMAP next #3) |
| GitHub billing block on hosted runners | Chronos, AegisQ Perf/Fuzz and IntelligenceOS PR #7 have no CI. The Chronos Rust port has never been CI-verified | The account owner |
| Independent acceptance | **Cleared on 2026-12-31** for revision 6: owner-signed pins, an independent run, and the owner's verdict. The results in `acceptance/results/` are still self-tests | Done |
| AegisQ human reviews (P0a, P0b, G-CRYPTO, G-SEC) | Nothing review-gated is used. The gateway has no DLP or pseudonymisation | Named human reviewers; an agent must not record these |
| Unmerged integrations | ComputeMesh `--json`/services (PR #8) and broker backend (PR #9, conflicting), CodeProof brokered execution (PR #35), IntelligenceOS Sandbox import (PR #7) and agent contracts (PR #8) | Review and merge by the owner |

## Known limitations

- **Synthetic data.**
  - The logistics task is generated from templates. The personalized model's very low training loss (0.0036) shows that the task is easy to learn.
  - High accuracy here says nothing about real shipment text.
- **One host.**
  - Latency and memory were measured on a shared 4-vCPU container.
  - Two workers on one host share the model server and the CPU.
- **Cost is a stated assumption.** Cost per correct result uses host time at an assumed $0.20/hour, for comparing candidates only.
- **The serving prompt is outside the model identity.**
  - The prompted candidate's template is pinned by the pilot script, not by intelos: `ModelSpec` has no field for it.
- **Unsigned evidence.**
  - The intelos ledger is a local hash chain. Sandbox evidence is unsigned and self-reported.
  - Policy approval in the pilot is unsigned and recorded as an automated runner, not a person.
- **CI coverage.**
  - IntelligenceOS CI runs no frontend checks.
  - ComputeMesh CI skips broker tests.
  - CodeProof PR #35's broker tests return early without a broker.
- **Evidence binds absolute paths.**
  - An evaluation record binds its dataset by absolute path. Copy a workspace elsewhere and the staleness check still reads the original files.
- **ComputeMesh `attempts` hides requeues.**
  - A task requeued because its worker left keeps `attempts` unchanged. The only evidence is the coordinator log line `worker left … requeued=N`.
- **llama-server ignores `-n` when the request sets `max_tokens`.**
  - A control that relies on the server flag alone is not a control.
- **Prompting did not help.** The few-shot template scored below the unmodified model (0.675 vs 0.708), with three times the prompt tokens.
