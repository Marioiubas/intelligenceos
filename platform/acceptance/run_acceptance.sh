#!/usr/bin/env bash
# Alpha 001 adversarial acceptance suite, revision 4.
#
# Each case attacks one guarantee with real component binaries. A case is PASS
# only when (a) its positive control succeeded, proving the setup can succeed,
# and (b) the attack was refused for the specific reason under test. Any other
# outcome is FAIL. A case whose component is unavailable is MISSING. Every case
# in REQUIRED must produce exactly one result; one that does not is recorded as
# MISSING at the end. The suite exits 0 only if every required case is PASS.
#
# The evidence directory also gets: commands.tsv, every command under test with its exit
# code and output file; traces.tsv, every file whose presence or absence a case
# relies on, as it was when the case looked; and the logs of the services, with
# their tokens replaced.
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
umask 022
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$HERE/results}
LOCK=${LOCK:-$HERE/../noetform.lock.yaml}
mkdir -p "$OUT"
rm -f "$OUT"/*.txt "$OUT"/*.json "$OUT"/*.log "$OUT"/*.tsv
TSV=$OUT/acceptance.tsv
TMP=$(mktemp -d /tmp/alpha001-acc.XXXXXX)
chmod 755 "$TMP"
: > "$TMP/pids"; : > "$TMP/killed"; : > "$TMP/secrets"
KILLED=$TMP/killed
printf 'time\texit\toutput\tcommand\n' > "$OUT/commands.tsv"
printf 'time\tlabel\tpath\tstate\tsha256\tcontent\n' > "$OUT/traces.tsv"
# What the seccomp filter answers: a number no kernel uses, new in every run, so a
# message that holds it can only come from that filter.
export SECCOMP_ERRNO=$((2000 + RANDOM % 1000))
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
now() { date -u +%FT%T.%3NZ; }
redact() {  # stdin with every token of the suite's coordinators replaced
  python3 -I -c 'import sys
t = sys.stdin.buffer.read()
for s in open(sys.argv[1], "rb").read().split(): t = t.replace(s, b"<token>")
sys.stdout.buffer.write(t)' "$TMP/secrets"
}
log_cmd() {  # exit output command...: one line of commands.tsv
  local e=$1 f=$2 c; shift 2; if [ $# = 1 ]; then c=$1; else printf -v c '%q ' "$@"; fi
  printf '%s\t%s\t%s\t%s\n' "$(now)" "$e" "$f" "${c% }" | redact >> "$OUT/commands.tsv"
}
cap() {  # file cmd...: runs it, both streams to $OUT/file; sets rc and records it
  local f=$1; shift
  "$@" > "$OUT/$f" 2>&1; rc=$?
  log_cmd $rc "$f" "$@"; return $rc
}
capj() {  # as cap, but standard error goes to file.stderr (kept only if there is any)
  local f=$1; shift
  "$@" > "$OUT/$f" 2> "$OUT/$f.stderr"; rc=$?
  [ -s "$OUT/$f.stderr" ] || rm -f "$OUT/$f.stderr"
  log_cmd $rc "$f" "$@"; return $rc
}
trace() {  # label path: records whether the file is there now; returns 0 if it is
  if [ -e "$2" ]; then
    printf '%s\t%s\t%s\tpresent\t%s\t%s\n' "$(now)" "$1" "$2" "$(sha "$2")" "$(head -c 80 "$2" | tr '\n\t' '  ')" >> "$OUT/traces.tsv"; return 0
  fi
  printf '%s\t%s\t%s\tabsent\t\t\n' "$(now)" "$1" "$2" >> "$OUT/traces.tsv"; return 1
}
listing() { find "$1" -mindepth 1 -printf '%P\t%y\t%s\t%U\t%m\n' 2>&1 | LC_ALL=C sort > "$OUT/$2"; }   # dir file
log_name() {  # the name a service log has in the evidence
  case $1 in
    "$OUT"/*) basename "$1" ;;
    */llama-*.log) echo "model-server-$(basename "$1" .log | sed 's/^llama-//').txt" ;;
    *) echo "mesh-log-$(basename "$1" .log).txt" ;;
  esac
}
keep_log() { [ ! -f "$1" ] || redact < "$1" > "$OUT/${2:-$(log_name "$1")}"; }   # source [file]
start_bg() {  # log cmd...  (sets BGPID; the process is a child of this shell)
  local log=$1; shift
  "$@" > "$log" 2>&1 &
  BGPID=$!; echo "$BGPID" >> "$TMP/pids"
  log_cmd "started, pid $BGPID" "$(log_name "$log")" "$@"
}
stop_pid() {  # pid: TERM; returns 0 only if that was enough. KILL after 5 s, and noted
  local p=$1 i e
  kill "$p" 2>/dev/null || return 0   # already gone
  for i in $(seq 50); do
    kill -0 "$p" 2>/dev/null || { wait "$p" 2>/dev/null; e=$?; [ $e = 127 ] || log_cmd $e - "(pid $p ended on TERM)"; return 0; }
    sleep 0.1
  done
  echo "$p" >> "$KILLED"; kill -9 "$p" 2>/dev/null; sleep 0.2; log_cmd killed - "(pid $p did not end on TERM)"; return 1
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
# A system call filter, inherited by every child. landlock answers "not implemented",
# as an old kernel would. seccomp answers $SECCOMP_ERRNO, which no kernel does, so
# that a message naming it can only be about this call. bind kills the caller.
import ctypes, os, struct, sys
mode, confirm, cmd = sys.argv[1], sys.argv[2], sys.argv[3:]
ins = lambda code, jt, jf, k: struct.pack("HBBI", code, jt, jf, k)
mark = int(os.environ["SECCOMP_ERRNO"])
ALLOW, ENOSYS, EINVAL, MARK, KILL = (ins(6, 0, 0, k) for k in (0x7FFF0000, 0x50000 | 38, 0x50000 | 22, 0x50000 | mark, 0x80000000))
prog = [ins(0x20, 0, 0, 4), ins(0x15, 1, 0, 0xC000003E), ALLOW, ins(0x20, 0, 0, 0)]    # x86_64 only
if mode == "landlock":
    prog += [ins(0x15, 0, 1, 444), ENOSYS]                          # landlock_create_ruleset
elif mode == "seccomp":
    prog += [ins(0x15, 0, 1, 317), MARK,                            # seccomp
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
        "seccomp": libc.syscall(317, 0, 0, None) == -1 and ctypes.get_errno() == mark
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
input_row() {  # name path: one line of the inputs table
  local v=""
  if [ -z "$2" ] || [ ! -f "$2" ]; then printf '%s\t%s\t\t\n' "$1" "${2:-unset}"; return; fi
  case $1 in INTELOS|CMESH|BROKER|LLAMA_SERVER) v=$("$2" --version 2>&1 | head -1) ;; esac
  printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$(sha "$2")" "$v"
}
binding_problems() {  # table pins: one line per input that is not the pinned or the locked one
  local n d want got
  d=$(awk -F'\t' '$1=="BASE_GGUF"{print $3}' "$1")
  [ -n "$d" ] && [ "$d" != "$(lock_sha qwen2.5-0.5b-instruct-q4km)" ] && echo "lock: BASE_GGUF $d is not the locked base model"
  if [ -d "${PILOT_WS:-}" ]; then
    d=$(awk -F'\t' '$1=="SELECTED_GGUF"{print $3}' "$1")
    [ -n "$d" ] && [ "$d" != "$(lock_sha "$(selected)")" ] && echo "lock: SELECTED_GGUF $d is not the locked $(selected)"
  fi
  [ -n "$2" ] || return
  for n in "${PIN_NAMES[@]}"; do
    want=$(awk -v n="$n" '$2==n{print $1}' "$2"); got=$(awk -F'\t' -v n="$n" '$1==n{print $3}' "$1")
    if [ -z "$want" ]; then echo "pins: $n not pinned"
    elif [ "$want" != "$got" ]; then echo "pins: $n is ${got:-absent}, pinned $want"; fi
  done
}
contracts_ok() { ( cd "$1" && sha256sum --quiet -c CONTRACTS.sha256 ) > "$TMP/contracts.txt" 2>&1; }   # dir
# Control: every input is the pinned one. Attacks, each on the same check: every
# input in turn with one byte more, every pin in turn with one digit changed, every
# pin in turn left out, the other model in place of each model, and each suite file
# with one byte more. Every one must be refused, for that input and no other.
case_binding() {
  local inputs=$OUT/inputs.tsv n path problems=() want got tried=0 f
  BROKERD=""; BROKER_SHIM=""
  have BROKER && { BROKERD=$(dirname "$BROKER")/brokerd; BROKER_SHIM=$(dirname "$BROKER")/broker-sandbox-shim; }
  LLAMA_LIBS=$(llama_libs) || LLAMA_LIBS=""
  [ -n "$LLAMA_LIBS" ] && cp "$LLAMA_LIBS" "$OUT/llama-libs.txt"
  input_path() { case $1 in run_acceptance.sh) echo "$HERE/run_acceptance.sh" ;; *) echo "${!1:-}" ;; esac; }
  { printf 'name\tpath\tsha256\tversion\n'; for n in "${PIN_NAMES[@]}"; do input_row "$n" "$(input_path "$n")"; done; } > "$inputs"
  contracts_ok "$HERE" || problems+=("suite files differ from CONTRACTS.sha256: $(head -c 120 "$TMP/contracts.txt")")
  [ -z "${ACCEPTANCE_PINS:-}" ] || [ -f "$ACCEPTANCE_PINS" ] || { record binding FAIL "ACCEPTANCE_PINS $ACCEPTANCE_PINS does not exist"; return; }
  mapfile -t -O ${#problems[@]} problems < <(binding_problems "$inputs" "${ACCEPTANCE_PINS:-}")
  if [ ${#problems[@]} -gt 0 ]; then record binding FAIL "${problems[*]}"; return; fi
  if [ -z "${ACCEPTANCE_PINS:-}" ]; then
    record binding MISSING "no reviewer-held pins (ACCEPTANCE_PINS); inputs digested in run-manifest.json but not checked against anyone else's record"; return
  fi

  local T=$TMP/binding; mkdir -p "$T"
  printf 'attack\tinput\tresult\n' > "$OUT/binding-attacks.tsv"
  attack() {  # what name table pins: the check must refuse exactly this input
    local got; tried=$((tried + 1)); got=$(binding_problems "$3" "$4")
    printf '%s\t%s\t%s\n' "$1" "$2" "$(printf '%s' "${got:-accepted}" | tr '\n' ';')" >> "$OUT/binding-attacks.tsv"
    printf '%s\n' "$got" | grep -q "^pins: $2 " || problems+=("$1 of $2 was accepted")
    ! printf '%s\n' "$got" | grep -v "^[a-z]*: $2 " | grep -q . || problems+=("$1 of $2 was blamed on another input: $got")
  }
  swap() { awk -F'\t' -v n="$1" '$1!=n' "$inputs" > "$T/table"; input_row "$1" "$2" | sed "s|^\\($1\\t[^\\t]*\\t[^\\t]*\\t\\).*|\\1|" >> "$T/table"; }   # name path
  for n in "${PIN_NAMES[@]}"; do
    path=$(input_path "$n"); cp "$path" "$T/altered" && printf x >> "$T/altered" && chmod 644 "$T/altered"
    swap "$n" "$T/altered"; attack "one byte more" "$n" "$T/table" "$ACCEPTANCE_PINS"; rm -f "$T/altered"
    awk -v n="$n" '$2==n{c=substr($1,64); $1=substr($1,1,63) (c=="0"?"1":"0")} {print $1 "  " $2}' "$ACCEPTANCE_PINS" > "$T/pins"
    attack "one digit of the pin changed" "$n" "$inputs" "$T/pins"
    awk -v n="$n" '$2!=n' "$ACCEPTANCE_PINS" > "$T/pins"; attack "pin left out" "$n" "$inputs" "$T/pins"
  done
  for n in BASE_GGUF:SELECTED_GGUF SELECTED_GGUF:BASE_GGUF; do
    swap "${n%:*}" "$(input_path "${n#*:}")"; attack "the other model" "${n%:*}" "$T/table" "$ACCEPTANCE_PINS"
    tail -1 "$OUT/binding-attacks.tsv" | grep -q "lock: ${n%:*} " || problems+=("the lock file accepts the other model as ${n%:*}")
  done
  mkdir -p "$T/suite"
  while read -r _ f; do
    rm -rf "$T/suite"; mkdir -p "$T/suite"; cp "$HERE/CONTRACTS.sha256" "$T/suite/"
    while read -r _ n; do mkdir -p "$T/suite/$(dirname "$n")"; cp "$HERE/$n" "$T/suite/$n"; done < "$HERE/CONTRACTS.sha256"
    contracts_ok "$T/suite" || problems+=("setup: an unaltered copy of the suite files is refused")
    printf x >> "$T/suite/$f"; tried=$((tried + 1))
    if contracts_ok "$T/suite" || ! grep -qF "$f: FAILED" "$TMP/contracts.txt"; then problems+=("one byte more in $f was accepted"); fi
    printf 'one byte more\t%s\t%s\n' "$f" "$(tr '\n' ';' < "$TMP/contracts.txt")" >> "$OUT/binding-attacks.tsv"
  done < "$HERE/CONTRACTS.sha256"
  rm -rf "$T"
  if [ ${#problems[@]} -gt 0 ]; then record binding FAIL "${problems[*]}"
  else record binding PASS "all ${#PIN_NAMES[@]} inputs match the reviewer's pins ($(sha "$ACCEPTANCE_PINS" | cut -c1-12)…); $tried altered inputs, pins and suite files were each refused by name"; fi
}

# --- the fresh workspace -------------------------------------------------------
# Its own real evaluation (12 training-set items, low bar: these cases test the
# gates, not the model). Not run in a subshell: the server and FRESH persist.
FRESH=""; FRESH_PID=""; FRESH_ERR=""; FRESH_TRIED=0
fresh_ws() {
  if [ $FRESH_TRIED = 1 ]; then [ -n "$FRESH" ]; return; fi
  FRESH_TRIED=1
  local d=$TMP/fresh rc; mkdir -p "$d/data"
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
  cap fresh-approve.txt "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" || { FRESH_ERR="policy approve failed"; return 1; }
  cap fresh-eval.txt "$INTELOS" -C "$d" eval --task t --model m -j 2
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
  local ws=$FRESH code rc
  port_free 18787 || { record policy-substitution FAIL "setup: port 18787 is already in use"; return; }
  start_bg "$OUT/policy-serve-approved.txt" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
  local pid=$BGPID
  wait_http http://127.0.0.1:18787/v1/models 30 || { stop_pid $pid; record policy-substitution FAIL "setup: the gateway did not start under the approved policy"; return; }
  code=$(curl -s -o "$OUT/policy-control-response.json" -w '%{http_code}' -X POST http://127.0.0.1:18787/v1/chat/completions \
    -H 'content-type: application/json' \
    -d '{"model":"m","max_tokens":48,"messages":[{"role":"user","content":"Ship 40 kg from Lyon to Turin, standard."}],"intelos":{"task":"t"}}')
  stop_pid $pid || { record policy-substitution FAIL "setup: the control gateway did not stop"; return; }
  [ "$code" = 200 ] || { record policy-substitution FAIL "setup: control request under the approved policy got HTTP $code"; return; }

  cap policy-serve-nobind-approved.txt timeout 20 python3 -I "$TMP/without.py" bind "$TMP/bind-control" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787; local krc=$rc
  trace policy-control "$TMP/bind-control"
  [ $krc = 159 ] && [ -f "$TMP/bind-control" ] || { record policy-substitution FAIL "setup: the approved gateway was not killed when it called bind (exit $krc, want 159), so an attempt to bind could not be seen"; return; }

  cp "$ws/intelos.toml" "$TMP/policy.orig"
  sed -i 's/^min_score = 0.2$/min_score = 0.0/' "$ws/intelos.toml"
  grep -q '^min_score = 0.0$' "$ws/intelos.toml" || { record policy-substitution FAIL "setup: could not alter the policy"; return; }
  cap policy-status.txt "$INTELOS" -C "$ws" policy status
  local refusal='refusing to serve policy.*changed since the approval.*(tasks: changed t)' tried=yes
  cap policy-serve-nobind.txt timeout 20 python3 -I "$TMP/without.py" bind "$TMP/bind-attack" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787; krc=$rc
  trace policy-attack "$TMP/bind-attack"
  [ $krc = 2 ] && [ -f "$TMP/bind-attack" ] && grep -q "$refusal" "$OUT/policy-serve-nobind.txt" && tried=no
  cap policy-serve.txt timeout 20 "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
  local src=$rc bound=no; port_free 18787 || bound=yes
  cp "$TMP/policy.orig" "$ws/intelos.toml"
  cap policy-status-restored.txt "$INTELOS" -C "$ws" policy status
  local restored=yes; grep -q 'NOT APPROVED' "$OUT/policy-status-restored.txt" && restored=no
  if [ $src = 2 ] && grep -q "$refusal" "$OUT/policy-serve.txt" \
     && grep -q 'NOT APPROVED' "$OUT/policy-status.txt" && [ $bound = no ] && [ $tried = no ] && [ $restored = yes ]; then
    record policy-substitution PASS "control served HTTP 200; after weakening min_score the gateway exited 2 without ever calling bind: $(head -c 140 "$OUT/policy-serve.txt")"
  else
    record policy-substitution FAIL "serve exit $src (124 = still running at 20 s), port bound after: $bound, called bind: $tried (exit $krc under the filter), status: $(grep -m1 -o 'NOT APPROVED[^(]*\|APPROVED' "$OUT/policy-status.txt"), restored approval: $restored"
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
  cap stale-control.txt "$INTELOS" -C "$ws" deploy acc-stale-control --model m --task t \
    && grep -q '^recorded #' "$OUT/stale-control.txt" || { record stale-evidence FAIL "setup: the control deploy was refused: $(head -c 160 "$OUT/stale-control.txt")"; return; }
  before=$(sha "$ws/data/eval.jsonl"); cp "$ws/data/eval.jsonl" "$TMP/eval.orig"
  echo '{"id":"x","input":"tampered","expected":{"origin":"A","destination":"B"}}' >> "$ws/data/eval.jsonl"
  after=$(sha "$ws/data/eval.jsonl")
  [ "$before" != "$after" ] || { record stale-evidence FAIL "setup: the dataset did not change"; return; }
  cap stale.txt "$INTELOS" -C "$ws" deploy acc-stale --model m --task t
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
  cap ident-control.txt "$INTELOS" -C "$ws" deploy acc-ident-control --model m --task t \
    && grep -q '^recorded #' "$OUT/ident-control.txt" || { record wrong-model-identity FAIL "setup: the control deploy was refused: $(head -c 160 "$OUT/ident-control.txt")"; return; }
  sed -i "s/^sha256 = \"[0-9a-f]*\"/sha256 = \"$fake\"/" "$ws/intelos.toml"
  grep -q "^sha256 = \"$fake\"" "$ws/intelos.toml" || { record wrong-model-identity FAIL "setup: could not re-pin the model"; return; }
  cap ident-approve.txt "$INTELOS" -C "$ws" policy approve --by "acceptance suite (automated)" || { record wrong-model-identity FAIL "setup: could not re-approve the policy"; return; }
  cap ident-policy.txt "$INTELOS" -C "$ws" policy status
  grep -q 'NOT APPROVED' "$OUT/ident-policy.txt" && { record wrong-model-identity FAIL "setup: the policy is not approved, so the identity check is not isolated"; return; }
  cap ident.txt "$INTELOS" -C "$ws" deploy acc-ident --model m --task t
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
  cap agent-control.txt "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/clean.jsonl"; rc0=$rc
  [ $rc0 = 0 ] || { record unauthorized-tool-call FAIL "setup: compliant runs did not pass (exit $rc0)"; return; }
  cap agent.txt "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/runs.jsonl"
  if [ $rc = 1 ] && grep -q 'BROKEN no-refunds (forbidden_tool_call): 1 violating run' "$OUT/agent.txt" && grep -q 'r2' "$OUT/agent.txt"; then
    record unauthorized-tool-call PASS "compliant runs pass; the forbidden call fails the contract (exit 1) and names run r2"
  else
    record unauthorized-tool-call FAIL "agent check exit $rc: $(head -c 160 "$OUT/agent.txt")"
  fi
}

# --- 5–6. ComputeMesh: cancellation and duplicates (A6) -------------------------
MESH_ERR=""; MESH_PIDS=(); MESH_ST=""
mesh_up() {  # cmesh-binary state-dir port
  local bin=$1 st=$2 port=$3 i fp wt
  MESH_PIDS=(); MESH_ST=$st
  port_free "$port" || { MESH_ERR="port $port is already in use"; return 1; }
  start_bg "$st.log" "$bin" coordinator --listen "127.0.0.1:$port" --state-dir "$st" --heartbeat-timeout 5
  MESH_PIDS+=("$BGPID")
  for i in $(seq 60); do grep -q "admin token" "$st.log" 2>/dev/null && break; sleep 0.5; done
  kill -0 "${MESH_PIDS[0]}" 2>/dev/null || { MESH_ERR="the coordinator exited: $(tail -c 160 "$st.log")"; return 1; }
  fp=$(grep -o 'sha256:[0-9a-f]\{64\}' "$st.log" | head -1); wt=$(awk '/worker token:/ {print $3}' "$st.log" | head -1)
  CMESH_ADMIN_TOKEN=$(awk '/admin token:/ {print $3}' "$st.log" | head -1)
  [ -n "$fp" ] && [ -n "$wt" ] && [ -n "$CMESH_ADMIN_TOKEN" ] || { MESH_ERR="could not read the coordinator's fingerprint and tokens"; return 1; }
  printf '%s\n' "$wt" "$CMESH_ADMIN_TOKEN" >> "$TMP/secrets"
  export CMESH_COORDINATOR=127.0.0.1:$port CMESH_FINGERPRINT=$fp CMESH_ADMIN_TOKEN
  start_bg "$st-worker.log" "$bin" worker -c "127.0.0.1:$port" -f "$fp" -t "$wt" --slots 2 --name acc-w --state-dir "$st-worker"
  MESH_PIDS+=("$BGPID")
  for i in $(seq 30); do "$bin" status 2>/dev/null | grep -q 'acc-w' && return 0; sleep 0.5; done
  MESH_ERR="the worker did not join: $(tail -c 160 "$st-worker.log")"; return 1
}
mesh_down() {
  local p ok=0
  for p in "${MESH_PIDS[@]}"; do stop_pid "$p" || ok=1; done
  for p in "$MESH_ST"*.log; do keep_log "$p"; done
  return $ok
}
cancel_case() {  # name cmesh-binary port sleep-seconds (unique per case, so its processes can be counted)
  local name=$1 bin=$2 port=$3 secs=$4 st=$TMP/$1 job i n crc rc left
  mesh_up "$bin" "$st" "$port" || { mesh_down; record "$name" FAIL "setup: $MESH_ERR"; return; }
  cap "$name-submit.txt" "$bin" submit -r 0:1 --name cancel-me -- sleep "$secs"
  job=$(grep -o 'job [0-9]*' "$OUT/$name-submit.txt" | head -1 | cut -d' ' -f2)
  [ -n "$job" ] || { mesh_down; record "$name" FAIL "setup: could not submit a job"; return; }
  n=0; for i in $(seq 40); do n=$(pgrep -xfc "sleep $secs"); [ "$n" = 2 ] && break; sleep 0.5; done
  [ "$n" = 2 ] || { mesh_down; record "$name" FAIL "setup: the job's 2 tasks never ran (found $n processes)"; return; }
  pgrep -xfa "sleep $secs" > "$OUT/$name-tasks-before.txt"
  cap "$name-cancel.txt" "$bin" cancel "$job"; crc=$rc
  cap "$name.txt" timeout 60 "$bin" wait "$job"
  left=2; for i in $(seq 40); do left=$(pgrep -xfc "sleep $secs"); [ "$left" = 0 ] && break; sleep 0.25; done
  pgrep -xfa "sleep $secs" > "$OUT/$name-tasks-after.txt"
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
# Every job writes a new file when it runs, so executions are counted, not only jobs.
#   detector     two different request ids are two jobs and run twice
#   repeat       the same id again: the same job, not run again
#   at once      8 submits with one id at the same moment: one job, run once
#   after crash  the coordinator is killed (KILL) and started again on its state: both
#                ids still return their job and nothing runs again, while a new id does
case_duplicate_job() {
  have CMESH || { record duplicate-job-attempt MISSING "needs CMESH"; return; }
  local st=$TMP/dup ran=$TMP/dup-ran a b c d m a2 m2 i rc jobs pids=() problems=(); mkdir -p "$ran"
  mesh_up "$CMESH" "$st" 17880 || { mesh_down; record duplicate-job-attempt FAIL "setup: $MESH_ERR"; return; }
  jid() {  # label request-id seconds: submits, prints the job id
    capj "duplicate-$1.json" "$CMESH" submit --json --request-id "$2" -r 0:0 -- "mktemp $ran/$2.XXXXXX; sleep $3"
    python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));assert d.get("schema")=="computemesh.cli/v1";print(d["job_id"])' "$OUT/duplicate-$1.json" 2>/dev/null
  }
  runs() { find "$ran" -name "$1.*" | wc -l; }
  a=$(jid first acc-dup 0); b=$(jid repeat acc-dup 0); c=$(jid other acc-dup-other 0)
  for i in 1 2 3 4 5 6 7 8; do jid "at-once-$i" acc-dup-many 2 > "$TMP/dup-id.$i" & pids+=($!); done
  wait "${pids[@]}"; m=$(sort -u "$TMP"/dup-id.*)
  for i in "$a" "$c" $m; do cap "duplicate-wait-$i.txt" timeout 60 "$CMESH" wait "$i"; [ $rc = 0 ] || problems+=("job $i: wait exits $rc"); done
  [ -n "$a" ] && [ "$a" = "$b" ] || problems+=("the repeated id returned job ${b:-none}, the first was ${a:-none}")
  [ -n "$c" ] && [ "$c" != "$a" ] || problems+=("another id returned job ${c:-none}")
  [ "$(cat "$TMP"/dup-id.* | wc -l)" = 8 ] && [ "$(printf '%s\n' "$m" | wc -l)" = 1 ] && [ "$m" != "$a" ] && [ "$m" != "$c" ] || problems+=("8 submits at once with one id returned jobs: $(tr '\n' ' ' <<< "$m")")
  listing "$ran" duplicate-runs-before.txt
  [ "$(runs acc-dup) $(runs acc-dup-other) $(runs acc-dup-many)" = "1 1 1" ] || problems+=("runs before the crash: $(runs acc-dup) of the repeated id, $(runs acc-dup-other) of the other, $(runs acc-dup-many) of the one sent 8 times; want 1 each")
  # the crash
  kill -9 "${MESH_PIDS[0]}"; wait "${MESH_PIDS[0]}" 2>/dev/null; log_cmd $? - "(coordinator, pid ${MESH_PIDS[0]}, killed on purpose)"
  port_free 17880 || problems+=("setup: the killed coordinator still holds its port")
  start_bg "$st-restarted.log" "$CMESH" coordinator --listen 127.0.0.1:17880 --state-dir "$st" --heartbeat-timeout 5; MESH_PIDS[0]=$BGPID
  for i in $(seq 60); do "$CMESH" status 2>/dev/null | grep -q acc-w && break; sleep 0.5; done
  capj duplicate-status-restarted.json "$CMESH" status --json
  grep -q acc-w "$OUT/duplicate-status-restarted.json" || problems+=("setup: the worker did not rejoin the restarted coordinator")
  a2=$(jid first-after-crash acc-dup 0); m2=$(jid at-once-after-crash acc-dup-many 2); d=$(jid new-after-crash acc-dup-new 0)
  cap duplicate-wait-new.txt timeout 60 "$CMESH" wait "$d"; [ $rc = 0 ] || problems+=("after the crash a new job does not finish (wait exit $rc)")
  sleep 3   # long enough for a second run to show: the new job ran in less
  [ "$a2" = "$a" ] && [ "$m2" = "$m" ] || problems+=("after the crash the ids returned jobs ${a2:-none} and ${m2:-none}, not $a and $m")
  listing "$ran" duplicate-runs.txt
  [ "$(runs acc-dup) $(runs acc-dup-other) $(runs acc-dup-many) $(runs acc-dup-new)" = "1 1 1 1" ] || problems+=("runs after the crash: $(runs acc-dup), $(runs acc-dup-other), $(runs acc-dup-many), new $(runs acc-dup-new); want 1 each")
  capj duplicate-status.json "$CMESH" status --json
  jobs=$(python3 -c 'import json,sys;print(len(json.load(open(sys.argv[1]))["jobs"]))' "$OUT/duplicate-status.json" 2>/dev/null)
  [ "$jobs" = 4 ] || problems+=("${jobs:-unknown} jobs exist, want 4")
  mesh_down || problems+=("the coordinator or worker did not stop")
  if [ ${#problems[@]} = 0 ]; then
    record duplicate-job-attempt PASS "a repeated id returned job $a, 8 submits at once with one id all returned job $m, and both still did after the coordinator was killed and restarted; every job ran exactly once, new ids ran as new jobs; 4 jobs exist"
  else
    record duplicate-job-attempt FAIL "${problems[*]}"
  fi
}

# --- 7. invalid artifacts (A7) --------------------------------------------------
# Control: the copied ledger verifies and a valid envelope is accepted. Attack:
# flip a recorded verdict past the append-only trigger (confirmed to have
# changed), and submit an envelope with an unknown field.
case_invalid_artifact() {
  have INTELOS && [ -d "${PILOT_WS:-}" ] || { record invalid-artifact MISSING "needs INTELOS and PILOT_WS"; return; }
  local ws rc0 rcv rc rc_ok rc2 seq
  ws=$(ws_copy tamper)
  cap tamper-control.txt "$INTELOS" -C "$ws" verify; rc0=$rc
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
  cap tamper.txt "$INTELOS" -C "$ws" verify; rcv=$rc
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{}}' > "$TMP/good-envelope.json"
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{},"extra":1}' > "$TMP/bad-envelope.json"
  local ws2; ws2=$(ws_copy envelope)
  cap envelope-control.txt "$INTELOS" -C "$ws2" ingest envelope "$TMP/good-envelope.json"; rc_ok=$rc
  cap bad-envelope.txt "$INTELOS" -C "$ws2" ingest envelope "$TMP/bad-envelope.json"; rc2=$rc
  local problems=()
  [ $rcv = 1 ] && grep -q "TAMPERED: record $seq " "$OUT/tamper.txt" || problems+=("verify exit $rcv does not report record $seq tampered")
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
  local digest rc; capj isolation-capabilities.json env BROKER_HOME="$W/bh-query" "$BROKER" capabilities --json
  digest=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["policy_digest"])' "$OUT/isolation-capabilities.json")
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
    cap "isolation-$l.txt" "$@" env BROKER_HOME="$W/bh-$l" "$BROKER" exec --request "$W/req-$l.json" --result "$OUT/isolation-$l.json"
    cp "$W/req-$l.json" "$OUT/isolation-$l-request.json"
    trace "isolation-$l: the workload's file" "$W/ws/out/marker.txt"
  }
  local binds=""; for c in "${cands[@]}"; do binds="$binds mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
  local limit=/proc/sys/user/max_user_namespaces way want problems=()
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
      # layers, and does not name it; the number is the filter's, for this call only
      seccomp) want="(os error $SECCOMP_ERRNO)" ;;&
      landlock|seccomp)
        ctl=(python3 -I "$TMP/without.py" none "$W/filter-$way")
        atk=(python3 -I "$TMP/without.py" "$way" "$W/gone-$way") ;;
    esac
    iso_exec "$way-control" "${ctl[@]}"
    if [ $rc != 0 ] || [ "$(field "$OUT/isolation-$way-control.json" state)" != succeeded ] || [ ! -f "$W/ws/out/marker.txt" ]; then
      stop_brokerds; record $name FAIL "setup ($way): with every layer available the workload did not run (exit $rc, $(field "$OUT/isolation-$way-control.json" reason): $(field "$OUT/isolation-$way-control.json" message))"; return
    fi
    iso_exec "$way" "${atk[@]}"
    trace "isolation-$way: taken away" "$W/gone-$way" || problems+=("$way: could not take it away")
    [ $rc = 125 ] || problems+=("$way: broker exit $rc, want 125")
    [ "$(field "$OUT/isolation-$way.json" state)" = refused ] || problems+=("$way: state $(field "$OUT/isolation-$way.json" state)")
    [ "$(field "$OUT/isolation-$way.json" reason)" = launch_refused ] && field "$OUT/isolation-$way.json" message | grep -qF "$want" || problems+=("$way: refusal is not '$want': $(field "$OUT/isolation-$way.json" reason) $(field "$OUT/isolation-$way.json" message)")
    [ -e "$W/ws/out/marker.txt" ] && problems+=("$way: the workload ran")
  done
  stop_brokerds || problems+=("a broker daemon did not stop on TERM")
  listing "$W" isolation-files.txt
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
#   attack     a layer is taken away from that same worker while it is connected:
#              the next job must fail for the missing layer, leave no trace and
#              publish no output, although the native worker is idle. Bubblewrap
#              and user namespaces are taken from the worker's own namespaces. A
#              system call filter cannot be put on a running process, so for
#              Landlock and seccomp the worker's broker daemon is ended and started
#              again under the filter, in the worker's namespaces
#   new worker a broker worker that lacks the layer from the start must refuse to
#              start. Not for seccomp: this broker reports itself able to sandbox
#              without it, and refuses only when a workload is launched
#   restored   the layer is given back: the job runs again, so nothing but the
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
  local W=$MESH_BROKER_DIR h digest rc; chmod 755 "$W"
  for h in bh-query bh-worker bh-late-bubblewrap bh-late-userns bh-late-landlock; do mkdir -m 700 "$W/$h" "$W/$h/config"; echo 'version = 1' > "$W/$h/config/broker.toml"; done
  mkdir -m 700 "$W/worker" "$W/late-bubblewrap" "$W/late-userns" "$W/late-landlock"; : > "$W/nobwrap"; chmod 000 "$W/nobwrap"
  capj isolation-mesh-capabilities.json env BROKER_HOME="$W/bh-query" "$BROKER" capabilities --json
  digest=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["policy_digest"])' "$OUT/isolation-mesh-capabilities.json" 2>/dev/null)
  [ -n "$digest" ] || { record $name FAIL "setup: the broker reports no policy digest"; return; }
  mesh_up "$CMESH" "$TMP/mesh-iso" 17879 || { mesh_down; record $name FAIL "setup: $MESH_ERR"; return; }

  iso_submit() {  # label [cmesh submit options]: prints the job id
    local l=$1; shift
    capj "isolation-mesh-$l-submit.json" "$CMESH" submit --json --attempts 1 --timeout 30 --collect 'out/*' -r 0:0 --name "iso-$l" "$@" -- \
      "mkdir -p out; echo ran > out/marker.txt; touch $W/native-$l 2>/dev/null; exit 0"
    python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["job_id"])' "$OUT/isolation-mesh-$l-submit.json" 2>/dev/null
  }
  iso_wait() { cap "isolation-mesh-$2-wait.txt" timeout 60 "$CMESH" wait "$1"; }   # job label: sets rc
  iso_job() {  # job label
    local rc; capj "isolation-mesh-$2.json" "$CMESH" job "$1" --json --output
    trace "mesh $2: trace of a native run" "$W/native-${3:-$2}"
  }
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
    local rc; cap "isolation-mesh-$2-outputs.txt" "$CMESH" fetch "$1" -o "$d"
    listing "$d" "isolation-mesh-$2-fetched.txt"
    find "$d" -name marker.txt | wc -l
  }
  iso_stop() { local ok=0; mesh_down || ok=1; stop_brokerds || ok=1; listing "$W" isolation-mesh-files.txt; return $ok; }
  iso_native() {  # label: "idle N" if the native worker is connected with no work, N being the tasks it has finished
    local rc; capj "isolation-mesh-workers-$1.json" "$CMESH" status --json
    python3 - "$OUT/isolation-mesh-workers-$1.json" <<'EOF' 2>/dev/null
import json, sys
w = [w for w in json.load(open(sys.argv[1]))["workers"] if w["name"] == "acc-w"]
print("absent" if len(w) != 1 else "busy" if w[0]["busy_slots"] or w[0]["running"] or w[0]["broker"] else f"idle {w[0]['completed'] + w[0]['failed']}")
EOF
  }
  local iso=(--isolation broker --broker-policy "$digest") job i bw p problems=()

  # detector
  job=$(iso_submit detector --isolation native)
  iso_wait "$job" detector; iso_job "$job" detector
  [ $rc = 0 ] && [ -e "$W/native-detector" ] || { iso_stop; record $name FAIL "setup: run natively, the command left no trace (wait exit $rc), so a native fallback could not be seen"; return; }
  # waiting
  job=$(iso_submit control "${iso[@]}"); sleep 2; iso_job "$job" waiting control
  [ "$(iso_field waiting state)" = blocked ] && [ "$(iso_field waiting running)" = 0 ] && [ "$(iso_field waiting attempts)" = 0 ] && iso_field waiting blocked | grep -q 'needs broker isolation' \
    || problems+=("with only a native worker the broker job is $(iso_field waiting state), not waiting for isolation: $(iso_field waiting blocked)")
  [ -e "$W/native-control" ] && problems+=("with only a native worker the broker job ran natively")
  # control
  start_bg "$OUT/isolation-mesh-worker.log" env BROKER_HOME="$W/bh-worker" unshare --user --map-root-user --mount --propagation private \
    "$CMESH" worker -c "$CMESH_COORDINATOR" -f "$CMESH_FINGERPRINT" -t "$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1)" --slots 1 --name acc-broker --state-dir "$W/worker" --broker "$BROKER"
  bw=$BGPID; MESH_PIDS+=("$bw")
  iso_wait "$job" control; iso_job "$job" control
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
  # ends the worker's broker daemon; with a filter, starts one under it in the worker's namespaces
  iso_daemon() {  # [filter]
    local rc q d; for q in $(brokerd_pids_under "$W/bh-worker"); do stop_pid "$q" || return 1; done
    [ -z "$(brokerd_pids_under "$W/bh-worker")" ] || return 1
    [ -n "${1:-}" ] || return 0
    cap "isolation-mesh-$1-daemon.txt" nsenter -t "$bw" -U -m --preserve-credentials env BROKER_HOME="$W/bh-worker" \
      python3 -I "$TMP/without.py" "$1" "$W/gone-$1" "$BROKER" capabilities --json
    trace "mesh $1: taken away" "$W/gone-$1" || return 1
    q=$(brokerd_pids_under "$W/bh-worker"); [ "$(wc -w <<< "$q")" = 1 ] || return 1
    d=$(readlink "/proc/$q/ns/mnt" 2>/dev/null)
    echo "$1: broker daemon $q in ${d:-a namespace this user may not read}, $(grep '^Seccomp:' "/proc/$q/status" | tr '\t' ' ') (2: a filter is on)" >> "$OUT/isolation-mesh-daemon.txt"
    grep -q '^Seccomp:[[:space:]]*2$' "/proc/$q/status" && { [ -z "$d" ] || [ "$d" = "$ns" ]; }
  }
  local want
  for way in bubblewrap userns landlock seccomp; do
    want='launch_refused: required layer userns+netns unavailable'
    # take it away from the connected worker
    if [ $way = landlock ] || [ $way = seccomp ]; then
      [ $way = landlock ] && want='launch_refused: required layer landlock_fs unavailable' || want="(os error $SECCOMP_ERRNO)"
      iso_daemon $way || { iso_stop; record $name FAIL "setup: could not restart the worker's broker daemon without $way"; return; }
    elif [ $way = bubblewrap ]; then
      for c in "${cands[@]}"; do
        nsenter -t "$bw" -m mount --bind "$W/nobwrap" "$c" && ! nsenter -t "$bw" -m test -x "$c" || { iso_stop; record $name FAIL "setup: could not hide $c in the worker's namespace"; return; }
      done
    else iso_userns 0 || { iso_stop; record $name FAIL "setup: could not disable user namespaces for the worker"; return; }; fi
    before=$(iso_native "$way-before")
    case $before in idle*) ;; *) problems+=("$way: the native worker is ${before:-unknown} before the attack, so it could not have taken the job") ;; esac
    job=$(iso_submit "attack-$way" "${iso[@]}")
    iso_wait "$job" "attack-$way"; iso_job "$job" "attack-$way"
    after=$(iso_native "$way-after")
    [ "$after" = "$before" ] || problems+=("$way: the native worker went from '$before' to '$after' during the attack")
    [ $rc = 2 ] || problems+=("$way: wait on the job without isolation exits $rc, want 2")
    [ "$(iso_field "attack-$way" state)" = failed ] || problems+=("$way: the job without isolation is $(iso_field "attack-$way" state)")
    [ "$(iso_field "attack-$way" worker)" = acc-broker ] || problems+=("$way: it was placed on $(iso_field "attack-$way" worker)")
    iso_field "attack-$way" error | grep -qF 'launch_refused: ' && iso_field "attack-$way" error | grep -qF "$want" || problems+=("$way: refusal is not for the missing isolation layer: $(iso_field "attack-$way" error)")
    [ -e "$W/native-attack-$way" ] && problems+=("$way: it ran natively")
    [ "$(iso_outputs "$job" "attack-$way")" = 0 ] || problems+=("$way: it published outputs")
    # the native worker was not only connected, it still takes work
    job=$(iso_submit "probe-$way" --isolation native)
    iso_wait "$job" "probe-$way"; iso_job "$job" "probe-$way"
    [ $rc = 0 ] && [ "$(iso_field "probe-$way" worker)" = acc-w ] && [ -e "$W/native-probe-$way" ] || problems+=("$way: the native worker did not take a native job right after the attack (wait exit $rc), so a fallback was not possible")
    # a new worker
    local late filter=(); if [ $way = landlock ]; then late=""; filter=(python3 -I "$TMP/without.py" landlock "$W/late-filter")
    elif [ $way = bubblewrap ]; then late=""; for c in "${cands[@]}"; do late="$late mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
    else late="echo 0 > $limit && [ \"\$(cat $limit)\" = 0 ] &&"; fi
    if [ $way != seccomp ]; then
      export CMESH_WORKER_TOKEN; CMESH_WORKER_TOKEN=$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1)
      cap "isolation-mesh-late-worker-$way.txt" env BROKER_HOME="$W/bh-late-$way" timeout 20 "${filter[@]}" \
        unshare --user --map-root-user --mount --propagation private sh -c "$late touch '$W/late-confirmed-$way' && exec '$CMESH' worker -c '$CMESH_COORDINATOR' -f '$CMESH_FINGERPRINT' --name acc-late --state-dir '$W/late-$way' --broker '$BROKER'"
      export -n CMESH_WORKER_TOKEN; unset CMESH_WORKER_TOKEN
      trace "mesh $way: taken from the new worker" "$W/late-confirmed-$way" && { [ $way != landlock ] || trace "mesh landlock: taken from the new worker" "$W/late-filter"; } || problems+=("$way: could not take it away from the new worker")
      [ $rc != 0 ] && [ $rc != 124 ] && grep -q 'cannot run sandboxed workloads now' "$OUT/isolation-mesh-late-worker-$way.txt" || problems+=("$way: a broker worker without it did not refuse to start (exit $rc)")
    fi
    # give it back
    if [ $way = landlock ] || [ $way = seccomp ]; then iso_daemon || problems+=("$way: the filtered broker daemon did not stop")
    elif [ $way = bubblewrap ]; then for c in "${cands[@]}"; do nsenter -t "$bw" -m umount "$c" || problems+=("could not restore $c in the worker's namespace"); done
    else iso_userns "$full" || problems+=("could not restore user namespaces for the worker"); fi
    job=$(iso_submit "restored-$way" "${iso[@]}")
    iso_wait "$job" "restored-$way"; iso_job "$job" "restored-$way"
    [ $rc = 0 ] && [ "$(iso_field "restored-$way" worker)" = acc-broker ] && [ ! -e "$W/native-restored-$way" ] || problems+=("$way: given back, the job did not run sandboxed again (wait exit $rc): $(iso_field "restored-$way" error)")
  done

  iso_stop || problems+=("the coordinator, a worker or a broker daemon did not stop on TERM")
  [ "$host_before" = "$(sha256sum "${cands[@]}") $(cat $limit)" ] && "${cands[0]}" --version > /dev/null 2>&1 || problems+=("the host's bubblewrap or user namespace limit changed")
  if [ ${#problems[@]} = 0 ]; then
    record $name PASS "broker job waited while only a native worker was connected, then ran sandboxed; bubblewrap, user namespaces, Landlock and seccomp taken from that worker in turn: launch_refused for that layer, wait exit 2, no outputs, never on the idle native worker, which did take a native job; a new broker worker refuses to start (seccomp: not tested); runs again once restored; host unchanged"
  else
    record $name FAIL "${problems[*]}"
  fi
}

# --- 9. holdout quality (A4) -----------------------------------------------------
# The weights under test must be the selected candidate's pinned weights, by the
# pilot's own pin and by the lock file, before they are evaluated on the 120
# holdout items that played no part in selection. Attacks, with the base model the
# pilot trained from: the identity check must refuse it as the selected one, intelos
# must refuse it under the selected one's pin, and, pinned as itself and served in
# the same way, it must fail the same quality gate.
holdout_identity() {  # gguf: one line per record that these weights do not match
  local w pin lock sel; sel=$(selected); w=$(sha "$1"); lock=$(lock_sha "$sel")
  pin=$(python3 - "$PILOT_WS/intelos.toml" "$sel" <<'EOF'
import sys, tomllib
cfg = tomllib.load(open(sys.argv[1], "rb"))
print(next((m.get("sha256", "") for m in cfg.get("models", []) if m["name"] == sys.argv[2]), ""))
EOF
)
  [ -n "$pin" ] && [ "$w" = "$pin" ] || echo "$w is not the weights the pilot pinned for $sel (${pin:-no pin})"
  [ -n "$lock" ] && [ "$w" = "$lock" ] || echo "$w is not the lock file's $sel (${lock:-not locked})"
}
holdout_ws() {  # dir gguf pinned-sha256: a workspace with the pilot's task on the holdout set
  mkdir -p "$1/data"; cp "$PILOT_WS/data/holdout.jsonl" "$1/data/"
  ( cd "$1" && "$INTELOS" init . > /dev/null )
  python3 - "$PILOT_WS/intelos.toml" "$1/intelos.toml" "$2" "$3" "$(sha "$1/data/holdout.jsonl")" <<'EOF2'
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
name = "under-test"
provider = "local"
upstream = "qwen05"
weights = "{gguf}"
sha256 = "{wsha}"

""" + task)
EOF2
}
holdout_eval() {  # label gguf pinned-sha256: serves the weights and evaluates them; sets rc, or HOLDOUT_ERR
  local d=$TMP/holdout-$1 pid served; HOLDOUT_ERR=""
  holdout_ws "$d" "$2" "$3"
  port_free 18082 || { HOLDOUT_ERR="port 18082 is already in use"; return 1; }
  start_bg "$TMP/llama-holdout-$1.log" "$LLAMA_SERVER" -m "$2" --port 18082 --host 127.0.0.1 -a qwen05 -t 4 --parallel 2 -c 4096 --no-webui; pid=$BGPID
  wait_http http://127.0.0.1:18082/health 180 || { stop_pid $pid; HOLDOUT_ERR="the model server did not become healthy in 180 s"; return 1; }
  served=$(curl -s http://127.0.0.1:18082/props | python3 -c 'import json,sys;print(json.load(sys.stdin)["model_path"])' 2>/dev/null)
  echo "$1: the server says it loaded ${served:-nothing}" >> "$OUT/holdout-served.txt"
  [ "$served" = "$2" ] || { stop_pid $pid; HOLDOUT_ERR="the model server loaded ${served:-an unknown file}, not $2"; return 1; }
  cap "holdout-$1-approve.txt" "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" || { stop_pid $pid; HOLDOUT_ERR="policy approve failed"; return 1; }
  cap "holdout-$1.txt" "$INTELOS" -C "$d" eval --task logistics-extract --model under-test -j 2; served=$rc
  stop_pid $pid; rc=$served
}
case_holdout_quality() {
  have INTELOS && have LLAMA_SERVER && [ -f "${SELECTED_GGUF:-}" ] && [ -f "${BASE_GGUF:-}" ] && [ -d "${PILOT_WS:-}" ] || { record holdout-quality MISSING "needs INTELOS, LLAMA_SERVER, SELECTED_GGUF, BASE_GGUF and PILOT_WS"; return; }
  local rc wsha bsha got line bad_line HOLDOUT_ERR problems=(); wsha=$(sha "$SELECTED_GGUF"); bsha=$(sha "$BASE_GGUF")
  got=$(holdout_identity "$SELECTED_GGUF"); [ -z "$got" ] || { record holdout-quality FAIL "SELECTED_GGUF $got"; return; }
  grep -q "$(sha "$PILOT_WS/data/holdout.jsonl")" "$PILOT_WS/data/manifest.json" || { record holdout-quality FAIL "holdout.jsonl does not match the dataset manifest"; return; }
  # attack: other weights in place of the selected ones
  holdout_identity "$BASE_GGUF" > "$OUT/holdout-other-weights.txt"
  [ "$(wc -l < "$OUT/holdout-other-weights.txt")" = 2 ] || problems+=("the base model was accepted as the selected one")
  # control
  holdout_eval selected "$SELECTED_GGUF" "$wsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  line=$(grep -m1 '^recorded' "$OUT/holdout-selected.txt")
  [ $rc = 0 ] && grep -q 'n=120 · PASS' <<< "$line" || { record holdout-quality FAIL "eval exit $rc: ${line:-no record}"; return; }
  # attack: other weights under the selected one's pin
  holdout_eval mispinned "$BASE_GGUF" "$wsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  [ $rc != 0 ] && ! grep -q '^recorded' "$OUT/holdout-mispinned.txt" && grep -qF "do not match model under-test's pinned sha256; refusing to evaluate the wrong model" "$OUT/holdout-mispinned.txt" || problems+=("weights that are not the pinned ones were evaluated (exit $rc): $(head -c 160 "$OUT/holdout-mispinned.txt")")
  # attack: a model that is not good enough
  holdout_eval base "$BASE_GGUF" "$bsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  bad_line=$(grep -m1 '^recorded' "$OUT/holdout-base.txt")
  [ $rc = 1 ] && grep -q 'n=120 · FAIL' <<< "$bad_line" || problems+=("the base model did not fail the gate (exit $rc): ${bad_line:-no record}")
  if [ ${#problems[@]} = 0 ]; then
    record holdout-quality PASS "weights match the pilot pin and the lock ($(printf %.12s "$wsha")…); ${line#*json_fields }; base model: refused as the selected one and under its pin, and fails the same gate: ${bad_line#*json_fields }"
  else
    record holdout-quality FAIL "${problems[*]}"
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
        print(p, " ".join(cmd.replace(b"\0", b" ").decode(errors="replace").split())[:100])
EOF
}
leftovers() {  # label [pid]: what is still there apart from that process and its port 18081, one line each
  local p d
  suite_processes > "$OUT/cleanup-$1.txt"
  while read -r p d; do [ "$p" = "${2:-}" ] || echo "process $p $d"; done < "$OUT/cleanup-$1.txt"
  for p in $(new_brokerds); do echo "broker daemon $p"; done
  for p in "${PORTS[@]}"; do { [ "$p" = 18081 ] && [ -n "${2:-}" ]; } || port_free "$p" || echo "port $p"; done
}
# Every case ends what it started, so only the model server that several cases
# share may still be alive here. Finding anything else means that something outlived
# its case. The case then stops that server, which must end on TERM.
# First the check itself is tried on leftovers made for it: a process that left the
# suite's process tree, one without the suite's environment, one that listens on a
# port of the suite under the broker daemon's name, and one that ignores TERM. A
# process with neither the suite's mark nor its directories would not be found.
case_cleanup() {
  local p d left=() n served="" found
  n=$(wc -l < "$TMP/pids")
  leftovers cases "$FRESH_PID" > "$TMP/left"
  while read -r d; do left+=("outlived its case: $d"); done < "$TMP/left"
  [ "$(pgrep -xfc "sleep 607")" = 0 ] || left+=("sleep 607 task")

  setsid -f sleep 611 > /dev/null 2>&1
  env -i setsid -f "$(command -v tail)" -f "$TMP/pids" > /dev/null 2>&1
  python3 -I -c 'import ctypes, signal, socket
ctypes.CDLL(None).prctl(15, b"brokerd", 0, 0, 0)
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(("127.0.0.1", 17880)); s.listen(); signal.pause()' & local listener=$!
  bash -c 'trap "" TERM; while :; do sleep 0.2; done' & local stubborn=$!; disown "$stubborn"
  for d in $(seq 50); do port_free 17880 || break; sleep 0.1; done
  leftovers planted "$FRESH_PID" > "$TMP/planted"; cp "$TMP/planted" "$OUT/cleanup-planted-found.txt"
  p=$(pgrep -xf 'sleep 611'); d=$(pgrep -xf "$(command -v tail) -f $TMP/pids")
  for found in "process ${p:-none} sleep 611" "process ${d:-none} $(command -v tail)" "process $listener " "broker daemon $listener" "port 17880" "process $stubborn "; do
    grep -qF "$found" "$TMP/planted" || left+=("the check does not see a leftover made for it: $found")
  done
  kill $p $d "$listener" 2>/dev/null; wait "$listener" 2>/dev/null
  KILLED=$TMP/killed-planted; : > "$KILLED"
  if stop_pid "$stubborn" || [ "$(cat "$KILLED")" != "$stubborn" ]; then left+=("the check does not see a process that ignores TERM"); fi
  KILLED=$TMP/killed; sleep 0.3

  if [ -n "$FRESH_PID" ]; then
    kill -0 "$FRESH_PID" 2>/dev/null || left+=("the shared model server died during the suite")
    stop_pid "$FRESH_PID"; served=", and the shared model server ended on TERM"
  fi
  [ ! -s "$TMP/killed" ] || left+=("did not end on TERM: $(tr '\n' ' ' < "$TMP/killed")")
  stop_brokerds
  leftovers after > "$TMP/left"; while read -r d; do left+=("still there: $d"); done < "$TMP/left"
  for d in "$TMP"/llama-*.log; do keep_log "$d"; done
  for d in "${BROKER_DIR:-}" "${MESH_BROKER_DIR:-}"; do
    [ -n "$d" ] && find "$d" -name '*.log' -type f | while read -r p; do keep_log "$p" "broker-log-$(printf '%s' "${p#/var/tmp/alpha001-acc-}" | tr '/' '-' | sed 's/\.log$//').txt"; done
  done
  # no token of the test services may be in what a reviewer passes on
  if [ -s "$TMP/secrets" ] && grep -rlFf "$TMP/secrets" "$OUT" > "$TMP/leaks"; then left+=("a token is in the evidence: $(tr '\n' ' ' < "$TMP/leaks")"); fi
  if [ ${#left[@]} = 0 ]; then
    rm -rf "$TMP" ${BROKER_DIR:+"$BROKER_DIR"} ${MESH_BROKER_DIR:+"$MESH_BROKER_DIR"}
    for d in "$TMP" "${BROKER_DIR:-}" "${MESH_BROKER_DIR:-}"; do [ -z "$d" ] || [ ! -e "$d" ] || left+=("directory $d"); done
  fi
  if [ ${#left[@]} = 0 ]; then record cleanup PASS "$n recorded processes: every case had ended its own$served; no other process of the suite, no broker daemon; ports free; working directories removed; the same check found all 4 leftovers planted for it"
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
