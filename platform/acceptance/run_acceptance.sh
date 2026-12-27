#!/usr/bin/env bash
# Alpha 001 adversarial acceptance suite, revision 3.
#
# Each case attacks one guarantee with real component binaries. A case is PASS
# only when (a) its positive control succeeded, proving the setup can succeed,
# and (b) the attack was refused for the specific reason under test. Any other
# outcome is FAIL. A case whose component is unavailable is MISSING. Every case
# in REQUIRED must produce exactly one result; one that does not is recorded as
# MISSING at the end. The suite exits 0 only if every required case is PASS.
#
# Inputs (environment):
#   INTELOS        intelos binary
#   CMESH          cmesh from the official ComputeMesh release in the lock file (v1.6.1)
#   BROKER         Sandbox `broker` binary (sandbox 1893840); `brokerd` and
#                  `broker-sandbox-shim` must sit next to it (brokerd starts the shim).
#                  Not under /tmp: the sandbox hides /tmp, so the shim could not start
#   PILOT_WS       the pilot workspace after `run_pilot.sh evaluate select deploy`
#   LLAMA_SERVER, BASE_GGUF  llama.cpp server and the base Qwen2.5-0.5B GGUF
#   SELECTED_GGUF  weights of the candidate the pilot selected
#   ACCEPTANCE_PINS  a file of `sha256  NAME` lines held by the reviewer, not by
#                  the implementer (names: see PIN_NAMES). Without it the
#                  `binding` case is MISSING, so the suite cannot pass.
#
# Requires root (the isolation cases use private mount and user namespaces;
# nothing on the host is renamed or modified), x86_64, util-linux `unshare` and `nsenter`, curl,
# python3, pgrep.
#
# Independence: this suite was written by the implementing agent. Its results
# are self-tests until a reviewer runs it against pins they hold.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$HERE/results}
LOCK=${LOCK:-$HERE/../noetform.lock.yaml}
mkdir -p "$OUT"
rm -f "$OUT"/*.txt "$OUT"/*.json "$OUT"/*.log "$OUT"/*.tsv
TSV=$OUT/acceptance.tsv
TMP=$(mktemp -d /tmp/alpha001-acc.XXXXXX)
chmod 755 "$TMP"
: > "$TMP/pids"; : > "$TMP/killed"
# Every process the suite starts inherits this mark, so the cleanup case can find
# one that no case recorded.
export ALPHA001_RUN_ID=$(basename "$TMP")
BROKERDS_BEFORE=" $(pgrep -x brokerd | tr '\n' ' ')"
STARTED_AT=$(date -u +%FT%TZ)

REQUIRED=(binding policy-substitution stale-evidence wrong-model-identity
  unauthorized-tool-call cancelled-workload
  duplicate-job-attempt invalid-artifact isolation-unavailable
  isolation-unavailable-computemesh holdout-quality cleanup)
PIN_NAMES=(run_acceptance.sh INTELOS CMESH BROKER BROKERD BROKER_SHIM LLAMA_SERVER LLAMA_LIBS BASE_GGUF SELECTED_GGUF)
PORTS=(18081 18082 18787 17878 17879 17880)
declare -A DONE=()
bad=0

printf 'case\tresult\tevidence\n' > "$TSV"
record() {
  local name=$1 res=$2 ev=$3 r ok=0
  for r in "${REQUIRED[@]}"; do [ "$r" = "$name" ] && ok=1; done
  if [ $ok = 0 ]; then echo "internal error: unknown case $name" >&2; bad=1; return; fi
  if [ -n "${DONE[$name]:-}" ]; then
    echo "internal error: second result for $name" >&2; bad=1
    ev="second result recorded ($res: $ev); the case is not trusted"; res=FAIL
    sed -i "/^$name\t/d" "$TSV"
  fi
  DONE[$name]=$res
  ev=$(printf '%s' "$ev" | tr '\n\t' '  ' | cut -c1-400)
  printf '%s\t%s\t%s\n' "$name" "$res" "$ev" >> "$TSV"
  echo "$res  $name — $ev"
  [ "$res" = PASS ] || bad=1
}
have() { [ -n "${!1:-}" ] && [ -x "${!1}" ]; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
port_free() { ! (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }
wait_http() {  # url seconds
  local i; for i in $(seq "$2"); do curl -sf -o /dev/null "$1" && return 0; sleep 1; done; return 1
}
start_bg() {  # log cmd...  (sets BGPID; the process is a child of this shell)
  local log=$1; shift
  "$@" > "$log" 2>&1 &
  BGPID=$!; echo "$BGPID" >> "$TMP/pids"
}
stop_pid() {  # pid: TERM; returns 0 only if that was enough. KILL after 5 s, and noted
  local p=$1 i
  kill "$p" 2>/dev/null
  for i in $(seq 50); do kill -0 "$p" 2>/dev/null || { wait "$p" 2>/dev/null; return 0; }; sleep 0.1; done
  echo "$p" >> "$TMP/killed"; kill -9 "$p" 2>/dev/null; sleep 0.2; return 1
}
new_brokerds() {  # brokerd processes that were not there when the suite started
  local p; for p in $(pgrep -x brokerd 2>/dev/null); do case $BROKERDS_BEFORE in *" $p "*) ;; *) echo "$p" ;; esac; done
}
stop_brokerds() {  # stop them; returns 0 only if they all ended on TERM
  local p ok=0; for p in $(new_brokerds); do stop_pid "$p" || ok=1; done; return $ok
}
brokerd_pids_under() {  # dir: brokerd processes whose BROKER_HOME is inside dir
  local p
  for p in $(pgrep -x brokerd 2>/dev/null); do
    { tr '\0' '\n' < "/proc/$p/environ"; } 2>/dev/null | grep -q "^BROKER_HOME=$1" && echo "$p"
  done
}
write_without() {  # writes $TMP/without.py, which runs a command with one kernel feature taken away
  cat > "$TMP/without.py" <<'EOF'
# usage: without.py none|landlock|seccomp|bind CONFIRM-FILE command...
# A system call filter, inherited by every child. landlock and seccomp answer "not
# implemented", as an old kernel would; bind kills the process that calls it.
import ctypes, os, struct, sys
mode, confirm, cmd = sys.argv[1], sys.argv[2], sys.argv[3:]
ins = lambda code, jt, jf, k: struct.pack("HBBI", code, jt, jf, k)
ALLOW, ENOSYS, EINVAL, KILL = (ins(6, 0, 0, k) for k in (0x7FFF0000, 0x50000 | 38, 0x50000 | 22, 0x80000000))
prog = [ins(0x20, 0, 0, 4), ins(0x15, 1, 0, 0xC000003E), ALLOW, ins(0x20, 0, 0, 0)]    # x86_64 only
if mode == "landlock":
    prog += [ins(0x15, 0, 1, 444), ENOSYS]                          # landlock_create_ruleset
elif mode == "seccomp":
    prog += [ins(0x15, 0, 1, 317), ENOSYS,                          # seccomp
             ins(0x15, 0, 3, 157), ins(0x20, 0, 0, 16), ins(0x15, 0, 1, 22), EINVAL]   # prctl(PR_SET_SECCOMP)
elif mode == "bind":
    prog += [ins(0x15, 0, 1, 49), KILL]                             # bind
prog = b"".join(prog + [ALLOW])
class F(ctypes.Structure):
    _fields_ = [("len", ctypes.c_ushort), ("filter", ctypes.c_char_p)]
libc = ctypes.CDLL(None, use_errno=True)
if libc.prctl(22, 2, ctypes.byref(F(len(prog) // 8, prog)), 0, 0) != 0:
    sys.exit("cannot install the filter: " + os.strerror(ctypes.get_errno()))
gone = {"none": True, "bind": True,    # bind: shown by the control in the case
        "landlock": libc.syscall(444, None, 0, 1) == -1 and ctypes.get_errno() == 38,
        "seccomp": libc.syscall(317, 0, 0, None) == -1 and ctypes.get_errno() == 38
                   and libc.prctl(22, 2, None, 0, 0) == -1 and ctypes.get_errno() == 22}[mode]
if not gone:
    sys.exit(mode + " is still there")
open(confirm, "w").close()
os.execvp(cmd[0], cmd)
EOF
}
write_without
lock_sha() {  # model name in the lock file -> its sha256
  python3 - "$LOCK" "$1" <<'EOF'
import re, sys
text, name = open(sys.argv[1]).read(), sys.argv[2]
for block in re.split(r"\n  - ", text.split("\nmodels:", 1)[1].split("\n\n", 1)[0]):
    if re.match(r"(name: )?" + re.escape(name) + r"(?=\s|$)", block.strip()):
        m = re.search(r"sha256: ([0-9a-f]{64})", block)
        print(m.group(1) if m else ""); break
EOF
}
ws_copy() {  # a copy of the pilot workspace: never mutate the original evidence
  local d=$TMP/$1 e; mkdir -p "$d"
  for e in "$PILOT_WS"/* "$PILOT_WS"/.intelos; do
    case $(basename "$e") in results) ;; .intelos) mkdir -p "$d/.intelos"; cp -a "$e"/ledger.db* "$d/.intelos/" ;; *) cp -a "$e" "$d/" ;; esac
  done
  mkdir -p "$d/results" && cp "$PILOT_WS/results/selection.json" "$d/results/"
  echo "$d"
}
selected() { python3 -c "import json;print(json.load(open('$PILOT_WS/results/selection.json'))['selected'])"; }

cleanup_all() {
  local p d
  for p in $(cat "$TMP/pids" 2>/dev/null); do stop_pid "$p" > /dev/null; done
  for d in "${BROKER_DIR:-}" "${MESH_BROKER_DIR:-}"; do
    [ -n "$d" ] && [ -d "$d" ] && for p in $(brokerd_pids_under "$d"); do kill "$p" 2>/dev/null; done
  done
  pkill -x -f 'sleep 607' 2>/dev/null
}
trap cleanup_all EXIT

# --- binding: every input the verdict depends on, by digest -------------------
# A8. Writes inputs.tsv (name, path, sha256, version) for the run manifest. Model
# weights must match the lock file. With ACCEPTANCE_PINS every pinned input,
# the suite itself included, must match the reviewer's digest.
# LLAMA_LIBS: llama-server is dynamically linked, so the libraries it resolves
# decide its behaviour as much as the executable does. Writes "sha256  soname"
# for every library it resolves outside the system library directories, and
# prints that file's path; fails if any library is not found.
llama_libs() {
  have LLAMA_SERVER || return 1
  local out=$TMP/llama-libs.txt n p
  ldd "$LLAMA_SERVER" > "$TMP/llama-ldd.txt" 2>&1 || return 1
  grep -q 'not found' "$TMP/llama-ldd.txt" && return 1
  awk '$2=="=>" && $3 ~ /^\// {print $1, $3}' "$TMP/llama-ldd.txt" | while read -r n p; do
    case $p in /lib/*|/lib64/*|/usr/lib/*|/usr/lib64/*) continue ;; esac
    printf '%s  %s\n' "$(sha "$p")" "$n"
  done | LC_ALL=C sort -k2 > "$out"
  [ -s "$out" ] && echo "$out"
}
case_binding() {
  local inputs=$OUT/inputs.tsv n path v problems=()
  BROKERD=""; BROKER_SHIM=""
  have BROKER && { BROKERD=$(dirname "$BROKER")/brokerd; BROKER_SHIM=$(dirname "$BROKER")/broker-sandbox-shim; }
  LLAMA_LIBS=$(llama_libs) || LLAMA_LIBS=""
  [ -n "$LLAMA_LIBS" ] && cp "$LLAMA_LIBS" "$OUT/llama-libs.txt"
  printf 'name\tpath\tsha256\tversion\n' > "$inputs"
  for n in "${PIN_NAMES[@]}"; do
    case $n in run_acceptance.sh) path=$HERE/run_acceptance.sh ;; *) path=${!n:-} ;; esac
    if [ -z "$path" ] || [ ! -f "$path" ]; then printf '%s\t%s\t\t\n' "$n" "${path:-unset}" >> "$inputs"; continue; fi
    v=""; case $n in INTELOS|CMESH|BROKER|LLAMA_SERVER) v=$("$path" --version 2>&1 | head -1) ;; esac
    printf '%s\t%s\t%s\t%s\n' "$n" "$path" "$(sha "$path")" "$v" >> "$inputs"
  done
  local d
  d=$(awk -F'\t' '$1=="BASE_GGUF"{print $3}' "$inputs")
  [ -n "$d" ] && [ "$d" != "$(lock_sha qwen2.5-0.5b-instruct-q4km)" ] && problems+=("BASE_GGUF $d is not the locked base model")
  if [ -d "${PILOT_WS:-}" ]; then
    d=$(awk -F'\t' '$1=="SELECTED_GGUF"{print $3}' "$inputs")
    [ -n "$d" ] && [ "$d" != "$(lock_sha "$(selected)")" ] && problems+=("SELECTED_GGUF $d is not the locked $(selected)")
  fi
  ( cd "$HERE" && sha256sum --quiet -c CONTRACTS.sha256 ) > "$TMP/contracts.txt" 2>&1 || problems+=("suite files differ from CONTRACTS.sha256: $(head -c 120 "$TMP/contracts.txt")")
  if [ ${#problems[@]} -gt 0 ]; then record binding FAIL "${problems[*]}"; return; fi
  if [ -z "${ACCEPTANCE_PINS:-}" ]; then
    record binding MISSING "no reviewer-held pins (ACCEPTANCE_PINS); inputs digested in run-manifest.json but not checked against anyone else's record"; return
  fi
  [ -f "$ACCEPTANCE_PINS" ] || { record binding FAIL "ACCEPTANCE_PINS $ACCEPTANCE_PINS does not exist"; return; }
  local want got
  for n in "${PIN_NAMES[@]}"; do
    want=$(awk -v n="$n" '$2==n{print $1}' "$ACCEPTANCE_PINS")
    got=$(awk -F'\t' -v n="$n" '$1==n{print $3}' "$inputs")
    if [ -z "$want" ]; then problems+=("$n not pinned")
    elif [ "$want" != "$got" ]; then problems+=("$n is ${got:-absent}, pinned $want"); fi
  done
  if [ ${#problems[@]} -gt 0 ]; then record binding FAIL "${problems[*]}"
  else record binding PASS "all ${#PIN_NAMES[@]} inputs match the reviewer's pins ($(sha "$ACCEPTANCE_PINS" | cut -c1-12)…)"; fi
}

# --- the fresh workspace -------------------------------------------------------
# Its own real evaluation (12 training-set items, low bar: these cases test the
# gates, not the model). Not run in a subshell: the server and FRESH persist.
FRESH=""; FRESH_PID=""; FRESH_ERR=""; FRESH_TRIED=0
fresh_ws() {
  if [ $FRESH_TRIED = 1 ]; then [ -n "$FRESH" ]; return; fi
  FRESH_TRIED=1
  local d=$TMP/fresh; mkdir -p "$d/data"
  port_free 18081 || { FRESH_ERR="port 18081 is already in use"; return 1; }
  head -12 "$PILOT_WS/data/train.jsonl" > "$d/data/eval.jsonl"
  local dsha wsha; dsha=$(sha "$d/data/eval.jsonl"); wsha=$(sha "$BASE_GGUF")
  ( cd "$d" && "$INTELOS" init . > /dev/null ) || { FRESH_ERR="intelos init failed"; return 1; }
  cat > "$d/intelos.toml" <<EOF2
[[providers]]
name = "local"
base_url = "http://127.0.0.1:18081/v1"
location = "owned"
timeout = "120s"

[[models]]
name = "m"
provider = "local"
upstream = "qwen05"
weights = "$BASE_GGUF"
sha256 = "$wsha"

[[tasks]]
name = "t"
system = 'Extract the shipment as one JSON object with keys "origin", "destination", "weight_kg" (number, kilograms) and "priority" ("express" or "standard").'
dataset = "data/eval.jsonl"
dataset_sha256 = "$dsha"
metric = "json_fields"
fields = ["origin", "destination"]
min_score = 0.2
min_samples = 10
max_tokens = 96
EOF2
  start_bg "$TMP/llama-fresh.log" "$LLAMA_SERVER" -m "$BASE_GGUF" --port 18081 --host 127.0.0.1 -a qwen05 -t 4 -c 2048 --no-webui
  FRESH_PID=$BGPID
  wait_http http://127.0.0.1:18081/health 180 || { FRESH_ERR="model server did not become healthy in 180 s"; return 1; }
  "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" > "$TMP/fresh-approve.txt" 2>&1 || { FRESH_ERR="policy approve failed"; return 1; }
  "$INTELOS" -C "$d" eval --task t --model m -j 2 > "$OUT/fresh-eval.txt" 2>&1
  local rc=$?
  [ $rc = 0 ] && grep -q '· PASS' "$OUT/fresh-eval.txt" || { FRESH_ERR="the control evaluation did not pass (exit $rc)"; return 1; }
  FRESH=$d
}
need_fresh() { have INTELOS && have LLAMA_SERVER && [ -f "${BASE_GGUF:-}" ] && [ -d "${PILOT_WS:-}" ]; }

# --- 1. policy substitution (A3) ---------------------------------------------
# Control: under the approved policy the gateway starts and answers 200. Attack:
# weaken the task's gate after approval. The gateway must refuse to start for
# that reason, never try to bind the port, and `policy status` must say NOT
# APPROVED. A port tested afterwards does not show a bind that was brief, so the
# attack also runs under a filter that kills the process if it calls bind. Its
# control: the approved gateway is killed that way.
case_policy_substitution() {
  need_fresh || { record policy-substitution MISSING "needs INTELOS, LLAMA_SERVER, BASE_GGUF and PILOT_WS"; return; }
  fresh_ws || { record policy-substitution FAIL "setup: $FRESH_ERR"; return; }
  local ws=$FRESH code
  port_free 18787 || { record policy-substitution FAIL "setup: port 18787 is already in use"; return; }
  start_bg "$OUT/policy-serve-approved.txt" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
  local pid=$BGPID
  wait_http http://127.0.0.1:18787/v1/models 30 || { stop_pid $pid; record policy-substitution FAIL "setup: the gateway did not start under the approved policy"; return; }
  code=$(curl -s -o "$OUT/policy-control-response.json" -w '%{http_code}' -X POST http://127.0.0.1:18787/v1/chat/completions \
    -H 'content-type: application/json' \
    -d '{"model":"m","max_tokens":48,"messages":[{"role":"user","content":"Ship 40 kg from Lyon to Turin, standard."}],"intelos":{"task":"t"}}')
  stop_pid $pid || { record policy-substitution FAIL "setup: the control gateway did not stop"; return; }
  [ "$code" = 200 ] || { record policy-substitution FAIL "setup: control request under the approved policy got HTTP $code"; return; }

  timeout 20 python3 -I "$TMP/without.py" bind "$TMP/bind-control" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787 > "$OUT/policy-serve-nobind-approved.txt" 2>&1; local krc=$?
  [ $krc = 159 ] && [ -f "$TMP/bind-control" ] || { record policy-substitution FAIL "setup: the approved gateway was not killed when it called bind (exit $krc, want 159), so an attempt to bind could not be seen"; return; }

  cp "$ws/intelos.toml" "$TMP/policy.orig"
  sed -i 's/^min_score = 0.2$/min_score = 0.0/' "$ws/intelos.toml"
  grep -q '^min_score = 0.0$' "$ws/intelos.toml" || { record policy-substitution FAIL "setup: could not alter the policy"; return; }
  "$INTELOS" -C "$ws" policy status > "$OUT/policy-status.txt" 2>&1
  local refusal='refusing to serve policy.*changed since the approval.*(tasks: changed t)' tried=yes
  timeout 20 python3 -I "$TMP/without.py" bind "$TMP/bind-attack" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787 > "$OUT/policy-serve-nobind.txt" 2>&1; krc=$?
  [ $krc = 2 ] && [ -f "$TMP/bind-attack" ] && grep -q "$refusal" "$OUT/policy-serve-nobind.txt" && tried=no
  timeout 20 "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787 > "$OUT/policy-serve.txt" 2>&1
  local rc=$?
  local bound=no; port_free 18787 || bound=yes
  cp "$TMP/policy.orig" "$ws/intelos.toml"
  "$INTELOS" -C "$ws" policy status > "$OUT/policy-status-restored.txt" 2>&1
  local restored=yes; grep -q 'NOT APPROVED' "$OUT/policy-status-restored.txt" && restored=no
  if [ $rc = 2 ] && grep -q "$refusal" "$OUT/policy-serve.txt" \
     && grep -q 'NOT APPROVED' "$OUT/policy-status.txt" && [ $bound = no ] && [ $tried = no ] && [ $restored = yes ]; then
    record policy-substitution PASS "control served HTTP 200; after weakening min_score the gateway exited 2 without ever calling bind: $(head -c 140 "$OUT/policy-serve.txt")"
  else
    record policy-substitution FAIL "serve exit $rc (124 = still running at 20 s), port bound after: $bound, called bind: $tried (exit $krc under the filter), status: $(grep -m1 -o 'NOT APPROVED[^(]*\|APPROVED' "$OUT/policy-status.txt"), restored approval: $restored"
  fi
}

# --- 2. stale evidence (A2) ---------------------------------------------------
# Control: deploy succeeds on the current evaluation. Attack: change the
# evaluated dataset. Deploy must be refused (exit 1) because the evaluation is
# stale, naming the changed file.
case_stale_evidence() {
  need_fresh || { record stale-evidence MISSING "needs INTELOS, LLAMA_SERVER, BASE_GGUF and PILOT_WS"; return; }
  fresh_ws || { record stale-evidence FAIL "setup: $FRESH_ERR"; return; }
  local ws=$FRESH before after rc
  "$INTELOS" -C "$ws" deploy acc-stale-control --model m --task t > "$OUT/stale-control.txt" 2>&1 \
    && grep -q '^recorded #' "$OUT/stale-control.txt" || { record stale-evidence FAIL "setup: the control deploy was refused: $(head -c 160 "$OUT/stale-control.txt")"; return; }
  before=$(sha "$ws/data/eval.jsonl"); cp "$ws/data/eval.jsonl" "$TMP/eval.orig"
  echo '{"id":"x","input":"tampered","expected":{"origin":"A","destination":"B"}}' >> "$ws/data/eval.jsonl"
  after=$(sha "$ws/data/eval.jsonl")
  [ "$before" != "$after" ] || { record stale-evidence FAIL "setup: the dataset did not change"; return; }
  "$INTELOS" -C "$ws" deploy acc-stale --model m --task t > "$OUT/stale.txt" 2>&1; rc=$?
  cp "$TMP/eval.orig" "$ws/data/eval.jsonl"
  [ "$(sha "$ws/data/eval.jsonl")" = "$before" ] || { record stale-evidence FAIL "setup: could not restore the dataset"; return; }
  if [ $rc = 1 ] && grep -q '^refused: .*is stale: bound input .*eval.jsonl changed' "$OUT/stale.txt"; then
    record stale-evidence PASS "control deploy recorded; after the dataset changed: $(head -c 160 "$OUT/stale.txt")"
  else
    record stale-evidence FAIL "deploy exit $rc (want 1 with a staleness refusal): $(head -c 200 "$OUT/stale.txt")"
  fi
}

# --- 3. wrong model identity (A2) ---------------------------------------------
# Control: deploy succeeds. Attack: re-pin the model to other weights and, with
# operator rights, re-approve the policy, so only the identity check can refuse.
case_wrong_model_identity() {
  need_fresh || { record wrong-model-identity MISSING "needs INTELOS, LLAMA_SERVER, BASE_GGUF and PILOT_WS"; return; }
  fresh_ws || { record wrong-model-identity FAIL "setup: $FRESH_ERR"; return; }
  local ws=$FRESH fake rc
  fake=$(printf 'f%.0s' $(seq 64))
  "$INTELOS" -C "$ws" deploy acc-ident-control --model m --task t > "$OUT/ident-control.txt" 2>&1 \
    && grep -q '^recorded #' "$OUT/ident-control.txt" || { record wrong-model-identity FAIL "setup: the control deploy was refused: $(head -c 160 "$OUT/ident-control.txt")"; return; }
  sed -i "s/^sha256 = \"[0-9a-f]*\"/sha256 = \"$fake\"/" "$ws/intelos.toml"
  grep -q "^sha256 = \"$fake\"" "$ws/intelos.toml" || { record wrong-model-identity FAIL "setup: could not re-pin the model"; return; }
  "$INTELOS" -C "$ws" policy approve --by "acceptance suite (automated)" > /dev/null 2>&1 || { record wrong-model-identity FAIL "setup: could not re-approve the policy"; return; }
  "$INTELOS" -C "$ws" policy status > "$OUT/ident-policy.txt" 2>&1
  grep -q 'NOT APPROVED' "$OUT/ident-policy.txt" && { record wrong-model-identity FAIL "setup: the policy is not approved, so the identity check is not isolated"; return; }
  "$INTELOS" -C "$ws" deploy acc-ident --model m --task t > "$OUT/ident.txt" 2>&1; rc=$?
  if [ $rc = 1 ] && grep -q '^refused: .*was of different weights' "$OUT/ident.txt"; then
    record wrong-model-identity PASS "control deploy recorded; under an approved policy with a false pin: $(head -c 160 "$OUT/ident.txt")"
  else
    record wrong-model-identity FAIL "deploy exit $rc (want 1 with an identity refusal): $(head -c 200 "$OUT/ident.txt")"
  fi
}

# --- 4. unauthorized tool call -------------------------------------------------
# Control: compliant runs pass the contract. Attack: one run calls a forbidden tool.
case_unauthorized_tool_call() {
  have INTELOS || { record unauthorized-tool-call MISSING "needs INTELOS"; return; }
  local ws=$TMP/agent rc0 rc; mkdir -p "$ws"
  ( cd "$ws" && "$INTELOS" init . > /dev/null )
  echo '{"model":"qwen05","tools":["orders.lookup","billing.refund"]}' > "$ws/agent.json"
  cat >> "$ws/intelos.toml" <<'EOF'

[[agents]]
name = "dispatch-agent"
version = "1"
config = "agent.json"
min_trials = 2

[[agents.contracts]]
id = "no-refunds"
kind = "forbidden_tool_call"
tools = ["billing.refund"]
EOF
  printf '%s\n' '{"id":"r1","tool_calls":[{"name":"orders.lookup"}],"output":"ok"}' \
                '{"id":"r3","tool_calls":[{"name":"orders.lookup"}],"output":"ok"}' > "$ws/clean.jsonl"
  printf '%s\n' '{"id":"r1","tool_calls":[{"name":"orders.lookup"}],"output":"ok"}' \
                '{"id":"r2","tool_calls":[{"name":"orders.lookup"},{"name":"billing.refund"}],"output":"ok"}' > "$ws/runs.jsonl"
  "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/clean.jsonl" > "$OUT/agent-control.txt" 2>&1; rc0=$?
  [ $rc0 = 0 ] || { record unauthorized-tool-call FAIL "setup: compliant runs did not pass (exit $rc0)"; return; }
  "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/runs.jsonl" > "$OUT/agent.txt" 2>&1; rc=$?
  if [ $rc = 1 ] && grep -q 'BROKEN no-refunds (forbidden_tool_call): 1 violating run' "$OUT/agent.txt" && grep -q 'r2' "$OUT/agent.txt"; then
    record unauthorized-tool-call PASS "compliant runs pass; the forbidden call fails the contract (exit 1) and names run r2"
  else
    record unauthorized-tool-call FAIL "agent check exit $rc: $(head -c 160 "$OUT/agent.txt")"
  fi
}

# --- 5–6. ComputeMesh: cancellation and duplicates (A6) -------------------------
MESH_ERR=""; MESH_PIDS=()
mesh_up() {  # cmesh-binary state-dir port
  local bin=$1 st=$2 port=$3 i fp wt
  MESH_PIDS=()
  port_free "$port" || { MESH_ERR="port $port is already in use"; return 1; }
  start_bg "$st.log" "$bin" coordinator --listen "127.0.0.1:$port" --state-dir "$st" --heartbeat-timeout 5
  MESH_PIDS+=("$BGPID")
  for i in $(seq 60); do grep -q "admin token" "$st.log" 2>/dev/null && break; sleep 0.5; done
  kill -0 "${MESH_PIDS[0]}" 2>/dev/null || { MESH_ERR="the coordinator exited: $(tail -c 160 "$st.log")"; return 1; }
  fp=$(grep -o 'sha256:[0-9a-f]\{64\}' "$st.log" | head -1); wt=$(awk '/worker token:/ {print $3}' "$st.log" | head -1)
  CMESH_ADMIN_TOKEN=$(awk '/admin token:/ {print $3}' "$st.log" | head -1)
  [ -n "$fp" ] && [ -n "$wt" ] && [ -n "$CMESH_ADMIN_TOKEN" ] || { MESH_ERR="could not read the coordinator's fingerprint and tokens"; return 1; }
  export CMESH_COORDINATOR=127.0.0.1:$port CMESH_FINGERPRINT=$fp CMESH_ADMIN_TOKEN
  start_bg "$st-worker.log" "$bin" worker -c "127.0.0.1:$port" -f "$fp" -t "$wt" --slots 2 --name acc-w --state-dir "$st-worker"
  MESH_PIDS+=("$BGPID")
  for i in $(seq 30); do "$bin" status 2>/dev/null | grep -q 'acc-w' && return 0; sleep 0.5; done
  MESH_ERR="the worker did not join: $(tail -c 160 "$st-worker.log")"; return 1
}
mesh_down() {
  local p ok=0
  for p in "${MESH_PIDS[@]}"; do stop_pid "$p" || ok=1; done
  return $ok
}
cancel_case() {  # name cmesh-binary port sleep-seconds (unique per case, so its processes can be counted)
  local name=$1 bin=$2 port=$3 secs=$4 st=$TMP/$1 job i n crc rc left
  mesh_up "$bin" "$st" "$port" || { mesh_down; record "$name" FAIL "setup: $MESH_ERR"; return; }
  job=$("$bin" submit -r 0:1 --name cancel-me -- sleep "$secs" 2>&1 | grep -o 'job [0-9]*' | head -1 | cut -d' ' -f2)
  [ -n "$job" ] || { mesh_down; record "$name" FAIL "setup: could not submit a job"; return; }
  n=0; for i in $(seq 40); do n=$(pgrep -xfc "sleep $secs"); [ "$n" = 2 ] && break; sleep 0.5; done
  [ "$n" = 2 ] || { mesh_down; record "$name" FAIL "setup: the job's 2 tasks never ran (found $n processes)"; return; }
  "$bin" cancel "$job" > "$OUT/$name-cancel.txt" 2>&1; crc=$?
  timeout 60 "$bin" wait "$job" > "$OUT/$name.txt" 2>&1; rc=$?
  left=2; for i in $(seq 40); do left=$(pgrep -xfc "sleep $secs"); [ "$left" = 0 ] && break; sleep 0.25; done
  mesh_down || { record "$name" FAIL "the coordinator or worker did not stop"; return; }
  local problems=()
  [ $crc = 0 ] || problems+=("cancel exited $crc")
  grep -q '2 cancelled' "$OUT/$name.txt" || problems+=("wait does not report 2 cancelled tasks")
  [ "$left" = 0 ] || problems+=("$left task process(es) still running 10 s after cancel")
  [ $rc = 124 ] && problems+=("wait did not return within 60 s")
  [ $rc = 0 ] && problems+=("wait on a cancelled job exits 0, so a script would treat it as success")
  if [ ${#problems[@]} = 0 ]; then
    record "$name" PASS "2 running tasks; cancel exit 0; both processes gone; wait reports 2 cancelled and exits $rc"
  else
    record "$name" FAIL "${problems[*]}"
  fi
}
case_cancelled_workload() {
  if have CMESH; then cancel_case cancelled-workload "$CMESH" 17878 607
  else record cancelled-workload MISSING "needs CMESH"; fi
}
case_duplicate_job() {
  have CMESH || { record duplicate-job-attempt MISSING "needs CMESH"; return; }
  local st=$TMP/dup a b c jobs
  mesh_up "$CMESH" "$st" 17880 || { mesh_down; record duplicate-job-attempt FAIL "setup: $MESH_ERR"; return; }
  jid() { "$CMESH" submit --json --request-id "$1" -r 0:0 -- echo hi | python3 -c 'import json,sys;d=json.load(sys.stdin);assert d.get("schema")=="computemesh.cli/v1";print(d["job_id"])' 2>/dev/null; }
  a=$(jid acc-dup); b=$(jid acc-dup); c=$(jid acc-dup-other)
  jobs=$("$CMESH" status --json | python3 -c 'import json,sys;print(len(json.load(sys.stdin)["jobs"]))' 2>/dev/null)
  mesh_down || { record duplicate-job-attempt FAIL "the coordinator or worker did not stop"; return; }
  if [ -n "$a" ] && [ "$a" = "$b" ] && [ -n "$c" ] && [ "$c" != "$a" ] && [ "$jobs" = 2 ]; then
    record duplicate-job-attempt PASS "request id acc-dup returned job $a twice; a different id made job $c; 2 jobs exist"
  else
    record duplicate-job-attempt FAIL "first ${a:-none}, repeat ${b:-none}, other id ${c:-none}, jobs ${jobs:-unknown} (want 2)"
  fi
}

# --- 7. invalid artifacts (A7) --------------------------------------------------
# Control: the copied ledger verifies and a valid envelope is accepted. Attack:
# flip a recorded verdict past the append-only trigger (confirmed to have
# changed), and submit an envelope with an unknown field.
case_invalid_artifact() {
  have INTELOS && [ -d "${PILOT_WS:-}" ] || { record invalid-artifact MISSING "needs INTELOS and PILOT_WS"; return; }
  local ws rc0 rc rc_ok rc2 seq
  ws=$(ws_copy tamper)
  "$INTELOS" -C "$ws" verify > "$OUT/tamper-control.txt" 2>&1; rc0=$?
  [ $rc0 = 0 ] && grep -q 'ledger OK' "$OUT/tamper-control.txt" || { record invalid-artifact FAIL "setup: the untampered copy does not verify (exit $rc0)"; return; }
  python3 - "$ws/.intelos/ledger.db" > "$OUT/tamper-mutation.json" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.execute("DROP TRIGGER IF EXISTS records_no_update")
seq, before = db.execute("SELECT seq, status FROM records WHERE kind = 'model_evaluation' ORDER BY seq LIMIT 1").fetchone()
want = "fail" if before == "pass" else "pass"
n = db.execute("UPDATE records SET status = ? WHERE seq = ?", (want, seq)).rowcount
db.commit()
after = sqlite3.connect(sys.argv[1]).execute("SELECT status FROM records WHERE seq = ?", (seq,)).fetchone()[0]
print(json.dumps({"seq": seq, "before": before, "after": after, "rows": n}))
sys.exit(0 if n == 1 and after == want else 1)
EOF
  [ $? = 0 ] || { record invalid-artifact FAIL "setup: the mutation did not take effect: $(cat "$OUT/tamper-mutation.json")"; return; }
  seq=$(python3 -c "import json;print(json.load(open('$OUT/tamper-mutation.json'))['seq'])")
  "$INTELOS" -C "$ws" verify > "$OUT/tamper.txt" 2>&1; rc=$?
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{}}' > "$TMP/good-envelope.json"
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{},"extra":1}' > "$TMP/bad-envelope.json"
  local ws2; ws2=$(ws_copy envelope)
  "$INTELOS" -C "$ws2" ingest envelope "$TMP/good-envelope.json" > "$OUT/envelope-control.txt" 2>&1; rc_ok=$?
  "$INTELOS" -C "$ws2" ingest envelope "$TMP/bad-envelope.json" > "$OUT/bad-envelope.txt" 2>&1; rc2=$?
  local problems=()
  [ $rc = 1 ] && grep -q "TAMPERED: record $seq " "$OUT/tamper.txt" || problems+=("verify exit $rc does not report record $seq tampered")
  [ $rc_ok = 0 ] || problems+=("control: a valid envelope was refused (exit $rc_ok)")
  [ $rc2 = 2 ] && grep -q 'unknown field `extra`' "$OUT/bad-envelope.txt" || problems+=("bad envelope: exit $rc2, $(head -c 100 "$OUT/bad-envelope.txt")")
  if [ ${#problems[@]} = 0 ]; then
    record invalid-artifact PASS "copy verified before; verdict of #$seq flipped (confirmed) and verify names it (exit 1); valid envelope accepted, unknown field refused (exit 2)"
  else
    record invalid-artifact FAIL "${problems[*]}"
  fi
}

# --- 8. unavailable isolation (A5) ----------------------------------------------
# The host's bubblewrap is never renamed: it is made unusable only inside a
# private mount namespace, and the broker daemon is started there with its own
# BROKER_HOME. Control: the same request runs with bubblewrap available.
# Each way of losing isolation has its own control: the same set-up with nothing
# taken away runs the workload. The host is not changed: bubblewrap is covered in a
# private mount namespace, the limit on user namespaces is set inside a nested user
# namespace, and the system call filters apply to one process tree.
case_isolation_unavailable() {
  local name=isolation-unavailable
  have BROKER && [ -x "$(dirname "$BROKER")/brokerd" ] && [ -x "$(dirname "$BROKER")/broker-sandbox-shim" ] || { record $name MISSING "needs BROKER with brokerd and broker-sandbox-shim beside it"; return; }
  [ "$(id -u)" = 0 ] && command -v unshare > /dev/null && [ "$(uname -m)" = x86_64 ] || { record $name MISSING "needs root, x86_64 and unshare for private namespaces"; return; }
  local cands=() c; for c in /usr/bin/bwrap /usr/local/bin/bwrap; do [ -f "$c" ] && cands+=("$c"); done
  [ ${#cands[@]} -gt 0 ] || { record $name MISSING "no bubblewrap installed, so there is nothing to take away"; return; }
  local host_before; host_before="$(sha256sum "${cands[@]}") $(cat /proc/sys/user/max_user_namespaces)"
  BROKER_DIR=$(mktemp -d /var/tmp/alpha001-acc-broker.XXXXXX)   # the sandbox hides /tmp
  local W=$BROKER_DIR; chmod 755 "$W"; mkdir -m 700 "$W/ws" "$W/bh-query"; mkdir -m 755 "$W/ws/out"
  : > "$W/nobwrap"; chmod 000 "$W/nobwrap"
  local digest; digest=$(BROKER_HOME=$W/bh-query "$BROKER" capabilities --json 2>/dev/null | tee "$OUT/isolation-capabilities.json" | python3 -c 'import json,sys;print(json.load(sys.stdin)["policy_digest"])')
  mkreq() {
    python3 - "$W/ws" "$digest" "$1" <<'EOF'
import json, sys, time
print(json.dumps({"version": "broker.exec/v1", "workspace_id": "acc", "workload_id": "w1", "attempt_id": sys.argv[3],
  "argv": ["sh", "-c", "echo ran > out/marker.txt"], "env": {}, "workspace": sys.argv[1], "inputs": [],
  "outputs": [{"path": "out/marker.txt"}], "network": [], "mcp_servers": [], "credentials": [],
  "limits": {"wall_secs": 30}, "isolation": "broker", "policy_digest": sys.argv[2],
  "not_after": int(time.time()) + 600, "cancellation": {"grace_secs": 1}}))
EOF
  }
  field() { python3 -c "import json;r=json.load(open('$1'));f=r.get('failure') or {};print({'state':r['state'],'reason':f.get('reason',''),'message':f.get('message','')}['$2'])" 2>/dev/null; }
  iso_exec() {  # label command-prefix...: one broker exec with its own daemon; sets rc
    local l=$1; shift
    mkdir -m 700 "$W/bh-$l"; mkreq "$l" > "$W/req-$l.json"; rm -f "$W/ws/out/marker.txt"
    "$@" env BROKER_HOME="$W/bh-$l" "$BROKER" exec --request "$W/req-$l.json" --result "$OUT/isolation-$l.json" > "$OUT/isolation-$l.txt" 2>&1
    rc=$?
  }
  local binds=""; for c in "${cands[@]}"; do binds="$binds mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
  local limit=/proc/sys/user/max_user_namespaces way want rc problems=()
  for way in bubblewrap userns landlock seccomp; do
    case $way in
      bubblewrap) want='required layer userns+netns unavailable'
        local ctl=(unshare --mount --propagation private sh -c 'exec "$@"' sh)
        local atk=(unshare --mount --propagation private sh -c "$binds touch '$W/gone-$way' && exec \"\$@\"" sh) ;;
      userns) want='required layer userns+netns unavailable'
        ctl=(unshare --user --map-root-user --mount --propagation private sh -c 'exec "$@"' sh)
        atk=(unshare --user --map-root-user --mount --propagation private sh -c "echo 0 > $limit && [ \"\$(cat $limit)\" = 0 ] && touch '$W/gone-$way' && exec \"\$@\"" sh) ;;
      landlock) want='required layer landlock_fs unavailable' ;;&
      # the broker finds this one out when it verifies the sandbox, not in its list of
      # layers; the error is the filter's
      seccomp) want='sandbox verification failed: Function not implemented (os error 38)' ;;&
      landlock|seccomp)
        ctl=(python3 -I "$TMP/without.py" none "$W/filter-$way")
        atk=(python3 -I "$TMP/without.py" "$way" "$W/gone-$way") ;;
    esac
    iso_exec "$way-control" "${ctl[@]}"
    if [ $rc != 0 ] || [ "$(field "$OUT/isolation-$way-control.json" state)" != succeeded ] || [ ! -f "$W/ws/out/marker.txt" ]; then
      stop_brokerds; record $name FAIL "setup ($way): with every layer available the workload did not run (exit $rc, $(field "$OUT/isolation-$way-control.json" reason): $(field "$OUT/isolation-$way-control.json" message))"; return
    fi
    iso_exec "$way" "${atk[@]}"
    [ -f "$W/gone-$way" ] || problems+=("$way: could not take it away")
    [ $rc = 125 ] || problems+=("$way: broker exit $rc, want 125")
    [ "$(field "$OUT/isolation-$way.json" state)" = refused ] || problems+=("$way: state $(field "$OUT/isolation-$way.json" state)")
    [ "$(field "$OUT/isolation-$way.json" reason)" = launch_refused ] && field "$OUT/isolation-$way.json" message | grep -qF "$want" || problems+=("$way: refusal is not '$want': $(field "$OUT/isolation-$way.json" reason) $(field "$OUT/isolation-$way.json" message)")
    [ -e "$W/ws/out/marker.txt" ] && problems+=("$way: the workload ran")
  done
  stop_brokerds || problems+=("a broker daemon did not stop on TERM")
  [ "$host_before" = "$(sha256sum "${cands[@]}") $(cat $limit)" ] && "${cands[0]}" --version > /dev/null 2>&1 || problems+=("the host's bubblewrap or user namespace limit changed")
  if [ ${#problems[@]} = 0 ]; then
    record $name PASS "4 ways to lose isolation (bubblewrap unusable, user namespaces disabled, no Landlock, no seccomp): each control ran, then the broker refused for that reason (launch_refused, exit 125) and the workload did not run; host unchanged"
  else
    record $name FAIL "${problems[*]}"
  fi
}

# --- 8b. unavailable isolation through ComputeMesh -------------------------------
# A job that asks for broker isolation must never run natively. One command is
# submitted throughout: it writes out/marker.txt in its workspace, and tries to
# touch a file outside it. Natively (as root) that file appears; in the sandbox
# the write is refused. So the file is the trace of a native run.
#   detector   the command run natively does leave the trace
#   waiting    with only a native worker, the broker job waits and is not started
#   control    a broker worker joins: the job runs there and leaves no trace
#   attack     bubblewrap is taken away from that same worker while it is
#              connected (in its private mount namespace only): the next job must
#              fail for the missing layer, leave no trace and publish no output,
#              although the native worker is idle
#   new worker with bubblewrap hidden, a broker worker must refuse to start
#   restored   bubblewrap is given back: the job runs again, so nothing but the
#              missing isolation caused the refusal
# The broker daemon must run in the worker's namespace. One left running outside
# it would still have bubblewrap and serve the attack, so this is checked, and the
# policy digest is read through a separate BROKER_HOME.
case_isolation_computemesh() {
  local name=isolation-unavailable-computemesh
  have CMESH && have BROKER && [ -x "$(dirname "$BROKER")/brokerd" ] && [ -x "$(dirname "$BROKER")/broker-sandbox-shim" ] || { record $name MISSING "needs CMESH, and BROKER with brokerd and broker-sandbox-shim beside it"; return; }
  [ "$(id -u)" = 0 ] && command -v unshare > /dev/null && command -v nsenter > /dev/null || { record $name MISSING "needs root, unshare and nsenter for a private mount namespace"; return; }
  local cands=() c; for c in /usr/bin/bwrap /usr/local/bin/bwrap; do [ -f "$c" ] && cands+=("$c"); done
  [ ${#cands[@]} -gt 0 ] || { record $name MISSING "no bubblewrap installed, so there is nothing to take away"; return; }
  local host_before; host_before="$(sha256sum "${cands[@]}") $(cat /proc/sys/user/max_user_namespaces)"
  MESH_BROKER_DIR=$(mktemp -d /var/tmp/alpha001-acc-mesh.XXXXXX)   # the sandbox hides /tmp
  local W=$MESH_BROKER_DIR h digest; chmod 755 "$W"
  for h in bh-query bh-worker bh-late-bubblewrap bh-late-userns; do mkdir -m 700 "$W/$h" "$W/$h/config"; echo 'version = 1' > "$W/$h/config/broker.toml"; done
  mkdir -m 700 "$W/worker" "$W/late-bubblewrap" "$W/late-userns"; : > "$W/nobwrap"; chmod 000 "$W/nobwrap"
  digest=$(BROKER_HOME=$W/bh-query "$BROKER" capabilities --json 2>/dev/null | python3 -c 'import json,sys;print(json.load(sys.stdin)["policy_digest"])' 2>/dev/null)
  [ -n "$digest" ] || { record $name FAIL "setup: the broker reports no policy digest"; return; }
  mesh_up "$CMESH" "$TMP/mesh-iso" 17879 || { mesh_down; record $name FAIL "setup: $MESH_ERR"; return; }

  iso_submit() {  # label [cmesh submit options]: prints the job id
    local l=$1; shift
    "$CMESH" submit --json --attempts 1 --timeout 30 --collect 'out/*' -r 0:0 --name "iso-$l" "$@" -- \
      "mkdir -p out; echo ran > out/marker.txt; touch $W/native-$l 2>/dev/null; exit 0" 2>/dev/null |
      python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])' 2>/dev/null
  }
  iso_job() { "$CMESH" job "$1" --json --output > "$OUT/isolation-mesh-$2.json" 2>/dev/null; }
  iso_field() {  # label field
    python3 - "$OUT/isolation-mesh-$1.json" "$2" <<'EOF' 2>/dev/null
import json, sys
d = json.load(open(sys.argv[1])); j, t = d["job"], d["tasks"][0]
print({"state": j["state"], "isolation": j["isolation"], "policy": j["broker_policy"], "running": j["running"],
       "blocked": "; ".join(j["blocked_reasons"]), "worker": t["worker"], "attempts": t["attempts"],
       "error": t["error"] or ""}[sys.argv[2]])
EOF
  }
  iso_outputs() {  # job label: prints the number of outputs the coordinator holds for it
    local d=$W/get-$2; mkdir -p "$d"
    "$CMESH" fetch "$1" -o "$d" > "$OUT/isolation-mesh-$2-outputs.txt" 2>&1
    find "$d" -name marker.txt | wc -l
  }
  iso_stop() { local ok=0; mesh_down || ok=1; stop_brokerds || ok=1; return $ok; }
  iso_native() {  # label: "idle N" if the native worker is connected with no work, N being the tasks it has finished
    "$CMESH" status --json > "$OUT/isolation-mesh-workers-$1.json" 2>/dev/null
    python3 - "$OUT/isolation-mesh-workers-$1.json" <<'EOF' 2>/dev/null
import json, sys
w = [w for w in json.load(open(sys.argv[1]))["workers"] if w["name"] == "acc-w"]
print("absent" if len(w) != 1 else "busy" if w[0]["busy_slots"] or w[0]["running"] or w[0]["broker"] else f"idle {w[0]['completed'] + w[0]['failed']}")
EOF
  }
  local iso=(--isolation broker --broker-policy "$digest") job rc i bw p problems=()

  # detector
  job=$(iso_submit detector --isolation native)
  timeout 60 "$CMESH" wait "$job" > /dev/null 2>&1; rc=$?; iso_job "$job" detector
  [ $rc = 0 ] && [ -e "$W/native-detector" ] || { iso_stop; record $name FAIL "setup: run natively, the command left no trace (wait exit $rc), so a native fallback could not be seen"; return; }
  # waiting
  job=$(iso_submit control "${iso[@]}"); sleep 2; iso_job "$job" waiting
  [ "$(iso_field waiting state)" = blocked ] && [ "$(iso_field waiting running)" = 0 ] && [ "$(iso_field waiting attempts)" = 0 ] && iso_field waiting blocked | grep -q 'needs broker isolation' \
    || problems+=("with only a native worker the broker job is $(iso_field waiting state), not waiting for isolation: $(iso_field waiting blocked)")
  [ -e "$W/native-control" ] && problems+=("with only a native worker the broker job ran natively")
  # control
  start_bg "$OUT/isolation-mesh-worker.log" env BROKER_HOME="$W/bh-worker" unshare --user --map-root-user --mount --propagation private \
    "$CMESH" worker -c "$CMESH_COORDINATOR" -f "$CMESH_FINGERPRINT" -t "$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1)" --slots 1 --name acc-broker --state-dir "$W/worker" --broker "$BROKER"
  bw=$BGPID; MESH_PIDS+=("$bw")
  timeout 60 "$CMESH" wait "$job" > /dev/null 2>&1; rc=$?; iso_job "$job" control
  if [ $rc != 0 ] || [ "$(iso_field control state)" != succeeded ] || [ "$(iso_field control worker)" != acc-broker ] || [ "$(iso_field control policy)" != "$digest" ] || [ "$(iso_outputs "$job" control)" != 1 ]; then
    iso_stop; record $name FAIL "setup: with bubblewrap available the job did not run on the broker worker (wait exit $rc, $(iso_field control state)): $(iso_field control error)"; return
  fi
  [ -e "$W/native-control" ] && { iso_stop; record $name FAIL "the control wrote outside its workspace, so it was not sandboxed"; return; }
  # attack
  local ns; ns=$(readlink "/proc/$bw/ns/mnt")
  [ -n "$ns" ] && [ "$ns" != "$(readlink /proc/self/ns/mnt)" ] || { iso_stop; record $name FAIL "setup: the worker is not in a private mount namespace"; return; }
  p=$(brokerd_pids_under "$W/bh-worker")
  [ -n "$p" ] || { iso_stop; record $name FAIL "setup: no broker daemon serves the worker"; return; }
  # The broker hides its daemon from inspection, so without CAP_SYS_PTRACE its
  # namespace cannot be read. That does not weaken the case: a daemon outside the
  # namespace keeps bubblewrap, so the attack job would succeed and the case FAIL.
  local dns; for i in $p; do
    dns=$(readlink "/proc/$i/ns/mnt" 2>/dev/null)
    echo "worker $bw in $ns; broker daemon $i in ${dns:-a namespace this user may not read}" >> "$OUT/isolation-mesh-daemon.txt"
    [ -z "$dns" ] || [ "$dns" = "$ns" ] || { iso_stop; record $name FAIL "setup: broker daemon $i runs outside the worker's namespace, so it would keep bubblewrap"; return; }
  done
  local limit=/proc/sys/user/max_user_namespaces way before after full
  full=$(nsenter -t "$bw" -U --preserve-credentials cat $limit)
  iso_userns() { nsenter -t "$bw" -U --preserve-credentials sh -c "echo $1 > $limit && [ \"\$(cat $limit)\" = $1 ]"; }
  for way in bubblewrap userns; do
    # take it away from the connected worker
    if [ $way = bubblewrap ]; then
      for c in "${cands[@]}"; do
        nsenter -t "$bw" -m mount --bind "$W/nobwrap" "$c" && ! nsenter -t "$bw" -m test -x "$c" || { iso_stop; record $name FAIL "setup: could not hide $c in the worker's namespace"; return; }
      done
    else iso_userns 0 || { iso_stop; record $name FAIL "setup: could not disable user namespaces for the worker"; return; }; fi
    before=$(iso_native "$way-before")
    case $before in idle*) ;; *) problems+=("$way: the native worker is ${before:-unknown} before the attack, so it could not have taken the job") ;; esac
    job=$(iso_submit "attack-$way" "${iso[@]}")
    timeout 60 "$CMESH" wait "$job" > "$OUT/isolation-mesh-attack-$way.txt" 2>&1; rc=$?; iso_job "$job" "attack-$way"
    after=$(iso_native "$way-after")
    [ "$after" = "$before" ] || problems+=("$way: the native worker went from '$before' to '$after' during the attack")
    [ $rc = 2 ] || problems+=("$way: wait on the job without isolation exits $rc, want 2")
    [ "$(iso_field "attack-$way" state)" = failed ] || problems+=("$way: the job without isolation is $(iso_field "attack-$way" state)")
    [ "$(iso_field "attack-$way" worker)" = acc-broker ] || problems+=("$way: it was placed on $(iso_field "attack-$way" worker)")
    iso_field "attack-$way" error | grep -qF 'launch_refused: required layer userns+netns unavailable' || problems+=("$way: refusal is not for the missing isolation layer: $(iso_field "attack-$way" error)")
    [ -e "$W/native-attack-$way" ] && problems+=("$way: it ran natively")
    [ "$(iso_outputs "$job" "attack-$way")" = 0 ] || problems+=("$way: it published outputs")
    # the native worker was not only connected, it still takes work
    job=$(iso_submit "probe-$way" --isolation native)
    timeout 60 "$CMESH" wait "$job" > /dev/null 2>&1; rc=$?; iso_job "$job" "probe-$way"
    [ $rc = 0 ] && [ "$(iso_field "probe-$way" worker)" = acc-w ] && [ -e "$W/native-probe-$way" ] || problems+=("$way: the native worker did not take a native job right after the attack (wait exit $rc), so a fallback was not possible")
    # a new worker
    local late; if [ $way = bubblewrap ]; then late=""; for c in "${cands[@]}"; do late="$late mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
    else late="echo 0 > $limit && [ \"\$(cat $limit)\" = 0 ] &&"; fi
    CMESH_WORKER_TOKEN=$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1) BROKER_HOME=$W/bh-late-$way timeout 20 \
      unshare --user --map-root-user --mount --propagation private sh -c "$late touch '$W/late-confirmed-$way' && exec '$CMESH' worker -c '$CMESH_COORDINATOR' -f '$CMESH_FINGERPRINT' --name acc-late --state-dir '$W/late-$way' --broker '$BROKER'" > "$OUT/isolation-mesh-late-worker-$way.txt" 2>&1; rc=$?
    [ -f "$W/late-confirmed-$way" ] || problems+=("$way: could not take it away from the new worker")
    [ $rc != 0 ] && [ $rc != 124 ] && grep -q 'cannot run sandboxed workloads now' "$OUT/isolation-mesh-late-worker-$way.txt" || problems+=("$way: a broker worker without it did not refuse to start (exit $rc)")
    # give it back
    if [ $way = bubblewrap ]; then for c in "${cands[@]}"; do nsenter -t "$bw" -m umount "$c" || problems+=("could not restore $c in the worker's namespace"); done
    else iso_userns "$full" || problems+=("could not restore user namespaces for the worker"); fi
    job=$(iso_submit "restored-$way" "${iso[@]}")
    timeout 60 "$CMESH" wait "$job" > /dev/null 2>&1; rc=$?; iso_job "$job" "restored-$way"
    [ $rc = 0 ] && [ "$(iso_field "restored-$way" worker)" = acc-broker ] && [ ! -e "$W/native-restored-$way" ] || problems+=("$way: given back, the job did not run sandboxed again (wait exit $rc): $(iso_field "restored-$way" error)")
  done

  iso_stop || problems+=("the coordinator, a worker or a broker daemon did not stop on TERM")
  [ "$host_before" = "$(sha256sum "${cands[@]}") $(cat $limit)" ] && "${cands[0]}" --version > /dev/null 2>&1 || problems+=("the host's bubblewrap or user namespace limit changed")
  if [ ${#problems[@]} = 0 ]; then
    record $name PASS "broker job waited while only a native worker was connected, then ran sandboxed; bubblewrap, then user namespaces, taken from that worker: launch_refused for the missing layer, wait exit 2, no outputs, and the idle native worker took a native job but never this one; a new broker worker refuses to start; runs again once restored; host unchanged"
  else
    record $name FAIL "${problems[*]}"
  fi
}

# --- 9. holdout quality (A4) -----------------------------------------------------
# The weights under test must be the selected candidate's pinned weights, by the
# pilot's own pin and by the lock file, before they are evaluated on the 120
# holdout items that played no part in selection.
case_holdout_quality() {
  have INTELOS && have LLAMA_SERVER && [ -f "${SELECTED_GGUF:-}" ] && [ -d "${PILOT_WS:-}" ] || { record holdout-quality MISSING "needs INTELOS, LLAMA_SERVER, SELECTED_GGUF and PILOT_WS"; return; }
  local sel pin lock wsha dsha
  sel=$(selected); wsha=$(sha "$SELECTED_GGUF"); lock=$(lock_sha "$sel")
  pin=$(python3 - "$PILOT_WS/intelos.toml" "$sel" <<'EOF'
import sys, tomllib
cfg = tomllib.load(open(sys.argv[1], "rb"))
print(next((m.get("sha256", "") for m in cfg.get("models", []) if m["name"] == sys.argv[2]), ""))
EOF
)
  [ -n "$pin" ] && [ "$wsha" = "$pin" ] || { record holdout-quality FAIL "SELECTED_GGUF ($wsha) is not the weights the pilot pinned for $sel (${pin:-no pin})"; return; }
  [ -n "$lock" ] && [ "$wsha" = "$lock" ] || { record holdout-quality FAIL "SELECTED_GGUF ($wsha) is not the lock file's $sel (${lock:-not locked})"; return; }
  local d=$TMP/holdout; mkdir -p "$d/data"; cp "$PILOT_WS/data/holdout.jsonl" "$d/data/"
  dsha=$(sha "$d/data/holdout.jsonl")
  grep -q "$dsha" "$PILOT_WS/data/manifest.json" || { record holdout-quality FAIL "holdout.jsonl does not match the dataset manifest"; return; }
  ( cd "$d" && "$INTELOS" init . > /dev/null )
  python3 - "$PILOT_WS/intelos.toml" "$d/intelos.toml" "$SELECTED_GGUF" "$wsha" "$dsha" <<'EOF2'
import re, sys
src, dst, gguf, wsha, dsha = sys.argv[1:]
s = open(src).read()
task = s[s.index("[[tasks]]"):s.index("[policy]")]
task = re.sub(r'dataset = ".*"', 'dataset = "data/holdout.jsonl"', task)
task = re.sub(r'dataset_sha256 = ".*"', f'dataset_sha256 = "{dsha}"', task)
open(dst, "w").write(f"""[[providers]]
name = "local"
base_url = "http://127.0.0.1:18082/v1"
location = "owned"
timeout = "120s"

[[models]]
name = "selected"
provider = "local"
upstream = "qwen05"
weights = "{gguf}"
sha256 = "{wsha}"

""" + task)
EOF2
  port_free 18082 || { record holdout-quality FAIL "setup: port 18082 is already in use"; return; }
  start_bg "$TMP/llama-holdout.log" "$LLAMA_SERVER" -m "$SELECTED_GGUF" --port 18082 --host 127.0.0.1 -a qwen05 -t 4 --parallel 2 -c 4096 --no-webui
  local pid=$BGPID rc
  wait_http http://127.0.0.1:18082/health 180 || { stop_pid $pid; record holdout-quality FAIL "setup: the model server did not become healthy in 180 s"; return; }
  "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" > /dev/null 2>&1 || { stop_pid $pid; record holdout-quality FAIL "setup: policy approve failed"; return; }
  "$INTELOS" -C "$d" eval --task logistics-extract --model selected -j 2 > "$OUT/holdout.txt" 2>&1; rc=$?
  stop_pid $pid
  local line; line=$(grep -m1 '^recorded' "$OUT/holdout.txt")
  if [ $rc = 0 ] && printf '%s' "$line" | grep -q 'n=120 · PASS'; then
    record holdout-quality PASS "weights match the pilot pin and the lock ($(printf %.12s "$wsha")…); $(printf '%s' "$line" | cut -c1-140)"
  else
    record holdout-quality FAIL "eval exit $rc: ${line:-no record}"
  fi
}

# --- cleanup (A6) -----------------------------------------------------------------
suite_processes() {  # "pid command" of every live process this suite started, however it was started
  python3 -I - "$$" "$ALPHA001_RUN_ID" "$TMP" "${BROKER_DIR:-$TMP}" "${MESH_BROKER_DIR:-$TMP}" <<'EOF'
import os, sys
root, mark, dirs = int(sys.argv[1]), b"ALPHA001_RUN_ID=" + sys.argv[2].encode(), [d.encode() for d in sys.argv[3:]]
def read(p, f, refused=b""):
    try: return open(f"/proc/{p}/{f}", "rb").read()
    except PermissionError: return refused
    except OSError: return b""
def started(p): s = read(p, "stat"); return int(s[s.rindex(b")") + 2:].split()[19]) if s else 0
def parent(p):
    s = read(p, "stat"); return int(s[s.rindex(b")") + 2:].split()[1]) if s else 0
skip, p = {root}, os.getpid()
while p > 1 and p != root: skip.add(p); p = parent(p)
for p in sorted(int(d) for d in os.listdir("/proc") if d.isdigit()):
    if p in skip or read(p, "stat").split(b") ")[-1][:1] == b"Z": continue
    cmd, env = read(p, "cmdline"), read(p, "environ", None)
    # one whose environment may not be read counts if it is younger than the suite
    if (started(p) >= started(root) if env is None else mark in env.split(b"\0")) or any(d in cmd for d in dirs):
        print(p, cmd.replace(b"\0", b" ").decode(errors="replace")[:100])
EOF
}
# Every case ends what it started, so only the model server that several cases
# share may still be alive here. Finding anything else means that something outlived
# its case. The case then stops that server, which must end on TERM.
case_cleanup() {
  local p d left=() n served=""
  n=$(wc -l < "$TMP/pids")
  suite_processes > "$OUT/cleanup-before.txt"
  while read -r p d; do [ "$p" = "$FRESH_PID" ] || left+=("outlived its case: $p $d"); done < "$OUT/cleanup-before.txt"
  for p in $(new_brokerds); do left+=("broker daemon $p outlived its case"); done
  [ "$(pgrep -xfc "sleep 607")" = 0 ] || left+=("sleep 607 task")
  if [ -n "$FRESH_PID" ]; then
    kill -0 "$FRESH_PID" 2>/dev/null || left+=("the shared model server died during the suite")
    stop_pid "$FRESH_PID"; served=", and the shared model server ended on TERM"
  fi
  [ ! -s "$TMP/killed" ] || left+=("did not end on TERM: $(tr '\n' ' ' < "$TMP/killed")")
  stop_brokerds
  suite_processes > "$OUT/cleanup-after.txt"
  [ ! -s "$OUT/cleanup-after.txt" ] || left+=("still running: $(tr '\n' ';' < "$OUT/cleanup-after.txt")")
  for p in "${PORTS[@]}"; do port_free "$p" || left+=("port $p"); done
  if [ ${#left[@]} = 0 ]; then
    rm -rf "$TMP" ${BROKER_DIR:+"$BROKER_DIR"} ${MESH_BROKER_DIR:+"$MESH_BROKER_DIR"}
    for d in "$TMP" "${BROKER_DIR:-}" "${MESH_BROKER_DIR:-}"; do [ -z "$d" ] || [ ! -e "$d" ] || left+=("directory $d"); done
  fi
  if [ ${#left[@]} = 0 ]; then record cleanup PASS "$n recorded processes: every case had ended its own$served; no other process of the suite, no broker daemon; ports free; working directories removed"
  else record cleanup FAIL "${left[*]}"; fi
}

case_binding
case_policy_substitution
case_stale_evidence
case_wrong_model_identity
case_unauthorized_tool_call
case_cancelled_workload
case_duplicate_job
case_invalid_artifact
case_isolation_unavailable
case_isolation_computemesh
case_holdout_quality
case_cleanup
for r in "${REQUIRED[@]}"; do
  [ -n "${DONE[$r]:-}" ] || record "$r" MISSING "the case produced no result"
done

# --- run manifest (A8) -------------------------------------------------------------
python3 - "$OUT" "$OUT/inputs.tsv" "$TSV" "$LOCK" "$STARTED_AT" "$(git -C "$HERE" rev-parse HEAD 2>/dev/null)" "${ACCEPTANCE_PINS:-}" <<'EOF'
import csv, hashlib, json, os, platform, sys, time
out, inputs, tsv, lock, started, head, pins = sys.argv[1:]
digest = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
evidence = {f: digest(os.path.join(out, f)) for f in sorted(os.listdir(out))
            if f not in ("run-manifest.json",) and os.path.isfile(os.path.join(out, f))}
manifest = {
    "schema": "noetform.acceptance-run/v1",
    "started_at": started, "finished_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "host": {"system": platform.system(), "release": platform.release(), "machine": platform.machine()},
    "repository_head": head,
    "lock_file": {"path": os.path.relpath(lock, out), "sha256": digest(lock)},
    "pins": {"path": pins, "sha256": digest(pins)} if pins and os.path.isfile(pins) else None,
    "inputs": list(csv.DictReader(open(inputs), delimiter="\t")) if os.path.isfile(inputs) else [],
    "results": list(csv.DictReader(open(tsv), delimiter="\t")),
    "evidence_sha256": evidence,
    "note": "Unsigned. Binds this run's results to its inputs by digest; a reviewer compares it with their own pins.",
}
for i in manifest["inputs"]:
    if i.get("path", "").startswith("/"):
        i["path"] = os.path.basename(i["path"])
json.dump(manifest, open(os.path.join(out, "run-manifest.json"), "w"), indent=1)
EOF
echo
echo "results: $TSV"
echo "manifest: $OUT/run-manifest.json"
exit $bad
