#!/usr/bin/env python3
"""Personalized candidate: LoRA-tune Qwen2.5-0.5B-Instruct with NeuralSurgeon.

Run by `intelos train`, which passes INTELOS_TRAIN_DATA, INTELOS_SYSTEM and
INTELOS_OUT, has already refused training data that overlaps the evaluation
set, and records the lineage. The script:

1. turns each {"input", "expected"} row into a chat example (system prompt,
   request, JSON answer), with the loss on the answer only;
2. trains a LoRA adapter with `neuralsurgeon.tune.lora` (recorded and
   diagnosed by NeuralSurgeon; the run directory is ingested by intelos);
3. merges the adapter into the base and converts the result to GGUF (Q8_0)
   with llama.cpp's converter, so llama-server can serve it;
4. writes manifest.json, which intelos reads: weights path and NeuralSurgeon run.

Optional: PILOT_LORA_SEED (0), PILOT_LORA_EPOCHS (1), PILOT_LORA_TAG (qwen05-lora).
Environment: PILOT_BASE_DIR (the Hugging Face base at a pinned revision),
LLAMA_CPP_DIR (a llama.cpp checkout), NEURALSURGEON_HOME (the adapter registry).
A NeuralSurgeon error-level finding makes this script exit 1 and write no
weights: an adapter whose training was diagnosed as broken is not exported.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

import neuralsurgeon as ns

out = Path(os.environ["INTELOS_OUT"])
system = os.environ["INTELOS_SYSTEM"]
base_dir = os.environ["PILOT_BASE_DIR"]
llama = Path(os.environ["LLAMA_CPP_DIR"])
seed = int(os.environ.get("PILOT_LORA_SEED", "0"))
epochs = float(os.environ.get("PILOT_LORA_EPOCHS", "1"))
tag = os.environ.get("PILOT_LORA_TAG", "qwen05-lora")

rows = []
for line in Path(os.environ["INTELOS_TRAIN_DATA"]).read_text().splitlines():
    r = json.loads(line)
    rows.append({"messages": [
        {"role": "system", "content": system},
        {"role": "user", "content": r["input"]},
        {"role": "assistant", "content": json.dumps(r["expected"])},
    ]})

base = ns.tune.load_base(base_dir)
res = ns.tune.lora(
    base, rows, runs_dir=out / "runs", run=tag, name="qwen05-logistics",
    r=8, alpha=16, lr=3e-4, epochs=epochs, batch_size=8, max_length=256, seed=seed,
    device="cpu",
)
print(ns.tune.format_result(res), flush=True)
summary = res.to_dict()
(out / "tune_result.json").write_text(json.dumps(summary, indent=1, default=str, allow_nan=False) + "\n")
if not res.ok:
    print("NeuralSurgeon reported an error-level finding or an early stop: not exporting", file=sys.stderr)
    (out / "manifest.json").write_text(json.dumps({"neuralsurgeon_run": str(res.run_path)}) + "\n")
    sys.exit(1)

merged = out / "merged"
ns.tune.adapters.export(res.adapter_id, merged, merged=True)
gguf = out / f"{tag}-q8_0.gguf"
subprocess.run(
    [sys.executable, str(llama / "convert_hf_to_gguf.py"), str(merged), "--outtype", "q8_0", "--outfile", str(gguf)],
    check=True,
)
(out / "manifest.json").write_text(json.dumps({
    "weights": str(gguf),
    "neuralsurgeon_run": str(res.run_path),
    "adapter_id": res.adapter_id,
    "base_dir": base_dir,
    "steps": res.steps,
    "train_loss": res.train_loss,
    "eval_loss": res.eval_loss,
}, indent=1) + "\n")
