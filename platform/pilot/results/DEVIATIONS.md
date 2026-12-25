# Alpha 001 pilot: deviations from the pre-registered plan

`../PLAN.md` was committed (4a0ac0f) before the first measurement. This file lists every place where the run did not follow it, and why. No measurement was dropped. Every run, including the faulty ones, is still in the ledger (`ledger.json`; `intelos verify` reports the chain intact at 25 records).

## D1. The first broken control was not broken

- **Plan:** candidate `qwen05-broken` is the base model served with `llama-server -n 8`, so that output is cut off and fails.
- **What happened:** it scored 0.708 (record #7), the same as base. llama-server lets the request's `max_tokens` (96, from the task) override the server's `-n`. The control generated full answers.
- **What was done:** a second control, `qwen05-broken-v2`, was added. It uses `broken.jinja`, a chat template that withholds the user message. It scored 0.000 (record #9).
- **Gate effect:** both controls were refused by the deployment gate (`../results/deploy-qwen05-broken*.txt`). Record #7 still counts as a refused candidate, but it was not a deliberately failing one. Only `broken-v2` meets the plan's intent.

## D2. The mesh step was run three times

- `mesh.sh` ran three times. Records #14/#15, #16/#17 and #18/#19 are the sharded evaluation and the cancelled job from each run.
- **Runs 1 and 2 had vacuous checks:**
  - the cancel target `sh -c sleep 8` was split by quoting and finished at once;
  - the "both workers used" check was `-ge 0`;
  - the recovery check read `attempts`, which ComputeMesh does not increment on a requeue.
- **Run 3** (the one reported) passes the command as a single argument, counts distinct workers from `cmesh job --json`, and reads the coordinator's `worker left … requeued=1` line (`mesh/coordinator-events.log`).
- The evaluation results of the three runs agree (0.983). Only the checks changed.

## D3. A second LoRA was trained after selection

- **Plan:** rollback restores the previous deployment.
- **What happened:** after the selected candidate was deployed there was nothing earlier to roll back to.
- **What was done:** `qwen05-lora-v2` was trained after selection (seed 1, half an epoch; records #20, #21) and evaluated (0.917, record #23).
  - It played no part in selection.
  - `promote` refused it against the selected model: 1 better, 9 worse, p = 0.999 (`promote-v2.txt`).
  - It was then deployed directly (#24) and rolled back (#25), to exercise rollback.

## D4. The policy was re-approved

- Policy approvals are records #3, #8 and #22. Each followed a change to `intelos.toml`: adding the broken-v2 model, then lora-v2.
- Each approval is unsigned and recorded as `alpha-001 pilot runner (automated agent; not a human review)`.
- No approval in this pilot stands for a human review.

## D5. Selection used one price assumption only

- Cost per correct result uses host time at the plan's assumed $0.20/hour.
- No other price was tried, so the ranking has no sensitivity analysis. Only one candidate passed the quality bar, so the price did not decide the outcome.
