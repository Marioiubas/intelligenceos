# Alpha 001 acceptance

**Verdict: NOT ACCEPTED.**

The pilot ran end to end with real binaries and a real open-weight model, and most gates behaved as designed. Alpha 001 cannot be accepted, for five reasons:

1. **Acceptance is not independent.** The pilot, the acceptance suite and these results all come from one implementing agent. They are self-tests until someone else reviews `acceptance/`, pins its digest and runs it (see `acceptance/README.md`).
2. **The suite fails.** It exits 1: one FAIL and one MISSING (below).
3. **No physical workers.** Everything ran in one 4-CPU cloud container with no GPU. The two ComputeMesh workers were two OS users on that host, and both called the same model server.
4. **Unmerged integrations are in the path.** The pilot used ComputeMesh `pivot/services` (0a8c35c, unmerged). The ComputeMesh broker backend (PR #9) is unmerged and conflicting. Unmerged branches are not released features.
5. **AegisQ human reviews (P0a, P0b, G-CRYPTO, G-SEC) are outstanding.** Nothing review-gated was used, and no agent recorded a review.

Evidence is in `pilot/results/` and `acceptance/results/`. The ledger chain verifies at 25 records (head `e0e15099…`). Deviations from the pre-registered plan are in `pilot/results/DEVIATIONS.md`.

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

| Case | Result | Evidence |
|---|---|---|
| stale-evidence | PASS | deploy refused: evaluation is stale, bound input changed |
| wrong-model-identity | PASS | deploy refused under an approved policy: evaluated weights differ from the pin |
| policy-substitution | PASS | gateway did not serve; `policy status` NOT APPROVED (policy changed) |
| unauthorized-tool-call | PASS | `agent check` exit 1, violating run named |
| cancelled-workload (alpha 0a8c35c) | PASS | `wait` exits 2 |
| cancelled-workload-released-1.2.1 | **FAIL** | `wait` on a cancelled job exits 0 |
| duplicate-job-attempt | PASS | one job for two submissions with one request id |
| invalid-artifact | PASS | tampered ledger fails `verify` (exit 1); envelope with an unknown field refused |
| isolation-unavailable (Sandbox) | PASS | broker exit 125, state `refused`; workload did not run |
| isolation-unavailable-computemesh | **MISSING** | broker backend unmerged (PR #9) |
| holdout-quality | PASS | selected weights on the 120-item holdout set: 0.967 [0.917, 0.987] |

Overall: 9 PASS, 1 FAIL, 1 MISSING. Exit 1.

## What would be needed to accept

1. Someone other than the implementer reviews `acceptance/`, pins `CONTRACTS.sha256`, holds the keys and reruns the suite.
2. ComputeMesh: either fix the cancelled-job exit code in a release or lock the alpha line as released, after review. Then merge the broker backend so the MISSING case can run.
3. Run the pilot on two physical machines.
4. AegisQ reviews by named humans, if any AegisQ capability enters the path.
5. Restore GitHub-hosted CI, or run the blocked suites on the self-hosted runner.

## Limits of what was measured

- **The data is synthetic and easy.** LoRA training loss reached 0.0036. These results say nothing about real shipment text.
- **The prompted candidate did worse than the unmodified model** (0.675 vs 0.708). It was reported as measured.
- **Latency and memory come from one shared 4-vCPU container.**
