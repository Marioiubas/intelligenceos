# Alpha 001 acceptance

**Verdict: ACCEPTED by the owner on 2026-12-31, for revision 6 of the acceptance package only.** This file reports that decision. The authoritative record is the owner's verdict in the private `noetform-assurance` repository (`alpha-001-r6/verdicts/2026-12-31.md`).

## Update, 2026-12-31: revision 6 was `ELIGIBLE`, and the owner accepted it

- **Independent run of revision 6: `ELIGIBLE`.** All 12 required cases PASS and all five cross-checks MATCH, against owner-signed pins, with no failed attempts. The reviewer was a separate session of the same kind of AI agent as the implementer, and the implementer wrote its task text.
- **The acceptance covers one build:** `intelos` at `a480c2bc…` with the other artifacts pinned for revision 6. A later commit, including this one, is not covered.
- **No human security or cryptographic review was done.** The owner waived both for Alpha 001 only.
- **The owner accepted these known limits:**
  - Everything ran on one machine, with synthetic data. No two physical machines were used.
  - A job hit by a coordinator crash can be started twice.
  - A process that leaves its process group can survive a cancel.
  - Without seccomp, the refusal by a new broker worker is not tested.
- **The reviewer listed six new weaknesses of the package,** and the owner accepted them as known issues. The verdict has the full list. These concern what the run shows:
  - `duplicate-job-attempt` miscounts coordinator crashes, and could pass without any.
  - The `LLAMA_LIBS` attacks change a list of digests, not a library.
  - The `base-gguf` check went through a proxy that re-signs TLS, so it does not prove by itself where the file came from.
  - Some Docker settings are recorded but not judged.
- **What an acceptance does not say:** that the software is free of faults, or that it is ready for production.

## The first assessment: NOT ACCEPTED (2026-12-17 to 2026-12-19)

This is the original assessment, kept as it was written. The updates say what has changed since.

The pilot ran end to end with real binaries and a real open-weight model, and most gates behaved as designed. Alpha 001 cannot be accepted, for five reasons:

1. **Acceptance is not independent.** The pilot, the acceptance suite and these results all come from one implementing agent. They are self-tests.
   - The owner holds the authoritative pins and signing keys.
   - A separate reviewer is to run the suite from the acceptance package in the owner-controlled `noetform-assurance` repository.
   - Alpha 001 stays NOT ACCEPTED until that independent run passes and the human security and cryptographic gates are met.
2. **The suite fails.** It exits 1: one FAIL and two MISSING (below).
3. **No physical workers.** Everything ran in one 4-CPU cloud container with no GPU. The two ComputeMesh workers were two OS users on that host, and both called the same model server.
4. **Unmerged integrations are in the path.** The pilot used ComputeMesh `pivot/services` (0a8c35c, unmerged). The ComputeMesh broker backend (PR #9) is unmerged and conflicting. Unmerged branches are not released features.
5. **AegisQ human reviews (P0a, P0b, G-CRYPTO, G-SEC) are outstanding.** Nothing review-gated was used, and no agent recorded a review.

Evidence is in `pilot/results/` and `acceptance/results/`. The ledger chain verifies at 25 records (head `e0e15099…`). Deviations from the pre-registered plan are in `pilot/results/DEVIATIONS.md`.

## Update, 2026-12-31: revision 5 was `NOT_ACCEPTED`, revision 6 fixes the cause

- **Independent run of revision 5: `NOT_ACCEPTED`.** 11 PASS, `binding` FAIL. All owner-signed digests matched and all five cross-checks were MATCH. The evidence is with the owner.
- **The cause was the package's instructions.** They left the suite's files writable for the programs under test on machines where container shells start with umask `0000`. `binding` found that. It then did not try its 34 altered inputs, and the 11 PASS were made without the protection they rely on.
- **This run showed no fault in `intelos` or the other programs.** It does not show that they are free of faults either.
- **Revision 6 fixes the cause** and 10 of the 12 other weaknesses that the reviewer listed, and discloses two. See `acceptance/README.md`.
- **It needs new signed pins and a new independent run.** The verdict stays NOT ACCEPTED until the owner records one. No human security or cryptographic review has been done, and no physical workers were used.

## Update, 2026-12-28: revision 4 was `ELIGIBLE`, revision 5 fixes the weaknesses found

- **Independent run of revision 4: `ELIGIBLE`.** All 12 required cases PASS and all five cross-checks MATCH, against owner-signed pins. The reviewer was again a separate session of the same kind of AI agent as the implementer. The evidence is with the owner.
- **The reviewer listed 18 weaknesses,** two of them already disclosed. None is known to have changed that result.
- **The owner's decision:** fix them before deciding.
- **Revision 5 fixes 15 and discloses 3** that this repository cannot fix. Two were real gaps in `intelos`: an evaluation still counted after the task's bar or prompt changed, and `deploy` did not check the weights file again. See `acceptance/README.md`.
- **It needs new signed pins and a new independent run.** The verdict stays NOT ACCEPTED until the owner records one. No human security or cryptographic review has been done, and no physical workers were used.

## Update, 2026-12-27: revision 3 was `ELIGIBLE`, revision 4 fixes the new weaknesses found

- **Independent run of revision 3: `ELIGIBLE`.** All 12 required cases PASS and all four cross-checks MATCH, against owner-signed pins. The reviewer was again a separate session of the same kind of AI agent as the implementer. The evidence is with the owner.
- **The reviewer listed ten new weaknesses** in the suite and the package. None changed that result.
- **The owner's decision:** fix them before accepting.
- **Revision 4 fixes them.** It changes the suite and the signed tools, so it needs new signed pins and a new independent run. See `acceptance/README.md`.
- **The verdict stays NOT ACCEPTED** until the owner records one. No human security or cryptographic review has been done, and no physical workers were used.

## Update, 2026-12-27: revision 2 was `ELIGIBLE`, revision 3 fixes the weaknesses found

- **Independent run of revision 2: `ELIGIBLE`.** All 12 required cases PASS and all four cross-checks MATCH, against owner-signed pins. The reviewer was a separate session of the same kind of AI agent as the implementer. The evidence is with the owner.
- **The reviewer listed ten weaknesses** in the suite and the package. None changed that result.
- **The owner's decision:** Alpha 001 is accepted after these weaknesses are fixed. The condition is not met by this document or by the implementing agent's own tests.
- **Revision 3 fixes them.** It changes the suite and the signed tools, so it needs new signed pins and a new independent run. See `acceptance/README.md`.
- **The verdict stays NOT ACCEPTED** until the owner records one. Item 3 above is still true: no physical workers were used.

## Update, 2026-12-27: human reviews waived by the owner

The owner has waived the human security and cryptographic reviews as conditions for accepting Alpha 001. The decision is on `main` of `noetform-assurance`, in `GOVERNANCE.md`, "Waivers". It replaces the human-review conditions in items 1 and 5 above.

- **No human security or cryptographic review of Alpha 001 has been done.** Any description of Alpha 001 must say so.
- It covers Alpha 001 only. AegisQ's own review gates (P0a, P0b, G-CRYPTO, G-SEC) still apply to AegisQ, and Alpha 001 uses nothing behind them.
- Alpha 001 stays NOT ACCEPTED until an independent run against owner-signed pins is `ELIGIBLE` and the owner records a verdict.

## Update, 2026-12-27: revision 1 was run independently, revision 2 is proposed

- **Independent run of revision 1: `NOT_ACCEPTED`.** 11 PASS, `cancelled-workload-released-1.2.1` FAIL, `isolation-unavailable-computemesh` MISSING. All owner-signed digests matched. The evidence is with the owner.
- **The rebuilt `intelos` did not match the pinned file.** The cause was the C compiler: Ubuntu had updated `gcc-13` from `13.3.0-6ubuntu2~24.04.1` to `~24.04.2`. The same source gives the pinned digest with the old package and the reviewer's digest with the new one. 21 bytes differ. Neither the source nor the pinned file was wrong, but the package did not pin the compiler.
- **Revision 2** uses the official ComputeMesh 1.6.1 release, tests lost isolation through ComputeMesh for real, and pins the build environment. See `acceptance/README.md`.
- **The verdict does not change.** Revision 2 is meant to resolve item 2 above and the ComputeMesh part of item 4, but only an independent run against owner-signed pins can show that. Items 1 and 3 are open; item 5 no longer blocks acceptance (see above). The rest of this document describes revision 1.

## Pilot (pre-registered in `pilot/PLAN.md`)

Task: extract four fields from synthetic shipment requests.

- Bar: Wilson 95% lower bound ≥ 0.80 on n ≥ 100, median latency ≤ 4 s, peak RSS ≤ 2 GiB, weights pin match.
- Selection: lowest cost per correct result, at an assumed $0.20 per host-hour.

| Candidate | Record | Accuracy [95% CI], n=120 | Median latency | Peak RSS | Cost per correct | Outcome |
|---|---|---|---|---|---|---|
| Unmodified (Qwen2.5-0.5B Q4_K_M) | #4 | 0.708 [0.622, 0.782] | 1091 ms | 767 MiB | $0.0000433 | rejected |
| Prompted (few-shot template) | #5 | 0.675 [0.587, 0.752] | 1063 ms | 769 MiB | $0.0000470 | rejected |
| **Personalized (LoRA, Q8_0)** | #6 | **0.983 [0.941, 0.995]** | **761 ms** | 1216 MiB | **$0.0000221** | **selected** |
| Broken control v1 (`-n 8`) | #7 | 0.708 [0.622, 0.782] | 1110 ms | 768 MiB | — | rejected; not actually broken (D1) |
| Broken control v2 (user message withheld) | #9 | 0.000 [0.000, 0.031] | 755 ms | 769 MiB | — | rejected; deploy refused |
| LoRA v2 (rollback subject only) | #23 | 0.917 [0.853, 0.954] | 784 ms | — | — | trained after selection (D3) |

### Step coverage

| Plan step | Result |
|---|---|
| Two physical workers | **Not done**: one host (blocker) |
| Real open-weight model service | Done: llama.cpp e1c548b6, model digest checked against Hugging Face |
| Pinned model and dataset identities | Done: `noetform.lock.yaml`. LoRA weights are pinned by digest, not distributed |
| Evaluate unmodified, prompted, personalized | Done (table above) |
| Quality, latency, memory, cost per correct | Done. Cost is a stated assumption |
| Cheapest candidate meeting requirements | Done: `qwen05-lora`, the only candidate to pass |
| Approved tasks inside security boundaries | Partly. Gateway routing obeyed `restricted` data class (`results/route.txt`), and 3 of 3 holdout requests were correct. The Sandbox broker refuses when isolation is missing. The model server itself was not sandboxed |
| Reject a deliberately failing candidate | Done with control v2 (#9). Control v1 was refused, but only because it scored below the bar |
| Deploy the accepted candidate | Done (#10) |
| Cancellation, failure recovery, rollback | Done on the alpha ComputeMesh line. Killing worker `cmw2` mid-job led to `requeued=1`, and all 4 tasks still succeeded. A cancelled job exits 2 and is recorded as failing. Promotion of v2 was refused (1 better, 9 worse, p = 0.999). v2 was deployed (#24) and rolled back (#25) |
| Verifiable evidence | Done locally: hash-chained ledger, `intelos verify` OK. Not signed: policy approvals are unsigned and labelled as an automated runner |

### Sharded evaluation on ComputeMesh

- Record #18: 120 items in 4 shards over workers `cmw1` and `cmw2`, 0.983 [0.941, 0.995]. This matches the single-process evaluation.
- Each shard attests the weights digest.
- All shards called one model server on the same host. This shows scheduling, not distributed inference.

## Acceptance suite (`acceptance/run_acceptance.sh`)

Re-run on 2026-12-18 after an external review (findings A1–A8, all fixed; see `acceptance/README.md`). Every PASS now requires a positive control that succeeded and a refusal for the specific reason under test.

**Correction:** the 2026-12-17 `isolation-unavailable` PASS was vacuous. The workspace was world-writable, so the broker refused it as `workspace_invalid` and never reached the isolation check. The case is now valid: it has a control, a private mount namespace and its own broker daemon.

| Case | Result | Evidence |
|---|---|---|
| binding | **MISSING** | no reviewer-held pins; input digests are in `run-manifest.json` and match the lock file |
| policy-substitution | PASS | control served HTTP 200; after weakening `min_score`, `serve` exited 2 ("tasks: changed t") and never bound the port |
| stale-evidence | PASS | control deploy recorded; after the dataset changed, exit 1 "evaluation #2 is stale" |
| wrong-model-identity | PASS | control deploy recorded; with a false pin under a re-approved policy, exit 1 "was of different weights" |
| unauthorized-tool-call | PASS | compliant runs pass; the forbidden call fails (exit 1), naming run r2 |
| cancelled-workload (alpha 0a8c35c) | PASS | 2 tasks seen running; cancel exit 0; both processes gone; `wait` exits 2 |
| cancelled-workload-released-1.2.1 | **FAIL** | processes are killed, but `wait` on the cancelled job exits 0 |
| duplicate-job-attempt | PASS | one job for the repeated request id; a different id makes a second job |
| invalid-artifact | PASS | copy verified first; the flipped verdict was confirmed, and `verify` names that record (exit 1); a valid envelope is accepted, an unknown field refused (exit 2) |
| isolation-unavailable (Sandbox) | PASS | control ran; with bubblewrap unusable in the namespace, exit 125 `launch_refused` (required layer); workload did not run; host binary unchanged |
| isolation-unavailable-computemesh | **MISSING** | broker backend unmerged (PR #9) |
| holdout-quality | PASS | weights equal the pilot pin and the lock (`e6c9c923…`); 0.967 [0.917, 0.987] on 120 holdout items |
| cleanup | PASS | every started process and broker daemon stopped; ports free |

Overall: 10 PASS, 1 FAIL, 2 MISSING. Exit 1.

**Packaging check (2026-12-19).** Building the acceptance package showed that two runtime inputs were not bound by `binding`:
- `broker-sandbox-shim`, which `brokerd` starts inside the sandbox;
- the shared libraries llama-server loads.

Both are now pinned (`BROKER_SHIM`, `LLAMA_LIBS`). The re-run on 2026-12-19 gave the same results as above.

The harness was also checked against faults injected on purpose, with output kept out of the repository:
- **Correct pins:** `binding` PASS.
- **One pin altered:** `binding` FAIL.
- **A pin missing:** `binding` FAIL.
- **`CMESH_MAIN` unset:** the 1.2.1 case is MISSING.
- **The wrong LoRA passed as `SELECTED_GGUF`:** `holdout-quality` FAIL and `binding` FAIL.

## What would be needed to accept

This list is from the first assessment. On 2026-12-31:

- Item 1 is done, for revision 6.
- Item 2 is done differently: since revision 2 the package uses a released ComputeMesh with the broker backend.
- Item 3 is not done. The owner accepted it as a known limit.
- Item 4 did not arise, because no AegisQ capability is in the path. AegisQ's own review gates still apply.
- Item 5 is done for this repository: its CI runs again.

1. The owner verifies and signs the pins. The independent reviewer then runs `run_review.sh` from the `noetform-assurance` package and reports `ELIGIBLE`, with its evidence. The current required cases include one known FAIL and one known MISSING (both covered by item 2 below), so an independent run today is expected to report `NOT_ACCEPTED`.
2. ComputeMesh: either fix the cancelled-job exit code in a release or lock the alpha line as released, after review. Then merge the broker backend so the MISSING case can run.
3. Run the pilot on two physical machines.
4. AegisQ reviews by named humans, if any AegisQ capability enters the path.
5. Restore GitHub-hosted CI, or run the blocked suites on the self-hosted runner.

## Limits of what was measured

- **The data is synthetic and easy.** LoRA training loss reached 0.0036. These results say nothing about real shipment text.
- **The prompted candidate did worse than the unmodified model** (0.675 vs 0.708). It was reported as measured.
- **Latency and memory come from one shared 4-vCPU container.**
