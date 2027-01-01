# Alpha 001: install and run

How to rebuild the Alpha 001 pilot and the acceptance suite from source on one Linux host. Every revision is pinned in `noetform.lock.yaml`. The commands are the ones the campaign ran. Paths are examples.

What you get is a single-host reproduction. It is **not** a two-machine deployment (see `ALPHA_001_ACCEPTANCE.md`).

## 1. Host

- Linux x86_64, 4 CPUs, 16 GB RAM and about 15 GB free disk. No GPU is needed.
- Packages: `git`, `cmake`, a C/C++ compiler, `python3` (3.11 or later), `sqlite3`, `curl`, `bubblewrap` (in `/usr/bin` or `/usr/local/bin`, where the Sandbox broker looks).
- A Rust toolchain (stable).
- Two unprivileged OS users for the mesh workers:

```bash
sudo useradd -m cmw1
```

```bash
sudo useradd -m cmw2
```

- Do not build Sandbox under `/tmp`: its sandboxes hide `/tmp`, and its own tests fail there.

## 2. Components (pinned commits from the lock file)

```bash
cargo build --release   # in intelligenceos; gives target/release/intelos
```

```bash
git -C computemesh checkout 0a8c35c && cargo build --release --manifest-path computemesh/Cargo.toml   # alpha line (pivot/services, unmerged)
```

```bash
git -C sandbox worktree add --detach ../sandbox-wt 1893840 && cargo build --locked --workspace --bins --manifest-path ../sandbox-wt/code/Cargo.toml
```

The acceptance suite (since revision 2) does not use this build. It needs the official ComputeMesh 1.6.1 release file, whose digest is in `noetform.lock.yaml`.

llama.cpp at `e1c548b6be9366e4186d13419877fcdf4cf3e9aa`:

```bash
cmake -B build -DCMAKE_BUILD_TYPE=Release -DLLAMA_CURL=OFF -DGGML_NATIVE=ON -DLLAMA_BUILD_TESTS=OFF && cmake --build build -j3 --target llama-server
```

`GGML_NATIVE=ON` tunes the build to this machine's CPU (the pilot host had AVX-512). That build crashes on a CPU without those instructions, so do not hand it to anyone else.

The acceptance package ships a portable build instead:
- it needs only AVX2, FMA, F16C and BMI2;
- it has no embedded library path, so it loads libraries only from `LD_LIBRARY_PATH`.

```bash
cmake -B build-portable -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DGGML_NATIVE=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=ON -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DCMAKE_SKIP_BUILD_RPATH=ON && cmake --build build-portable -j4 --target llama-server
```

## 3. Python environment (training only)

```bash
python3 -m venv venv && venv/bin/pip install torch --index-url https://download.pytorch.org/whl/cpu
```

```bash
venv/bin/pip install transformers peft safetensors sentencepiece gguf ./neuralsurgeon
```

NeuralSurgeon is installed from its checkout at the locked commit.

## 4. Models

- Base GGUF for serving: `Qwen/Qwen2.5-0.5B-Instruct-GGUF`, file `qwen2.5-0.5b-instruct-q4_k_m.gguf`, revision `9217f5db…`.
- Base weights for training: `Qwen/Qwen2.5-0.5B-Instruct` at revision `7ae55760…`.
- Check every file's sha256 against the lock file before use; `run_pilot.sh identity` does it for the GGUF.
- Put (or symlink) the GGUF at `platform/pilot/models/qwen2.5-0.5b-instruct-q4_k_m.gguf`. `models/` is git-ignored.

## 5. Run the pilot

Set the environment once:

```bash
export INTELOS=$PWD/target/release/intelos LLAMA_SERVER=/path/to/llama.cpp/build/bin/llama-server CMESH=/path/to/cmesh
```

Train the personalized candidate. `intelos train` refuses training data that overlaps the evaluation set and records the lineage.

```bash
cd platform/pilot && PILOT_BASE_DIR=/path/to/qwen2.5-0.5b-instruct-hf LLAMA_CPP_DIR=/path/to/llama.cpp NEURALSURGEON_HOME=/path/to/ns-home OMP_NUM_THREADS=3 $INTELOS train --task logistics-extract --base qwen05-base --as qwen05-lora --data data/train.jsonl -- /path/to/venv/bin/python train_lora.py
```

- Link the produced `qwen05-lora-q8_0.gguf` into `models/`.
- Its digest will differ from the lock file's unless the whole toolchain matches. Update `intelos.toml` to the new digest and re-approve the policy, or the deploy gate refuses it, as it should.

Then run the steps, in this order:

```bash
./run_pilot.sh identity && ./run_pilot.sh evaluate && ./run_pilot.sh select && ./run_pilot.sh deploy
```

```bash
./mesh.sh
```

```bash
./run_pilot.sh rollback && ./run_pilot.sh evidence
```

- The rollback step needs a second deployable model (`qwen05-lora-v2`; train it with `PILOT_LORA_SEED=1 PILOT_LORA_EPOCHS=0.5 PILOT_LORA_TAG=qwen05-lora-v2`).
- `mesh.sh` must run as root, so that it can start the workers as `cmw1` and `cmw2`.

## 6. Run the acceptance suite

```bash
INTELOS=… CMESH=… BROKER=/path/to/sandbox-wt/code/target/debug/broker PILOT_WS=$PWD/platform/pilot LLAMA_SERVER=… BASE_GGUF=… SELECTED_GGUF=… platform/acceptance/run_acceptance.sh
```

- `CMESH` is the `cmesh` from the official 1.6.1 release. `BROKER` must not be under `/tmp`, which the sandbox hides.
- It exits 1 unless every case passes. A component that is missing counts as a failure, not a skip.
- Results go to `platform/acceptance/results/acceptance.tsv`.
- Check the suite against `platform/acceptance/CONTRACTS.sha256` first.
