"""A minimal OpenAI-compatible chat server for Hugging Face models, for
evaluating a base model and its fine-tune on the same runtime and precision.

python serve_hf.py --port 8091 --model qwen2.5-0.5b-base=/models/base \
                               --model qwen2.5-0.5b-tickets=/runs/x/merged

POST /v1/chat/completions with {"model", "messages", "max_tokens"}; greedy
decoding; one request at a time per model. Not for production traffic: use
llama.cpp, vLLM or similar for that.
"""

import argparse
import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer

MODELS = {}


def load(spec):
    name, path = spec.split("=", 1)
    tok = AutoTokenizer.from_pretrained(path)
    model = AutoModelForCausalLM.from_pretrained(path, dtype=torch.float32).eval()
    MODELS[name] = (tok, model, threading.Lock())
    print(f"loaded {name} from {path}", flush=True)


def complete(body):
    name = body.get("model")
    if name not in MODELS:
        return 404, {"error": {"message": f"unknown model {name!r}", "type": "not_found"}}
    tok, model, lock = MODELS[name]
    prompt = tok.apply_chat_template(body["messages"], tokenize=False, add_generation_prompt=True)
    ids = tok(prompt, return_tensors="pt", add_special_tokens=False)
    with lock, torch.no_grad():
        out = model.generate(**ids, max_new_tokens=int(body.get("max_tokens") or 64),
                             do_sample=False, pad_token_id=tok.eos_token_id)
    new = out[0, ids["input_ids"].shape[1]:]
    text = tok.decode(new, skip_special_tokens=True)
    return 200, {
        "id": f"cmpl-{time.time_ns()}", "object": "chat.completion", "model": name,
        "choices": [{"index": 0, "message": {"role": "assistant", "content": text},
                     "finish_reason": "stop"}],
        "usage": {"prompt_tokens": int(ids["input_ids"].shape[1]),
                  "completion_tokens": int(new.shape[0]),
                  "total_tokens": int(ids["input_ids"].shape[1] + new.shape[0])},
    }


class Handler(BaseHTTPRequestHandler):
    def _send(self, code, obj):
        data = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path.rstrip("/") == "/v1/models":
            self._send(200, {"object": "list",
                             "data": [{"id": m, "object": "model"} for m in MODELS]})
        else:
            self._send(404, {"error": {"message": "not found"}})

    def do_POST(self):
        if self.path.rstrip("/") != "/v1/chat/completions":
            return self._send(404, {"error": {"message": "not found"}})
        try:
            body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))))
            if body.get("stream"):
                return self._send(400, {"error": {"message": "streaming not supported"}})
            self._send(*complete(body))
        except Exception as e:  # report, keep serving
            self._send(500, {"error": {"message": str(e), "type": "server_error"}})

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8091)
    ap.add_argument("--model", action="append", required=True, help="NAME=HF_DIR")
    args = ap.parse_args()
    torch.set_num_threads(max(1, (torch.get_num_threads())))
    for spec in args.model:
        load(spec)
    print(f"serving on http://{args.host}:{args.port}/v1", flush=True)
    ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()
