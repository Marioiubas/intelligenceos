# What public data says about frontier vs small open models

Yes, the internet has a lot of frontier-vs-open comparison data. It is useful as a **prior**: it tells you which tasks are worth trying on an owned model and what the API alternative costs. It cannot replace a per-task evaluation on the customer's own data, for the reasons in the last section.

All figures were retrieved on **2026-12-08** from the linked pages. Vendor pages rarely give an "as of" date. Treat prices as perishable.

## Where the data lives

| Source | Measures | Price / latency | Reuse | Caveats |
|---|---|---|---|---|
| [Artificial Analysis](https://artificialanalysis.ai/leaderboards/models) | Composite Intelligence Index plus about 20 evals (GPQA, IFBench, τ²-bench, Terminal-Bench, …) | Yes: list price, per-provider price, tokens/s, time to first token | Free API, attribution required ([terms](https://artificialanalysis.ai/api-reference)) | The best single price-plus-quality source. The v5 index is not computed for most small open models. |
| [Berkeley Function Calling Leaderboard](https://gorilla.cs.berkeley.edu/leaderboard.html) | Tool and function calling: single-turn, live, multi-turn, hallucination | Yes (eval cost, latency) | [CSV](https://gorilla.cs.berkeley.edu/data_overall.csv) | Last updated 2026-04-12, so it predates the newest cheap frontier models. The closest public proxy for structured extraction. |
| [Arena](https://huggingface.co/datasets/lmarena-ai/leaderboard-dataset) | Crowd pairwise preference | No | HF dataset; no licence found | Measures chat preference, not task accuracy. See ["The Leaderboard Illusion"](https://arxiv.org/abs/2504.20879). |
| [HELM](https://crfm.stanford.edu/helm/capabilities/latest) | Standardised capability suite | Partial | Open code and outputs | In maintenance mode since 2026-06-01, so model coverage is stale. |
| [LiveBench](https://livebench.ai) | Regularly refreshed questions | No | Open | Describes itself as "contamination-limited", not contamination-free. |
| HF Open LLM Leaderboard | Open models only | No | Archived | Historical use only. |
| [Vellum](https://www.vellum.ai/llm-leaderboard) | Curated vendor-reported numbers plus price | Yes | Web only | Mostly vendor-reported, not independently run. |

## Cheap frontier API prices (USD per 1M tokens, input / output)

| Model | Price | Source |
|---|---|---|
| Claude Haiku 5.5 (prompts ≤100k) | 0.10 / 0.50 (batch 0.05 / 0.25) | [Anthropic](https://platform.claude.com/docs/en/about-claude/pricing) |
| gpt-5-nano | 0.05 / 0.40 | [OpenAI](https://developers.openai.com/api/docs/pricing) |
| gpt-6-luna | 0.10 / 0.50 | same |
| gpt-4o-mini | 0.15 / 0.60 | same |
| Gemini 2.5 Flash-Lite | 0.10 / 0.40 | [Google](https://aistudio.google.com/docs/pricing) |
| Gemini 3.8 Flash | 0.75 / 3.75, rising to 1.50 / 7.50 on 2027-01-01 | same |

Hosted small open models cost about the same per token: Qwen3.5 9B is 0.135 / 0.20 and gpt-oss-20b is 0.05 / 0.22 (Artificial Analysis). **The API price gap between cheap frontier and small open models has mostly closed.** The case for owning a model rests on:
- data control and privacy,
- fine-tuning to company conventions,
- independence from a single vendor,
- cost only at high, steady utilisation.

Cost per token alone is not the argument.

## Structured tasks: where small models hold up

On BFCL, single-call schema following is close between cheap frontier and 4–8B open models. Multi-turn work is not:

| Model | Overall | Non-live AST | Live AST | Multi-turn |
|---|---|---|---|---|
| Claude Haiku 4.5 (FC) | 68.7 | 86.5 | 78.7 | 53.6 |
| GPT-5-mini (FC) | 55.5 | 69.9 | 58.6 | 27.5 |
| Qwen3-8B (FC) | 42.6 | 87.6 | 80.5 | 41.8 |
| xLAM-2-8b-fc-r (tool-call fine-tune) | 46.7 | 84.6 | 68.0 | 70.0 |
| Qwen3-0.6B (FC) | 23.9 | 71.8 | 56.6 | 3.6 |

The harness matters as much as the model. Haiku 4.5 scores 68.7 in function-calling mode and 25.3 in prompt mode.

Fine-tuning evidence. These studies are vendor-run and use older baselines, but the direction is consistent:
- **[LoRA Land](https://arxiv.org/abs/2405.00732) (Predibase, 2024).** 310 LoRA fine-tunes of ≤8B models beat zero/few-shot GPT-4 on 24 of 31 mostly classification tasks. GPT-4 kept coding, MMLU, WikiSQL, ARC and WNLI.
- **[Anyscale](https://www.anyscale.com/blog/fine-tuning-llama-2-a-comprehensive-case-study-for-tailoring-models-to-unique-applications) (2023).** A fine-tuned Llama-2-13B went 58% → 98% on a structured-representation task and 42% → 89% on SQL. It did not beat GPT-4 on math.
- **Counter-evidence: ["The False Promise of Imitating Proprietary LLMs"](https://arxiv.org/abs/2305.15717).** Imitation fine-tunes copy style better than capability.
- **Constrained decoding** guarantees syntactically valid JSON but not semantically correct fields for 0.5–8B models ([StructureBench, IJCAI 2026](https://www.ijcai.org/proceedings/2026/0267.pdf)).

## Self-hosting economics

| Measurement | Figure | Source |
|---|---|---|
| Single stream, Llama-2-7B Q4_0, llama.cpp | RTX 4090 189 tok/s · RTX 3090 162 · RTX 4060 Ti 64 | [llama.cpp scoreboard](https://github.com/ggml-org/llama.cpp/discussions/15013) |
| Batched, vLLM, Llama-3-8B, 1× RTX 4090 rented at $0.25/h | 3,325 tok/s | [io.net benchmark, May 2025](https://github.com/IOG-Foundation/llm-inference-benchmarks) |

The batched figure works out to about **$0.02 per 1M tokens at full utilisation**. At 10% utilisation it is about $0.20, no cheaper than Haiku 5.5 or gpt-5-nano batch pricing. Owned hardware wins on cost only when it is kept busy. That is why ComputeMesh, which pools machines a company already has, matters to the business case.

## What this can and cannot tell a customer

**It can:**
- Set a prior. Narrow, single-step, schema-bound tasks (classification, field extraction, routing) are good candidates for small owned models, especially fine-tuned ones.
- Show where small models lag: multi-turn agents, coding, math, broad knowledge.
- Price the frontier baseline.

**It cannot:**
- Predict accuracy on the customer's own messages, labels and schemas. General benchmarks are saturated, likely contaminated, and weakly related to extraction quality. Harness choice alone moves BFCL by 30+ points.
- Stay current: BFCL predates the newest cheap models, HELM is frozen, and the Open LLM Leaderboard is archived.
- Be taken at face value where it comes from vendors. Most "small model beats GPT-4" claims are vendor-run against weakly prompted, older baselines.

**That is the job of `intelos eval`.** Use 200–1,000 of the customer's own labelled examples. Measure the owned model and the frontier model, each with its best prompt, on the same items. Compare cost per correct answer at the customer's real utilisation, and decide per task. [examples/ticket-routing](../examples/ticket-routing) shows a case where general benchmarks would mislead: an untuned 0.5B model scores 0.145 on a company's own queue routing. The same model, LoRA-tuned for 14 minutes on a CPU on 800 past tickets, scores 0.930 [0.886, 0.958] on the same 200 held-out tickets. That baseline was given only the queue codes, not the rules; a rules-in-the-prompt or frontier baseline is the next comparison.
