# Alpha 001 pilot plan (pre-registered)

This file was committed before any candidate was evaluated. The pass bar and
the selection rule below are fixed. If no candidate meets them, the pilot
reports that no candidate was accepted; the bar is not lowered afterwards.

## Workload

Task `logistics-extract`: read a free-text shipment request and reply with
one JSON object holding `origin`, `destination`, `weight_kg` (number, in
kilograms) and `priority` (`express` or `standard`). The task system prompt
is `system_prompt.txt`.

Data: `data/` is produced by `gen_dataset.py` (fixed seeds) and is
**synthetic**. `manifest.json` lists the SHA-256 of every file.
- `train.jsonl` (400): used only to train the personalized candidate.
- `eval.jsonl` (120): the evaluation every candidate takes; pinned in
  `intelos.toml` by digest.
- `holdout.jsonl` (120): not used for selection. The acceptance check runs
  the selected candidate on it once.

## Requirements (independent of any candidate)

A candidate is eligible only if all of these hold:

1. **Quality**: every field matches (`json_fields`) and the 95% Wilson lower
   bound of accuracy is at least **0.80** on at least **100** items.
2. **Latency**: median request latency in the evaluation is at most
   **4 seconds** on the pilot host.
3. **Identity**: the served weights' SHA-256 equals the model's pin in
   `intelos.toml`.
4. **Memory**: the serving process's peak resident memory is at most
   **2 GiB**.

## Candidates

All candidates are Qwen2.5-0.5B-Instruct (Apache-2.0), served by llama.cpp
`llama-server` on CPU.

| Candidate | What differs |
|---|---|
| `qwen05-base` | Unmodified Q4_K_M weights, task system prompt only |
| `qwen05-prompted` | Same weights; the server's chat template adds three worked examples (from `train.jsonl`) |
| `qwen05-lora` | Personalized: a LoRA adapter trained by NeuralSurgeon on `train.jsonl`, merged and converted to GGUF |
| `qwen05-broken` | Deliberately failing control: the base weights served with generation capped at 8 tokens, so no answer can be complete |

## Selection rule

Among eligible candidates, select the one with the **lowest cost per correct
result**. Cost is host time, not a vendor price: `(eval wall seconds ×
host_usd_per_hour / 3600) / correct answers`, with `host_usd_per_hour =
0.20`. That figure is an assumption for comparison only, chosen as a
plausible price for a 4-vCPU cloud host. Every candidate is evaluated with
the same concurrency on the same host. A tie goes to the smaller artifact.

## What would make the pilot fail

- No candidate is eligible.
- `qwen05-broken` is not rejected.
- Deployment, cancellation, worker-failure recovery or rollback does not
  behave as specified in `run_pilot.sh`.

## Known limits, stated before running

- One host. There are no two physical workers. ComputeMesh runs one
  coordinator and two worker *processes* on the same machine. That shows
  scheduling, leases and recovery, not cross-machine placement.
- CPU only. There is no GPU, so latency figures say nothing about GPU serving.
- The data is synthetic and templated, so accuracy on it says nothing about
  real shipment text.
