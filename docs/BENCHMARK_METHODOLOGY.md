# Benchmark methodology: owned vs rented models

The claim to test is that, **for a specific recurring task**, an owned open-weight model is good enough and cheaper than a frontier API. This document says how Intelligence OS measures it, and what a result may and may not claim.

## Unit of comparison

The unit is one **task** in `intelos.toml`. A task has:
- a system prompt,
- a JSONL dataset pinned by sha256,
- a metric (`exact_match`, `contains` or `json_fields`),
- `min_score`, `min_samples` and a confidence level.

A model is compared with another only on the same task, the same dataset digest and the same prompt.

## Verdict

The verdict uses the Wilson score interval on the per-item success rate:

| Verdict | Condition |
|---|---|
| `pass` | n ≥ `min_samples` **and** lower bound ≥ `min_score` |
| `fail` | upper bound < `min_score` |
| `inconclusive` | anything else, including all-errors runs and small samples |

A point estimate alone never passes. For example, 75% on 200 items with a bar of 0.80 is `inconclusive`: its upper bound is 0.805.

## Cost and latency

- **Cost per request** comes from the provider's reported token usage and its configured price per 1k tokens. Owned providers default to 0 variable cost. Add their amortized hardware cost as a price if you want it in the comparison.
- **Cost per correct answer** = total cost / correct items. This is the headline number for the business case.
- **Latency** is p50 and p95 of wall time per request, at the stated concurrency, on the stated hardware. Always report the hardware and concurrency together with latency.

## Rules for publishing a result

1. **Give the record.** Each published number cites the ledger record (`intelos show <seq>`). The record carries the dataset digest, model weights pin, provider location, n, interval and failures.
2. **Report the failures.** List the failed item IDs and describe at least the failure modes.
3. **Use held-out data.** A dataset used to tune the prompt or fine-tune the model must not be the dataset that gates it.
4. **Synthetic data is labelled as synthetic.** It shows the pipeline works. It does not show the model works on customer traffic.
5. **No cross-task generalization.** A pass on order extraction says nothing about support replies.
6. **Re-run after any change.** A change to the weights, prompt or dataset makes the old evidence stale automatically (binds), and the router stops using it.

## Results so far

| Task | Model | Location | n | Score [95% CI] | Verdict | Hardware |
|---|---|---|---|---|---|---|
| order-extraction (synthetic) | Qwen2.5-0.5B-Instruct Q4_K_M | owned | 200 | 0.980 [0.950, 0.992] | pass | 4 vCPU, no GPU, llama.cpp |
| order-extraction (synthetic), 4 shards on ComputeMesh | same | owned, 2 workers | 200 | 0.980 [0.950, 0.992] | pass | 2 workers on one 4-vCPU host |
| ticket-routing (synthetic) | Qwen2.5-0.5B-Instruct fp32 | owned | 200 | 0.145 [0.103, 0.200] | fail | 4 vCPU, no GPU, transformers |
| ticket-routing (synthetic) | + LoRA r=16, 100 steps on 800 tickets | owned | 200 | 0.930 [0.886, 0.958] | pass | same; training 14 min on CPU |

There is no frontier comparison yet; it needs an API key and is the next step. The ticket-routing baseline was prompted with the queue codes only, not the routing rules. See [examples/order-extraction](../examples/order-extraction) and [examples/ticket-routing](../examples/ticket-routing).
