# Example: owned order extraction

The first end-to-end slice of "own your AI":
1. A small open-weight model runs on hardware you control.
2. It is evaluated on a held-out business task.
3. It is deployed only because the evaluation passed.
4. It is served through a gateway that will not send restricted data anywhere else.

The data is synthetic: `make_dataset.py` invents every order, customer and product code.

## Run it

You need:
- `intelos`
- Python with `llama-cpp-python[server]`
- the Qwen2.5-0.5B-Instruct Q4_K_M GGUF, about 490 MB and Apache-2.0, from `Qwen/Qwen2.5-0.5B-Instruct-GGUF` on Hugging Face

```bash
mkdir models && curl -L -o models/qwen2.5-0.5b-instruct-q4_k_m.gguf \
  https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf
python -m llama_cpp.server --model models/qwen2.5-0.5b-instruct-q4_k_m.gguf \
  --model_alias qwen2.5-0.5b-instruct --port 8081 &

intelos init .                     # keeps the intelos.toml in this folder
intelos models --hash              # weights match the pinned sha256?
intelos policy approve --by "$USER"  # the gateway serves only an approved policy
intelos eval --task order-extraction --model qwen-0.5b
intelos deploy orders --model qwen-0.5b --task order-extraction
intelos serve                      # http://127.0.0.1:8787/v1
```

`frontier-mini` points at an external API and needs `OPENAI_API_KEY` only if you evaluate it. Without an evaluation the router never uses it, whatever the data class.

## What happened when we ran it

This was run on a 4-vCPU cloud VM with no GPU, on 2026-12-08. The output is unedited, except that the paths are shortened.

```text
$ intelos models --hash
qwen-0.5b  qwen2.5-0.5b-instruct via workstation (owned) · license apache-2.0
    weights 74a4da8c9fdb… match the pin
    ? order-extraction         not evaluated
frontier-mini  gpt-4o-mini via frontier-api (external)
    ? order-extraction         not evaluated

$ intelos eval --task order-extraction --model qwen-0.5b -j 4
evaluating qwen-0.5b on order-extraction (200 items, owned via workstation) ...
recorded #1: order-extraction · qwen-0.5b · json_fields 0.980 [0.950, 0.992] vs ≥ 0.8 · n=200 · PASS
  p50 latency 4040 ms
  pass: the lower bound clears min_score with n ≥ min_samples

$ intelos route --task order-extraction --class restricted
data class restricted → allowed locations: owned · task order-extraction
  → qwen-0.5b            owned         evaluation #1 pass
  ✘ frontier-mini        external      data class restricted is not allowed at external locations; no evaluation of frontier-mini on task order-extraction
selected: qwen-0.5b (prefer Cost)

$ intelos deploy orders --model frontier-mini --task order-extraction
refused: not deploying frontier-mini for order-extraction: no evaluation of frontier-mini on task order-extraction

$ intelos deploy orders --model qwen-0.5b --task order-extraction
recorded #2: deploy orders → qwen-0.5b for order-extraction (evidence #1)
```

The 4 failures out of 200 (`intelos show 1`) were plausible model errors:
- **Distractor numbers:** "40 units of DP-1841 (M8 bolts)", and "x48 again, same as last month (that was 68 units)".
- **p50 latency:** the 4 s figure is with 4 concurrent requests on a CPU-only llama.cpp server, which handles one request at a time. A single request took about 1.1–1.4 s.

Through the gateway (`curl` responses trimmed to the relevant lines):

```text
# confidential (the default class), task order-extraction, model "auto"
HTTP/1.1 200 OK
x-intelos-model: qwen-0.5b
x-intelos-location: owned
x-intelos-data-class: confidential
{"sku": "KX-4471 (cable ties)", "quantity": 12}      ← a real model mistake; evaluation is statistical

# restricted, sent to the deployment alias "orders"
HTTP/1.1 200 OK
x-intelos-model: qwen-0.5b
x-intelos-location: owned
{"sku": "RT-0981", "quantity": 250}

# restricted, forcing the external model
HTTP/1.1 403 Forbidden
{"error":{"type":"policy_denied", ... "data class restricted is not allowed at external locations", ...}}

$ intelos usage
4 request(s)
  decision   refused 1 · routed 3
  location   owned 3
  class      confidential 2 · restricted 2
  model      qwen-0.5b 3
  owned      100.0% of routed requests ran on owned hardware

$ intelos verify
ledger OK: 6 records, chain intact
```

The audit records contain the decision, class, model, location, token counts and latency. They contain no prompt text. Searching the ledger for the IBAN, the customer name or the product code that were sent finds nothing.

## The same evaluation on ComputeMesh

A ComputeMesh coordinator and two workers, `workstation-a` and `workstation-b`, each with one slot and its own llama.cpp server (`:8081`, and `:8083` through `INTELOS_PROVIDER_URL_WORKSTATION`). Both workers ran on one 4-vCPU host, so this shows the mechanics, not a speed-up. `INTELOS_WEIGHTS_ROOT` points each worker at its copy of the GGUF, so each shard attests the weights it served.

```text
$ export CMESH_COORDINATOR=127.0.0.1:7878 CMESH_FINGERPRINT=sha256:fd6e… CMESH_ADMIN_TOKEN=…
$ intelos eval --task order-extraction --model qwen-0.5b --mesh --shards 4
evaluating qwen-0.5b on order-extraction: 200 items in 4 shards on ComputeMesh ...
inputs sha256:283a826e…: uploaded 111.8 MiB, skipped 0 B already on the coordinator (deduplicated per whole file)
submitted job 1 (4 tasks)
recorded #8: order-extraction · qwen-0.5b · json_fields 0.980 [0.950, 0.992] vs ≥ 0.8 · n=200 · PASS
  shard 0 vm: 50 items, 49 correct (http://127.0.0.1:8083/v1)
  shard 1 vm: 50 items, 47 correct (http://127.0.0.1:8081/v1)
  shard 2 vm: 50 items, 50 correct (http://127.0.0.1:8081/v1)
  shard 3 vm: 50 items, 50 correct (http://127.0.0.1:8083/v1)
```

The merged score is identical to the single-machine run (greedy decoding, same weights). `vm` is the host name, the same for both workers here. The 111.8 MiB upload is mostly the debug `intelos` binary; ComputeMesh caches inputs by digest, so a second run uploads nothing new.

## What this does not show

- **No comparison with a frontier model.** The next benchmark step is evaluating `frontier-mini` on the same 200 items and comparing cost per correct extraction, as set out in [docs/BENCHMARK_METHODOLOGY.md](../../docs/BENCHMARK_METHODOLOGY.md).
- **Synthetic data only.** Real customer messages are messier.
- **The gateway is not a network boundary.** It enforces policy for traffic that goes through it. A process with direct network access can still bypass it (see [docs/THREAT_MODEL.md](../../docs/THREAT_MODEL.md)).
