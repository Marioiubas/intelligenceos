# Example: personalizing a model to one company's ticket routing

A general model cannot know a company's house rules. In this example, refunds under €200 go to `BILLING-L1` and refunds of €200 or more go to `FIN-ESC`; "where is my order" goes to `LOGI-TRACK` but "it arrived broken" goes to `LOGI-CLAIMS`; and so on, across 8 queues. This example fine-tunes a small open model on 800 past tickets. The fine-tune is deployed only on evidence:
- a recorded, checked training run;
- a held-out evaluation that clears the bar;
- for a later candidate, a significant item-by-item improvement over what is deployed.

The data is synthetic: `make_dataset.py` invents every ticket, and some tickets carry misleading cues on purpose.

## Results (real run, 2026-12-08, 4 vCPU, no GPU)

| Model | exact match on 200 held-out tickets [95% CI] | Verdict (bar: lower bound ≥ 0.85) |
|---|---|---|
| Qwen2.5-0.5B-Instruct, untuned | 0.145 [0.103, 0.200] | fail |
| + LoRA, 100 steps on 800 tickets (14 min on CPU) | **0.930 [0.886, 0.958]** | **pass** |
| + LoRA, 20 steps (second iteration) | 0.580 [0.511, 0.646] | fail |

On the same 200 items, the 100-step fine-tune got right 157 tickets the base model got wrong, and lost none (exact McNemar p ≈ 5e-48). The untuned model mostly answers `PLAT-API`. It produces the right format but does not know the conventions.

**Fairness caveat.** The task prompt lists the queue codes but not the routing rules. A stronger baseline gives the base model, or a frontier model, a prompt that spells out the rules. That comparison has not been run yet, and it belongs next to these numbers before anyone quotes them.

## What the ledger recorded

```text
#1  policy approved
#2  ✘ FAIL  ticket-routing · qwen-0.5b · exact_match 0.145 [0.103, 0.200] · n=200
#3  ✘ FAIL  train qwen-0.5b-tickets … · FAIL
            the first attempt ran out of memory (it shared the machine with another job);
            no weights, so nothing could ever be deployed from it
#4  ✘ FAIL  NeuralSurgeon FAIL · lora-… · 100 steps · 96% of the target labels are ignore_index (-100)
#5  ✘ FAIL  train qwen-0.5b-tickets from qwen-0.5b … · NeuralSurgeon #4 fail · FAIL
#6  policy approved (models: added qwen-0.5b-tickets)
#7  ✔ PASS  ticket-routing · qwen-0.5b-tickets · exact_match 0.930 [0.886, 0.958] · n=200
#8  deploy tickets → qwen-0.5b-tickets (evidence #7), NeuralSurgeon warning waived (below)
#9  ✔ PASS  NeuralSurgeon PASS · lora-… · 20 steps
#10 ✔ PASS  train qwen-0.5b-tickets-v2 …
#11 policy approved (models: added qwen-0.5b-tickets-v2)
#12 ✘ FAIL  ticket-routing · qwen-0.5b-tickets-v2 · exact_match 0.580 [0.511, 0.646] · n=200
```

The deployment decisions, as run:

```text
$ intelos deploy tickets --model qwen-0.5b --task ticket-routing
refused: not deploying qwen-0.5b for ticket-routing: evaluation #2 is fail

$ intelos deploy tickets --model qwen-0.5b-tickets --task ticket-routing
refused: training run #5 is fail: train qwen-0.5b-tickets from qwen-0.5b on ticket-routing (800 examples) · NeuralSurgeon #4 fail · FAIL

$ intelos deploy tickets --model qwen-0.5b-tickets --task ticket-routing \
    --waive ignored_labels --waived-by "demo operator" \
    --reason "answer-only loss on 3-4 token queue codes; checked 200 rows: labels are exactly answer+eos"
waived on training run #5: 96% of the target labels are ignore_index (-100) (demo operator — …)
recorded #8: deploy tickets → qwen-0.5b-tickets for ticket-routing (evidence #7)

$ intelos promote tickets --candidate qwen-0.5b-tickets-v2 --task ticket-routing
refused: not deploying qwen-0.5b-tickets-v2 for ticket-routing: evaluation #12 is fail
```

**About the waiver.** NeuralSurgeon warns when at least 95% of label positions are masked, because a masking bug often looks like that. Here the masking is deliberate: the loss is computed only on the answer, which is 3–4 tokens after a prompt of about 90. Before waiving, every one of the first 200 training rows was checked: the unmasked labels are exactly the answer plus end-of-sequence. A waiver can only name NeuralSurgeon *warnings* on a run that otherwise succeeded: exit 0, weights matching the pin, analysis complete. Errors cannot be waived. The waiver, its reason and who gave it are stored in deployment #8.

The 20-step run passed NeuralSurgeon only because it was short. Its label share was the same (median 0.954 against 0.955 for the 100-step run), but in light mode it was sampled only twice, and the detector needs 3 samples. Two improvements are worth raising with NeuralSurgeon:
- report "not enough samples" rather than silence;
- count the labelled tokens in each sequence instead of the share of all positions, so answer-only training does not look like a bug.

Had v2 cleared the bar, `promote` would then have compared it item by item with the deployed model. On these evaluations v2 wins 6 items and loses 76, so it would have been refused anyway.

## Run it

You need:
- Python with `torch`, `transformers`, `peft` and `neuralsurgeon`;
- [Qwen2.5-0.5B-Instruct](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct) (safetensors, Apache-2.0) in `models/qwen2.5-0.5b-instruct`;
- about 12 GB of free RAM for CPU training in fp32 (8 examples per batch).

```bash
python make_dataset.py                     # train.jsonl (800) and test.jsonl (200)
intelos init .
intelos policy approve --by "$USER"
python serve_hf.py --model qwen2.5-0.5b-instruct=models/qwen2.5-0.5b-instruct &
intelos eval --task ticket-routing --model qwen-0.5b

intelos train --task ticket-routing --base qwen-0.5b --as qwen-0.5b-tickets \
    --data train.jsonl -- python finetune.py --base models/qwen2.5-0.5b-instruct
# add the printed [[models]] entry to intelos.toml, restart serve_hf.py with
# --model qwen-0.5b-tickets=<the printed output dir>/merged, then:
intelos policy approve --by "$USER"
intelos eval --task ticket-routing --model qwen-0.5b-tickets
intelos deploy tickets --model qwen-0.5b-tickets --task ticket-routing
```

`serve_hf.py` serves the base model and its fine-tunes from the same runtime at the same precision (fp32, greedy decoding), so a difference in score comes from the weights and not from the server. It handles one request at a time per model; it is for evaluation, not production traffic. `finetune.py --convert <llama.cpp convert_hf_to_gguf.py>` also writes a quantized GGUF for llama.cpp. That export was not run here, so the results above are for the merged fp32 safetensors.

## What this does not show

- No frontier or rules-in-the-prompt baseline yet (see the fairness caveat).
- Synthetic tickets. Real tickets have more ambiguity, and the real label noise sets the ceiling.
- One seed per configuration. The 20-step run shows that training length matters a great deal; it does not show how much a different seed moves a result.
