# Alpha 001 launch demonstration script

Every number below was measured in the Alpha 001 pilot and is in `pilot/results/` or the ledger. Say only what is here.

Do not describe this as a multi-machine, GPU or production deployment. It ran on one 4-CPU host, on synthetic data, and it is **not accepted** (`ALPHA_001_ACCEPTANCE.md`).

Running time is about 10 minutes, using pre-recorded results. A live rerun of the evaluations takes about an hour on 4 CPUs.

## 1. The problem (1 min)

"A team wants a small model to pull four fields out of shipment requests: origin, destination, weight, priority. Which model should they run, and how do they know it is still the one they tested?"

## 2. Pinned identities (1 min)

Show `noetform.lock.yaml`.

- Every component is pinned by full commit.
- The base model is pinned by sha256, and the digest matches Hugging Face's LFS object id.
- The dataset is pinned by digest: 400 train, 120 eval, 120 holdout.

Say: "The data is synthetic, generated from templates by a fixed-seed script."

## 3. The rule before the results (1 min)

Show `pilot/PLAN.md` and its commit (4a0ac0f), which comes before any measurement.

- The bar: 95% lower bound ≥ 0.80 on at least 100 items.
- The selection: cheapest per correct result.

## 4. Three candidates and a control (2 min)

Show `pilot/results/selection.txt`.

- **Unmodified:** 0.708. It fails.
- **Prompted with examples:** 0.675. It fails, and does *worse* than unmodified. Say so.
- **Personalized with LoRA**, trained and diagnosed by NeuralSurgeon: 0.983 [0.941, 0.995], 761 ms median, 1.2 GiB peak.
  - It is the only candidate to pass, and also the cheapest per correct answer ($0.0000221 at an assumed $0.20 per host-hour).
- **Deliberately broken control:** 0.000.

Be candid: "Our first broken control was not broken. llama-server lets the request override the flag we used. We replaced it and kept both records." (`pilot/results/DEVIATIONS.md`, D1.)

## 5. The gate (1 min)

Show `pilot/results/deploy-qwen05-broken-v2.txt`: deployment refused.

Then show `pilot/results/deploy.txt` and `route.txt`: the selected model deploys, and restricted-class requests route only to it. 3 of 3 holdout requests through the gateway were correct.

## 6. Work on ComputeMesh (2 min)

Show `pilot/results/mesh/mesh.log` and `eval-mesh.txt`.

- **Sharding:** 120 items in 4 shards across two workers, the same 0.983.
- **Worker loss:** one worker was killed mid-job. The coordinator requeued its task and the job still succeeded.
- **Cancellation:** a cancelled job exits nonzero and is recorded as a failure.

Say: "Both workers were on one host and shared one model server."

## 7. Rollback (1 min)

Show `pilot/results/promote-v2.txt`.

- A second LoRA scored 0.917, and promotion was refused: 1 better, 9 worse, p = 0.999.
- We then deployed it anyway and rolled back (`deployments-after-rollback.txt`, records #24 and #25).

## 8. Trying to break it (1 min)

Show `acceptance/results/acceptance.tsv`.

- Refused: stale evidence, swapped weights, edited policy, a forbidden tool call, duplicate submission, a tampered ledger, missing isolation.
- One real defect: released ComputeMesh 1.2.1 reports a cancelled job as success.
- Two cases could not run: one because its integration is unmerged, and one because no reviewer holds pins for the binaries yet.
- Every refusal counts only after a control showed the same setup succeeding. An earlier isolation result passed for the wrong reason; say so if asked.

## 9. Where it stands (30 s)

"Not accepted. The suite was written by the same agent that built the pilot, so it is a self-test until someone independent runs it. We need two physical machines and the ComputeMesh fixes merged. Everything you saw is in a ledger whose hash chain verifies."
