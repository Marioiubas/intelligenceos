"""LoRA fine-tune of an open-weight chat model on a task's training set,
recorded by NeuralSurgeon. The output is the merged model as safetensors,
or, with --convert, a quantized GGUF for llama.cpp.

Run by `intelos train`, which sets:
  INTELOS_TRAIN_DATA   JSONL with {"id", "input", "expected"} per line
  INTELOS_SYSTEM       the task's system prompt
  INTELOS_OUT          output directory; this script writes manifest.json there

Arguments: --base HF_MODEL_DIR (safetensors), --convert PATH/TO/convert_hf_to_gguf.py

Needs: torch, transformers, peft, neuralsurgeon (and gguf, llama-cpp-python for --convert).
CPU works for a 0.5B model (minutes); a GPU is used if available.
"""

import argparse
import hashlib
import json
import os
import random
import subprocess
import sys
import time
from pathlib import Path

import torch
from peft import LoraConfig, get_peft_model
from transformers import AutoModelForCausalLM, AutoTokenizer

import neuralsurgeon as ns


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True, help="Hugging Face model directory")
    ap.add_argument("--convert", help="llama.cpp convert_hf_to_gguf.py; without it the merged safetensors model is the output")
    ap.add_argument("--epochs", type=float, default=1.0)
    ap.add_argument("--batch", type=int, default=8)
    ap.add_argument("--lr", type=float, default=2e-4)
    ap.add_argument("--rank", type=int, default=16)
    ap.add_argument("--max-steps", type=int, default=None)
    ap.add_argument("--quant", default="q4_k_m")
    ap.add_argument("--seed", type=int, default=0)
    args = ap.parse_args()

    data_path = os.environ["INTELOS_TRAIN_DATA"]
    system = os.environ.get("INTELOS_SYSTEM", "")
    out = Path(os.environ["INTELOS_OUT"])
    out.mkdir(parents=True, exist_ok=True)
    torch.manual_seed(args.seed)
    random.seed(args.seed)
    torch.set_num_threads(os.cpu_count() or 1)

    rows = [json.loads(l) for l in open(data_path) if l.strip()]
    tok = AutoTokenizer.from_pretrained(args.base)
    model = AutoModelForCausalLM.from_pretrained(args.base, dtype=torch.float32)
    model = get_peft_model(
        model,
        LoraConfig(
            r=args.rank, lora_alpha=2 * args.rank, lora_dropout=0.05, task_type="CAUSAL_LM",
            target_modules=["q_proj", "k_proj", "v_proj", "o_proj",
                            "gate_proj", "up_proj", "down_proj"],
        ),
    )
    trainable = sum(p.numel() for p in model.parameters() if p.requires_grad)
    total = sum(p.numel() for p in model.parameters())
    print(f"trainable parameters: {trainable:,} of {total:,}", flush=True)

    # Loss only on the answer: the prompt tokens are masked with -100.
    def encode(row):
        msgs = [{"role": "system", "content": system}, {"role": "user", "content": row["input"]}]
        prompt = tok.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True)
        answer = str(row["expected"]) + tok.eos_token
        p = tok(prompt, add_special_tokens=False)["input_ids"]
        a = tok(answer, add_special_tokens=False)["input_ids"]
        return p + a, [-100] * len(p) + a

    examples = [encode(r) for r in rows]
    steps_per_epoch = (len(examples) + args.batch - 1) // args.batch
    total_steps = args.max_steps or int(steps_per_epoch * args.epochs)
    opt = torch.optim.AdamW([p for p in model.parameters() if p.requires_grad], lr=args.lr)
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda s: min(1.0, (s + 1) / 10) * max(0.0, 1 - s / total_steps))

    run_name = f"lora-{time.strftime('%Y%m%d-%H%M%S')}"
    runs_dir = out / "neuralsurgeon"
    model.train()
    t0 = time.time()
    losses = []
    with ns.inspect(model, opt, run=run_name, runs_dir=runs_dir, profile="light",
                    meta={"base": args.base, "rank": args.rank, "lr": args.lr}):
        step = 0
        while step < total_steps:
            order = list(range(len(examples)))
            random.shuffle(order)
            for i in range(0, len(order), args.batch):
                if step >= total_steps:
                    break
                batch = [examples[j] for j in order[i:i + args.batch]]
                width = max(len(x) for x, _ in batch)
                ids = torch.full((len(batch), width), tok.pad_token_id)
                labels = torch.full((len(batch), width), -100)
                mask = torch.zeros((len(batch), width), dtype=torch.long)
                for k, (x, y) in enumerate(batch):
                    ids[k, :len(x)] = torch.tensor(x)
                    labels[k, :len(y)] = torch.tensor(y)
                    mask[k, :len(x)] = 1
                loss = model(input_ids=ids, attention_mask=mask, labels=labels).loss
                ns.log(loss=loss)
                opt.zero_grad()
                loss.backward()
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                opt.step()
                sched.step()
                losses.append(loss.item())
                step += 1
                if step % 10 == 0 or step <= 3:
                    print(f"step {step}/{total_steps} loss {loss.item():.4f} "
                          f"({time.time() - t0:.0f}s)", flush=True)
    train_seconds = time.time() - t0

    merged_dir = out / "merged"
    model = model.merge_and_unload()
    model.save_pretrained(merged_dir, safe_serialization=True)
    tok.save_pretrained(merged_dir)
    if not args.convert:
        final, fmt = merged_dir / "model.safetensors", "safetensors"
    else:
        final, fmt = export_gguf(args, merged_dir, out), f"gguf-{args.quant}"
    write_manifest(args, out, final, fmt, trainable, train_seconds, losses, runs_dir / run_name)


def export_gguf(args, merged_dir, out):
    f16 = out / "model-f16.gguf"
    subprocess.run([sys.executable, args.convert, str(merged_dir), "--outfile", str(f16),
                    "--outtype", "f16"], check=True)
    import llama_cpp
    qtype = {"q4_k_m": llama_cpp.LLAMA_FTYPE_MOSTLY_Q4_K_M,
             "q8_0": llama_cpp.LLAMA_FTYPE_MOSTLY_Q8_0}[args.quant]
    final = out / f"model-{args.quant}.gguf"
    params = llama_cpp.llama_model_quantize_default_params()
    params.ftype = qtype
    rc = llama_cpp.llama_model_quantize(str(f16).encode(), str(final).encode(), params)
    if rc != 0:
        sys.exit(f"quantization failed: {rc}")
    f16.unlink()
    return final


def write_manifest(args, out, final, fmt, trainable, train_seconds, losses, ns_run):
    manifest = {
        "weights": str(final),
        "format": fmt,
        "base": {"path": args.base,
                 "sha256": sha256(Path(args.base) / "model.safetensors")},
        "method": {"name": "lora", "rank": args.rank, "alpha": 2 * args.rank,
                   "targets": "attention+mlp", "merged": True},
        "hyperparameters": {"epochs": args.epochs, "batch": args.batch, "lr": args.lr,
                            "steps": len(losses), "seed": args.seed},
        "trainable_parameters": trainable,
        "train_seconds": round(train_seconds, 1),
        "loss": {"first": losses[0], "last": losses[-1],
                 "last10_mean": sum(losses[-10:]) / len(losses[-10:])},
        "device": "cuda" if torch.cuda.is_available() else "cpu",
        "neuralsurgeon_run": str(ns_run),
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(json.dumps(manifest, indent=2))


if __name__ == "__main__":
    main()
