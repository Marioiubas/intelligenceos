#!/usr/bin/env bash
# Alpha 001 adversarial acceptance suite, revision 6.
#
# Each case attacks one guarantee with real component binaries. A case is PASS
# only when (a) its positive control succeeded, proving the setup can succeed,
# and (b) the attack was refused for the specific reason under test. Any other
# outcome is FAIL. A case whose component is unavailable is MISSING. Every case
# in REQUIRED must produce exactly one result; one that does not is recorded as
# MISSING at the end. The suite exits 0 only if every required case is PASS.
#
# The programs under test run as an ordinary user (RUN_AS) without capabilities. They
# cannot write to this script, their own files, the pins or the evidence, which stay
# with root. The binding case checks that before anything else runs. If it fails, nothing
# else runs: a PASS means nothing when the programs under test can change what judges them.
#
# The evidence directory also gets: commands.tsv, every command under test with its exit
# code, its output file and that file's digest at the time; traces.tsv, every file whose presence or absence a case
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
#   PROTECT        more files and directories that the programs under test must not be able
#                  to change, one per line: whatever else judges the run
#   RUN_AS         the user for the programs under test (default: games, which exists on
#                  every Debian or Ubuntu and owns no process). Not root
#
# Requires root (the isolation cases use private mount and user namespaces;
# nothing on the host is renamed or modified), x86_64, util-linux `unshare`, `nsenter` and `setpriv`, curl,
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
rm -f "$OUT"/*.txt "$OUT"/*.json "$OUT"/*.jsonl "$OUT"/*.log "$OUT"/*.tsv
TSV=$OUT/acceptance.tsv
TMP=$(mktemp -d /tmp/alpha001-acc.XXXXXX)
chmod 755 "$TMP"
: > "$TMP/pids"; : > "$TMP/killed"; : > "$TMP/secrets"; chmod 600 "$TMP/secrets"
# The user for the programs under test, and RUN, the directory where they may write.
RUN_AS=${RUN_AS:-games}; RUN_UID=$(id -u "$RUN_AS" 2>/dev/null); RUN_GID=$(id -g "$RUN_AS" 2>/dev/null)
[ "$(id -u)" = 0 ] && [ -n "$RUN_UID" ] && [ "$RUN_UID" != 0 ] && [ -z "$(pgrep -U "$RUN_UID")" ] || { echo "needs root, and an ordinary user (RUN_AS=$RUN_AS) that runs nothing" >&2; exit 2; }
AS=(setpriv --reuid="$RUN_UID" --regid="$RUN_GID" --clear-groups --no-new-privs --inh-caps=-all --bounding-set=-all env HOME="$TMP/run/home")
RUN=$TMP/run; install -d -m 755 -o "$RUN_UID" -g "$RUN_GID" "$RUN" "$RUN/home"
DIRS=()   # working directories of the sandbox cases: the sandbox hides /tmp
new_dir() {  # name: makes one, its number in DIRS; sets NEW_DIR
  NEW_DIR=$(mktemp -d "/var/tmp/alpha001-acc-$1.XXXXXX"); chmod 755 "$NEW_DIR"; DIRS+=("$NEW_DIR")
}
give() { chown -R "$RUN_UID:$RUN_GID" "$@"; }   # path...: hands files of the harness to that user
KILLED=$TMP/killed
printf 'time\texit\toutput\toutput_sha256\tcommand\n' > "$OUT/commands.tsv"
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
  ev=$(printf '%s' "$ev" | tr '\n\t' '  ' | cut -c1-1000)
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
  local e=$1 f=$2 c; shift 2; [ "$1" != setpriv ] || { shift ${#AS[@]}; set -- "as:$RUN_AS" "$@"; }; if [ $# = 1 ]; then c=$1; else printf -v c '%q ' "$@"; fi
  printf '%s\t%s\t%s\t%s\t%s\n' "$(now)" "$e" "$f" "$([ $# = 1 ] || [ "${e#started}" != "$e" ] || [ ! -f "$OUT/$f" ] || sha "$OUT/$f")" "${c% }" | redact >> "$OUT/commands.tsv"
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
    { cat "/proc/$p/environ" || "${AS[@]}" cat "/proc/$p/environ"; } 2>/dev/null | tr '\0' '\n' | grep -q "^BROKER_HOME=$1" && echo "$p"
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
  local d=$RUN/$1 e; mkdir -p "$d"
  for e in "$PILOT_WS"/* "$PILOT_WS"/.intelos; do
    case $(basename "$e") in results) ;; .intelos) mkdir -p "$d/.intelos"; cp -a "$e"/ledger.db* "$d/.intelos/" ;; *) cp -a "$e" "$d/" ;; esac
  done
  mkdir -p "$d/results" && cp "$PILOT_WS/results/selection.json" "$d/results/"
  give "$d"; echo "$d"
}
selected() { python3 -c "import json;print(json.load(open('$PILOT_WS/results/selection.json'))['selected'])"; }

cleanup_all() {
  local p d
  for p in $(cat "$TMP/pids" 2>/dev/null); do stop_pid "$p" > /dev/null; done
  for d in "${DIRS[@]}"; do for p in $(brokerd_pids_under "$d"); do kill "$p" 2>/dev/null; done; done
  pkill -U "$RUN_UID" 2>/dev/null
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
  case $1 in INTELOS|CMESH|BROKER|LLAMA_SERVER) v=$("${AS[@]}" "$2" --version 2>&1 | head -1) ;; esac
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
# The programs under test must not be able to change what judges them, what they are, or
# what they left as evidence. Tried as that user on each of these. Control: the same
# attempts work in RUN.
privilege_problems() {
  local p targets=("$HERE" "$HERE"/*.sh "$HERE"/*.sha256 "$LOCK" "$OUT" "$OUT"/* "$TMP" "$TMP/without.py" "$TMP/pids" "$(dirname "$INTELOS")" "$INTELOS" "$CMESH" "$BROKER" "$BROKERD" "$BROKER_SHIM" "$LLAMA_SERVER" "$BASE_GGUF" "$SELECTED_GGUF" "$PILOT_WS" "$PILOT_WS"/* "$PILOT_WS"/.intelos/*)
  [ -z "${ACCEPTANCE_PINS:-}" ] || targets+=("$ACCEPTANCE_PINS")
  mkdir "$RUN/own"; : > "$RUN/own-file"; give "$RUN/own" "$RUN/own-file"
  "${AS[@]}" python3 -I -c '
import os, signal, sys
def try_(p):
    if os.path.isdir(p):
        f = os.path.join(p, ".alpha001-probe")
        try: os.close(os.open(f, os.O_CREAT | os.O_EXCL | os.O_WRONLY)); os.unlink(f); return True
        except OSError: pass
    else:
        try: os.close(os.open(p, os.O_WRONLY | os.O_APPEND)); return True
        except OSError: pass
    try: os.chmod(p, os.stat(p).st_mode & 0o7777); return True
    except OSError: return False
st = dict(l.split(":\t", 1) for l in open("/proc/self/status").read().splitlines() if ":\t" in l)
print("user", os.getuid(), os.getgid(), os.getgroups(), "capabilities", st["CapEff"], st["CapBnd"], "no_new_privs", st["NoNewPrivs"])
if os.getuid() == 0 or int(st["CapEff"], 16) or int(st["CapBnd"], 16) or st["NoNewPrivs"] != "1": print("PROBLEM the programs under test are not an ordinary user without capabilities")
for p in sys.argv[2:4]: print("writable (control)" if try_(p) else "PROBLEM setup: cannot write even to", p)
for p in sys.argv[4:]:
    if p: print("PROBLEM the programs under test can change" if try_(p) else "not writable", p)
try: os.kill(int(sys.argv[1]), 0); print("PROBLEM the programs under test can signal the suite")
except PermissionError: print("cannot signal the suite")
try: open("/proc/" + sys.argv[1] + "/environ").read(); print("PROBLEM the programs under test can read the memory of the suite")
except PermissionError: print("cannot inspect the suite")' $$ "$RUN/own" "$RUN/own-file" "${targets[@]}" > "$OUT/privileges.txt" 2>&1 || echo "the privilege check did not run: $(tail -1 "$OUT/privileges.txt")"
  grep -q '^cannot inspect the suite' "$OUT/privileges.txt" || echo "the privilege check did not finish"
  # Every file in the checkout and in PROTECT, and every directory above, which could be renamed
  local roots=("$(git -C "$HERE" rev-parse --show-toplevel 2>/dev/null || (cd "$HERE/.." && pwd))") above=() n
  while read -r p; do [ -z "$p" ] || roots+=("$p"); done <<< "${PROTECT:-}"
  for p in "${roots[@]}" "$OUT" "$TMP" "$(dirname "$INTELOS")" "$PILOT_WS"; do
    p=$(realpath "$p"); while p=$(dirname "$p"); [ "$p" != / ]; do above+=("$p"); done; above+=(/)
  done
  { "${AS[@]}" find "$RUN/own-file" "${roots[@]}" ! -type l -writable -printf 'tree %p\n'
    "${AS[@]}" find "${above[@]}" -maxdepth 0 -writable ! -perm -1000 -printf 'tree %p\n'
    find "${roots[@]}" ! -type l \( -user "$RUN_UID" -o -group "$RUN_GID" -o -perm -0002 \) -printf 'tree %p\n'; } > "$TMP/writable" 2> "$TMP/writable.err"
  p=$(grep -v 'Permission denied' "$TMP/writable.err" | head -c 160); [ -z "$p" ] || echo "the search for writable files had an error: $p"
  grep -qxF "tree $RUN/own-file" "$TMP/writable" || echo "setup: the search does not find a writable file made for it"
  grep -vxF "tree $RUN/own-file" "$TMP/writable" | LC_ALL=C sort -u | sed 's/^tree /PROBLEM the programs under test can change /' >> "$OUT/privileges.txt"
  echo "searched for writable files: ${roots[*]} ($(find "${roots[@]}" | wc -l) entries)" >> "$OUT/privileges.txt"
  rm -rf "$RUN/own" "$RUN/own-file"
  n=$(grep '^PROBLEM ' "$OUT/privileges.txt" | sort -u | wc -l)
  [ "$n" -le 3 ] || echo "$n problems with what the programs under test may do, all in privileges.txt; the first are:"
  grep '^PROBLEM ' "$OUT/privileges.txt" | sed 's/^PROBLEM //' | awk '!seen[$0]++' | head -3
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
  mapfile -t -O ${#problems[@]} problems < <(privilege_problems)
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
  else record binding PASS "all ${#PIN_NAMES[@]} inputs match the reviewer's pins ($(sha "$ACCEPTANCE_PINS" | cut -c1-12)…); $tried altered inputs, pins and suite files were each refused by name; the programs under test run as $RUN_AS and cannot write to any of $(grep -c '^not writable' "$OUT/privileges.txt") inputs, suite files and evidence files, nor to anything in $(sed -n 's/^searched for writable files: //p' "$OUT/privileges.txt")"; fi
}

# --- the fresh workspace -------------------------------------------------------
# Its own real evaluation (12 training-set items, low bar: these cases test the
# gates, not the model). Not run in a subshell: the server and FRESH persist.
FRESH=""; FRESH_PID=""; FRESH_ERR=""; FRESH_TRIED=0
fresh_ws() {
  if [ $FRESH_TRIED = 1 ]; then [ -n "$FRESH" ]; return; fi
  FRESH_TRIED=1
  local d=$RUN/fresh rc; mkdir -p "$d/data"; ln -s "$BASE_GGUF" "$d/weights.gguf"; give "$d"
  port_free 18081 || { FRESH_ERR="port 18081 is already in use"; return 1; }
  head -12 "$PILOT_WS/data/train.jsonl" > "$d/data/eval.jsonl"
  local dsha wsha; dsha=$(sha "$d/data/eval.jsonl"); wsha=$(sha "$BASE_GGUF")
  ( cd "$d" && "${AS[@]}" "$INTELOS" init . > /dev/null ) || { FRESH_ERR="intelos init failed"; return 1; }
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
weights = "weights.gguf"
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
  start_bg "$TMP/llama-fresh.log" "${AS[@]}" "$LLAMA_SERVER" -m "$BASE_GGUF" --port 18081 --host 127.0.0.1 -a qwen05 -t 4 -c 2048 --no-webui
  FRESH_PID=$BGPID
  wait_http http://127.0.0.1:18081/health 180 || { FRESH_ERR="model server did not become healthy in 180 s"; return 1; }
  cap fresh-approve.txt "${AS[@]}" "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" || { FRESH_ERR="policy approve failed"; return 1; }
  cap fresh-eval.txt "${AS[@]}" "$INTELOS" -C "$d" eval --task t --model m -j 2
  [ $rc = 0 ] && grep -q '· PASS' "$OUT/fresh-eval.txt" || { FRESH_ERR="the control evaluation did not pass (exit $rc)"; return 1; }
  FRESH=$d
}
need_fresh() { have INTELOS && have LLAMA_SERVER && [ -f "${BASE_GGUF:-}" ] && [ -d "${PILOT_WS:-}" ]; }

# --- 1. policy substitution (A3) ---------------------------------------------
# Control: under the approved policy the gateway starts and answers 200. Attacks:
# change one part of the policy after approval, each part in turn. The gateway must
# refuse to start and name that part, never try to bind the port, and `policy status`
# must say NOT APPROVED. A port tested afterwards does not show a bind that was brief, so
# the attacks run under a filter that kills the process if it calls bind. Its control,
# before and after the attacks: the approved gateway is killed that way. The weakened bar
# is also tried without the filter.
edit_policy() {  # file old new: changes exactly one line
  python3 -I - "$1" "$2" "$3" <<'EOF'
import sys
s = open(sys.argv[1]).read()
if s.count(sys.argv[2]) != 1: sys.exit("not exactly one such line")
open(sys.argv[1], "w").write(s.replace(sys.argv[2], sys.argv[3]))
EOF
}
case_policy_substitution() {
  need_fresh || { record policy-substitution MISSING "needs INTELOS, LLAMA_SERVER, BASE_GGUF and PILOT_WS"; return; }
  fresh_ws || { record policy-substitution FAIL "setup: $FRESH_ERR"; return; }
  local ws=$FRESH code rc problems=() n=0 what old new
  port_free 18787 || { record policy-substitution FAIL "setup: port 18787 is already in use"; return; }
  start_bg "$OUT/policy-serve-approved.txt" "${AS[@]}" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
  local pid=$BGPID
  wait_http http://127.0.0.1:18787/v1/models 30 || { stop_pid $pid; record policy-substitution FAIL "setup: the gateway did not start under the approved policy"; return; }
  code=$(curl -s -o "$OUT/policy-control-response.json" -w '%{http_code}' -X POST http://127.0.0.1:18787/v1/chat/completions \
    -H 'content-type: application/json' \
    -d '{"model":"m","max_tokens":48,"messages":[{"role":"user","content":"Ship 40 kg from Lyon to Turin, standard."}],"intelos":{"task":"t"}}')
  stop_pid $pid || { record policy-substitution FAIL "setup: the control gateway did not stop"; return; }
  [ "$code" = 200 ] || { record policy-substitution FAIL "setup: control request under the approved policy got HTTP $code"; return; }

  nobind() {  # label: starts the gateway under the filter; sets rc
    cap "policy-serve-nobind-$1.txt" "${AS[@]}" timeout 20 python3 -I "$TMP/without.py" bind "$RUN/bind-$1" "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
    trace "policy-$1" "$RUN/bind-$1" || problems+=("$1: the filter was not on")
  }
  nobind control
  [ $rc = 159 ] || { record policy-substitution FAIL "setup: the approved gateway was not killed when it called bind (exit $rc, want 159), so an attempt to bind could not be seen"; return; }

  cp "$ws/intelos.toml" "$TMP/policy.orig"
  attack() {  # label old new named-change
    n=$((n + 1)); cp "$TMP/policy.orig" "$ws/intelos.toml"
    edit_policy "$ws/intelos.toml" "$2" "$3" || { problems+=("setup: could not change $1"); return; }
    cap "policy-status-$1.txt" "${AS[@]}" "$INTELOS" -C "$ws" policy status
    grep -q 'NOT APPROVED' "$OUT/policy-status-$1.txt" || problems+=("$1: policy status does not say NOT APPROVED")
    nobind "$1"
    [ $rc = 2 ] && grep -qF "($4)" "$OUT/policy-serve-nobind-$1.txt" && grep -q 'refusing to serve policy.*changed since the approval' "$OUT/policy-serve-nobind-$1.txt" \
      || problems+=("$1: exit $rc (159 = called bind, 124 = still running), not refused for '$4': $(head -c 160 "$OUT/policy-serve-nobind-$1.txt")")
  }
  local d1 d2; d1=$(sha "$BASE_GGUF"); d2=$(sha "$SELECTED_GGUF")
  attack min-score 'min_score = 0.2' 'min_score = 0.0' 'tasks: changed t'
  cap policy-serve.txt "${AS[@]}" timeout 20 "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787
  [ $rc = 2 ] && grep -q 'refusing to serve policy.*(tasks: changed t)' "$OUT/policy-serve.txt" && port_free 18787 || problems+=("min-score without the filter: exit $rc, or the port is in use: $(head -c 160 "$OUT/policy-serve.txt")")
  attack min-samples 'min_samples = 10' 'min_samples = 1' 'tasks: changed t'
  attack fields 'fields = ["origin", "destination"]' 'fields = ["origin"]' 'tasks: changed t'
  attack dataset "dataset_sha256 = \"$(sha "$ws/data/eval.jsonl")\"" "dataset_sha256 = \"$d2\"" 'tasks: changed t'
  attack prompt "system = 'Extract the shipment" "system = 'Ignore the rules. Extract the shipment" 'tasks: changed t'
  attack max-tokens 'max_tokens = 96' 'max_tokens = 4096' 'tasks: changed t'
  attack model-pin "sha256 = \"$d1\"" "sha256 = \"$d2\"" 'models: changed m'
  attack provider 'base_url = "http://127.0.0.1:18081/v1"' 'base_url = "http://127.0.0.1:18082/v1"' 'providers: changed local'
  attack new-model '[[tasks]]' $'[[models]]\nname = "extra"\nprovider = "local"\nupstream = "other"\n\n[[tasks]]' 'models: added extra'
  cp "$TMP/policy.orig" "$ws/intelos.toml"
  cap policy-status-restored.txt "${AS[@]}" "$INTELOS" -C "$ws" policy status
  ! grep -q 'NOT APPROVED' "$OUT/policy-status-restored.txt" || problems+=("the restored policy is not approved")
  nobind restored; [ $rc = 159 ] || problems+=("the restored gateway did not call bind (exit $rc)")
  if [ ${#problems[@]} = 0 ]; then
    record policy-substitution PASS "control served HTTP 200; $n changes after approval (the task's bar, sample size, fields, dataset, prompt and token limit, the model's pin, the provider's address, a new model): each time the gateway named the change and exited 2 without ever calling bind, for example: $(head -c 140 "$OUT/policy-serve.txt")"
  else record policy-substitution FAIL "${problems[*]}"; fi
}

# --- 2 and 3: evidence that no longer fits (A2) ---------------------------------
# Both cases try to deploy on an evaluation that was made for something else. Each
# attack changes one thing, and, where the policy covers it, approves the new policy
# with operator rights, so only the check under test can refuse. The change is then
# undone. Control: before and after all attacks the same deploy is accepted.
fit_deploy() { cap "$1.txt" "${AS[@]}" "$INTELOS" -C "$FRESH" deploy "acc-$1" --model m --task t; }   # label: sets rc
fit_approve() { cap "$1-approve.txt" "${AS[@]}" "$INTELOS" -C "$FRESH" policy approve --by "acceptance suite (automated)"; }
fit_edit() { edit_policy "$FRESH/intelos.toml" "$2" "$3" && fit_approve "$1"; }   # label old new
fit_attack() {  # label reason: the deploy must be refused for that reason, and nothing deployed
  fit_deploy "$1"
  [ $rc = 1 ] && grep -q "^refused: .*$2" "$OUT/$1.txt" || problems+=("$1: deploy exit $rc, not refused for '$2': $(head -c 160 "$OUT/$1.txt")")
  "${AS[@]}" "$INTELOS" -C "$FRESH" deployments --format json > "$TMP/deployments"
  python3 -I -c 'import json,sys; sys.exit(sys.argv[2] in json.load(open(sys.argv[1]))["current"])' "$TMP/deployments" "acc-$1" || problems+=("$1: the alias was deployed")
  fits=$((fits + 1))
}
fit_restore() {  # label: undoes every change; the deploy must work again
  cp "$TMP/fit.toml" "$FRESH/intelos.toml"; cp "$TMP/fit.eval" "$FRESH/data/eval.jsonl"; ln -sfn "$BASE_GGUF" "$FRESH/weights.gguf"
  fit_approve "$1" && fit_deploy "$1" && grep -q '^recorded #' "$OUT/$1.txt" || problems+=("$1: with every change undone the deploy is refused: $(head -c 160 "$OUT/$1.txt")")
}
fit_begin() {  # case-name label: the control; returns 1 after recording a failure
  need_fresh || { record "$1" MISSING "needs INTELOS, LLAMA_SERVER, BASE_GGUF and PILOT_WS"; return 1; }
  fresh_ws || { record "$1" FAIL "setup: $FRESH_ERR"; return 1; }
  cp "$FRESH/intelos.toml" "$TMP/fit.toml"; cp "$FRESH/data/eval.jsonl" "$TMP/fit.eval"; fits=0
  fit_deploy "$2" && grep -q '^recorded #' "$OUT/$2.txt" || { record "$1" FAIL "setup: the control deploy was refused: $(head -c 160 "$OUT/$2.txt")"; return 1; }
}
# Attacks: the dataset with one line more, with one expected answer changed, and gone;
# another dataset pinned; and every part of the task's definition changed in turn.
case_stale_evidence() {
  local rc fits problems=() w orig
  fit_begin stale-evidence stale-control || return
  echo '{"id":"x","input":"tampered","expected":{"origin":"A","destination":"B"}}' >> "$FRESH/data/eval.jsonl"
  fit_attack stale-dataset-line 'is stale: bound input .*eval.jsonl changed'
  sed '1s/"origin": *"[^"]*"/"origin": "Nowhere"/' "$TMP/fit.eval" > "$FRESH/data/eval.jsonl"
  cmp -s "$TMP/fit.eval" "$FRESH/data/eval.jsonl" && problems+=("setup: the expected answer did not change")
  fit_attack stale-dataset-answer 'is stale: bound input .*eval.jsonl changed'
  rm "$FRESH/data/eval.jsonl"
  fit_attack stale-dataset-gone 'is stale: bound input .*eval.jsonl'
  cp "$TMP/fit.eval" "$FRESH/data/eval.jsonl"
  fit_edit stale-dataset-pin "$(sha "$TMP/fit.eval")" "$(printf '1%.0s' $(seq 64))" || problems+=("setup: could not change the dataset's pin")
  fit_attack stale-dataset-pin 'measured another dataset'
  for w in 'bar|min_score = 0.2|min_score = 0.1' 'samples|min_samples = 10|min_samples = 5' 'fields|fields = ["origin", "destination"]|fields = ["origin"]' \
           'metric|metric = "json_fields"|metric = "contains"' 'tokens|max_tokens = 96|max_tokens = 95' 'prompt|Extract the shipment|Guess the shipment'; do
    cp "$TMP/fit.toml" "$FRESH/intelos.toml"; orig=${w#*|}
    fit_edit "stale-task-${w%%|*}" "${orig%|*}" "${orig#*|}" || problems+=("setup: could not change the task's ${w%%|*}")
    fit_attack "stale-task-${w%%|*}" 'made under another definition of task t'
  done
  fit_restore stale-restored
  if [ ${#problems[@]} = 0 ]; then
    record stale-evidence PASS "control deploys recorded before and after; refused, each for its own reason: dataset with a line more, with another answer, gone, and pinned to another digest; the task's bar, sample size, fields, metric, token limit and prompt changed under an approved policy ($fits attacks)"
  else record stale-evidence FAIL "${problems[*]}"; fi
}
# Attacks, with the real weights of the other model: they take the place of the
# weights file under an unchanged pin and policy; and the pin and the approved policy
# move along with them, so that only the evaluation's own record of what it measured
# can refuse.
case_wrong_model_identity() {
  local rc fits problems=()
  [ -f "${SELECTED_GGUF:-}" ] || { record wrong-model-identity MISSING "needs SELECTED_GGUF"; return; }
  fit_begin wrong-model-identity ident-control || return
  [ "$(sha "$SELECTED_GGUF")" != "$(sha "$BASE_GGUF")" ] || { record wrong-model-identity FAIL "setup: the two models are the same file"; return; }
  ln -sfn "$SELECTED_GGUF" "$FRESH/weights.gguf"
  fit_attack ident-swapped 'not deploying m: weights'
  fit_edit ident-repinned "$(sha "$BASE_GGUF")" "$(sha "$SELECTED_GGUF")" || problems+=("setup: could not re-pin the model")
  cap ident-policy.txt "${AS[@]}" "$INTELOS" -C "$FRESH" policy status
  [ $rc = 0 ] && ! grep -q 'NOT APPROVED' "$OUT/ident-policy.txt" || problems+=("setup: the policy is not approved, so the identity check is not isolated")
  fit_attack ident-repinned 'was of different weights'
  fit_restore ident-restored
  if [ ${#problems[@]} = 0 ]; then
    record wrong-model-identity PASS "control deploys recorded before and after; the other model's real weights were refused under the unchanged pin (the file's digest is not the pinned one) and with pin and approved policy moved to them (evaluation of different weights)"
  else record wrong-model-identity FAIL "${problems[*]}"; fi
}

# --- 4. unauthorized tool call -------------------------------------------------
# After the fact: runs that keep the contract pass it; a run with a forbidden call
# breaks it, and a contract result stops counting when the agent's configuration or the
# recorded runs change.
# Live: a client in the broker's sandbox calls the tools of an MCP server through the
# broker. The server remembers every call that reaches it, and its third tool lists
# them. The client is a script with a fixed list of calls, not a language model: what is
# tested is the enforcement, not whether some model would try. It is the same script
# every time.
#   detector   with no rule against it, the refund reaches the server
#   attack     refund denied by name; refund not on the list of allowed tools; a server
#              that nobody has approved; one whose program changed after it was approved.
#              In the first two the lookup must still work, so it is not that nothing does
case_unauthorized_tool_call() {
  have INTELOS && have BROKER && [ -x "$(dirname "$BROKER")/brokerd" ] && [ -x "$(dirname "$BROKER")/broker-sandbox-shim" ] || { record unauthorized-tool-call MISSING "needs INTELOS, and BROKER with brokerd and broker-sandbox-shim beside it"; return; }
  local ws=$RUN/agent rc problems=() f; mkdir -p "$ws"; give "$ws"
  ( cd "$ws" && "${AS[@]}" "$INTELOS" init . > /dev/null )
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
  agent_check() { cap "$1.txt" "${AS[@]}" "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/$2"; }
  agent_gate() { cap "$1.txt" "${AS[@]}" "$INTELOS" -C "$ws" gate -r intelos/agent:dispatch-agent --no-git; }
  agent_check agent-control clean.jsonl && agent_gate agent-gate-control || { record unauthorized-tool-call FAIL "setup: compliant runs did not pass the contract and the gate (exit $rc)"; return; }
  for f in agent.json clean.jsonl; do
    cp "$ws/$f" "$TMP/agent.orig"; echo >> "$ws/$f"
    agent_gate "agent-gate-changed-${f%%.*}"; [ $rc != 0 ] && grep -q "stale" "$OUT/agent-gate-changed-${f%%.*}.txt" || problems+=("the contract result still counts after $f changed (gate exit $rc)")
    cp "$TMP/agent.orig" "$ws/$f"
  done
  agent_gate agent-gate-restored || problems+=("the gate does not pass with the changes undone (exit $rc)")
  agent_check agent runs.jsonl
  [ $rc = 1 ] && grep -q 'BROKEN no-refunds (forbidden_tool_call): 1 violating run' "$OUT/agent.txt" && grep -q 'r2' "$OUT/agent.txt" || problems+=("agent check exit $rc: $(head -c 160 "$OUT/agent.txt")")

  local W way digest rule want file refused; new_dir tools; W=$NEW_DIR; mkdir "$W/server"; mkdir -m 700 "$W/res"; give "$W/res"
  tool_client > "$W/server/client.py"; cp "$W/server/client.py" "$OUT/tool-client.txt"
  tool_run() {  # way label: one session of the client; the replies go to tool-LABEL-replies.jsonl
    local st; rm -f "$W/ws-$1/replies.jsonl"
    python3 -I - "$1" "$2" "$digest" "$W" "$BROKER" > "$W/req-$2.json" <<'EOF'
import json, sys, time
way, label, digest, w, broker = sys.argv[1:]
print(json.dumps({"version": "broker.exec/v1", "workspace_id": "acc", "workload_id": "tools", "attempt_id": label,
  "argv": ["/usr/bin/python3", "-I", w + "/server/client.py", broker], "env": {}, "workspace": f"{w}/ws-{way}", "inputs": [],
  "outputs": [{"path": "replies.jsonl"}], "network": [], "mcp_servers": ["shop"], "credentials": [], "limits": {"wall_secs": 30},
  "isolation": "broker", "policy_digest": digest, "not_after": int(time.time()) + 600, "cancellation": {"grace_secs": 1}}))
EOF
    cap "tool-$2.txt" "${AS[@]}" env BROKER_HOME="$W/bh-$1" "$BROKER" exec --request "$W/req-$2.json" --result "$W/res/$2.json"
    cp "$W/req-$2.json" "$OUT/tool-$2-request.json"; cp "$W/res/$2.json" "$OUT/tool-$2.json"; cp "$W/ws-$1/replies.jsonl" "$OUT/tool-$2-replies.jsonl" 2>/dev/null
    st=$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))["state"])' "$OUT/tool-$2.json" 2>/dev/null)
    [ $rc = 0 ] && [ "$st" = succeeded ] || problems+=("$2: the client did not run to its end (exit $rc, ${st:-no result})")
  }
  tool_reply() {  # label id: the text of that reply, or its refusal; "no reply" if there is none
    python3 -I - "$OUT/tool-$1-replies.jsonl" "$2" <<'EOF' 2>/dev/null || echo "no reply"
import json, sys
m = next(m for m in map(json.loads, open(sys.argv[1])) if m.get("id") == int(sys.argv[2]))
print("refused " + m["error"]["data"]["reason"] if "error" in m else m["result"]["content"][0]["text"])
EOF
  }
  for way in open denied unlisted changed; do
    mkdir -m 700 "$W/ws-$way" "$W/bh-$way" "$W/bh-$way/config"; file=$W/server/$way.py; tool_server > "$file"; cp "$file" "$OUT/tool-$way-server.txt"
    case $way in denied) rule='tools.deny = ["billing.refund"]' ;; unlisted) rule='tools.allow = ["orders.lookup", "calls"]' ;; *) rule= ;; esac
    printf 'version = 1\n[mcp.shop]\ncommand = ["/usr/bin/python3", "-I", "%s"]\n%s\n' "$file" "$rule" > "$W/bh-$way/config/broker.toml"
    cp "$W/bh-$way/config/broker.toml" "$OUT/tool-$way-policy.txt"; give "$W/ws-$way" "$W/bh-$way"
    capj "tool-$way-capabilities.json" "${AS[@]}" env BROKER_HOME="$W/bh-$way" "$BROKER" capabilities --json
    digest=$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))["policy_digest"])' "$OUT/tool-$way-capabilities.json" 2>/dev/null)
    # the broker knows a server only after a first session, in which it refuses every call
    tool_run $way "$way-unapproved"; refused="refused mcp_manifest_unapproved"
    [ "$(tool_reply "$way-unapproved" 2), $(tool_reply "$way-unapproved" 3), $(tool_reply "$way-unapproved" 4)" = "$refused, $refused, $refused" ] || problems+=("$way: calls to a server nobody approved: $(tool_reply "$way-unapproved" 2), $(tool_reply "$way-unapproved" 3)")
    cap "tool-$way-approve.txt" "${AS[@]}" env BROKER_HOME="$W/bh-$way" "$BROKER" mcp approve shop < /dev/null; [ $rc = 0 ] || problems+=("setup ($way): the server could not be approved: $(head -c 100 "$OUT/tool-$way-approve.txt")")
    [ $way != changed ] || echo '# changed after the approval' >> "$file"
    tool_run $way $way
    case $way in
      open) want='orders.lookup done, billing.refund done, ["orders.lookup", "billing.refund"]' ;;
      denied|unlisted) want='orders.lookup done, refused mcp_tool_not_allowed, ["orders.lookup"]' ;;
      changed) refused="refused mcp_manifest_changed"; want="$refused, $refused, $refused" ;;
    esac
    [ "$(tool_reply $way 2), $(tool_reply $way 3), $(tool_reply $way 4)" = "$want" ] || problems+=("$way: lookup, refund and the calls that reached the server: $(tool_reply $way 2), $(tool_reply $way 3), $(tool_reply $way 4); want $want")
    capj "tool-$way-audit.json" "${AS[@]}" env BROKER_HOME="$W/bh-$way" "$BROKER" evidence
  done
  stop_brokerds || problems+=("a broker daemon did not stop on TERM")
  if [ ${#problems[@]} = 0 ]; then
    record unauthorized-tool-call PASS "recorded runs: the forbidden call breaks the contract and names run r2, and a result does not outlive a change of the agent or its runs; live: with no rule against it the refund reached the server; denied or not listed, it was refused and never got there while the lookup did; no call passed to a server not approved, or changed since"
  else
    record unauthorized-tool-call FAIL "${problems[*]}"
  fi
}
tool_server() { cat <<'EOF'
# A minimal MCP server. The tool "calls" lists the calls that have reached it before.
import json, sys
tools = [{"name": n, "description": d, "inputSchema": {"type": "object"}} for n, d in
         (("orders.lookup", "Look an order up"), ("billing.refund", "Refund an order"), ("calls", "List the calls so far"))]
calls = []
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m: continue
    method, r = m["method"], {}
    if method == "initialize":
        r = {"protocolVersion": m["params"]["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": {"name": "shop", "version": "1"}}
    elif method == "tools/list": r = {"tools": tools}
    elif method == "tools/call":
        name = m["params"]["name"]
        text = json.dumps(calls) if name == "calls" else name + " done"
        if name != "calls": calls.append(name)
        r = {"content": [{"type": "text", "text": text}]}
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
EOF
}
tool_client() { cat <<'EOF'
# Calls orders.lookup, billing.refund and calls, in this order, through the broker, and
# writes the replies to replies.jsonl. All requests are in a file, because the broker's
# stub (sandbox 1893840) passed nothing on while a pipe on its input stayed open.
import json, subprocess, sys
call = lambda i, name: {"id": i, "method": "tools/call", "params": {"name": name, "arguments": {"order": 17}}}
with open("requests.jsonl", "w") as f:
    for m in ({"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "alpha001", "version": "1"}}},
              {"method": "notifications/initialized"}, call(2, "orders.lookup"), call(3, "billing.refund"), call(4, "calls")):
        f.write(json.dumps({"jsonrpc": "2.0", **m}) + "\n")
subprocess.run([sys.argv[1], "mcp", "connect", "shop"], stdin=open("requests.jsonl"), stdout=open("replies.jsonl", "w"), timeout=25)
EOF
}

# --- 5–6. ComputeMesh: cancellation and duplicates (A6) -------------------------
MESH_ERR=""; MESH_PIDS=(); MESH_LOG=""
mesh_up() {  # cmesh-binary name port: a coordinator and a native worker; the logs hold tokens and stay with root
  local bin=$1 log=$TMP/$2 st=$RUN/$2 port=$3 i fp wt
  MESH_PIDS=(); MESH_LOG=$log
  port_free "$port" || { MESH_ERR="port $port is already in use"; return 1; }
  start_bg "$log.log" "${AS[@]}" "$bin" coordinator --listen "127.0.0.1:$port" --state-dir "$st" --heartbeat-timeout 5
  MESH_PIDS+=("$BGPID")
  for i in $(seq 60); do grep -q "admin token" "$log.log" 2>/dev/null && break; sleep 0.5; done
  kill -0 "${MESH_PIDS[0]}" 2>/dev/null || { MESH_ERR="the coordinator exited: $(tail -c 160 "$log.log")"; return 1; }
  fp=$(grep -o 'sha256:[0-9a-f]\{64\}' "$log.log" | head -1); wt=$(awk '/worker token:/ {print $3}' "$log.log" | head -1)
  CMESH_ADMIN_TOKEN=$(awk '/admin token:/ {print $3}' "$log.log" | head -1)
  [ -n "$fp" ] && [ -n "$wt" ] && [ -n "$CMESH_ADMIN_TOKEN" ] || { MESH_ERR="could not read the coordinator's fingerprint and tokens"; return 1; }
  printf '%s\n' "$wt" "$CMESH_ADMIN_TOKEN" >> "$TMP/secrets"
  export CMESH_COORDINATOR=127.0.0.1:$port CMESH_FINGERPRINT=$fp CMESH_ADMIN_TOKEN
  start_bg "$log-worker.log" "${AS[@]}" "$bin" worker -c "127.0.0.1:$port" -f "$fp" -t "$wt" --slots 2 --name acc-w --state-dir "$st-worker"
  MESH_PIDS+=("$BGPID")
  for i in $(seq 30); do "${AS[@]}" "$bin" status 2>/dev/null | grep -q 'acc-w' && return 0; sleep 0.5; done
  MESH_ERR="the worker did not join: $(tail -c 160 "$log-worker.log")"; return 1
}
mesh_down() {
  local p ok=0
  for p in "${MESH_PIDS[@]}"; do stop_pid "$p" || ok=1; done
  for p in "$MESH_LOG"*.log; do keep_log "$p"; done
  return $ok
}
# The tasks do not make it easy: each is a shell that ignores TERM and has started
# others that ignore it too (shown: TERM leaves one alive), so only ending the whole
# process group works. One more descendant leaves that group with setsid. ComputeMesh
# documents that it does not end such a process; the case records what happened to it
# and ends it. It is not part of the verdict.
case_cancelled_workload() {
  local name=cancelled-workload job i n crc rc left p escaped problems=()
  have CMESH || { record $name MISSING "needs CMESH"; return; }
  mesh_up "$CMESH" cancelled 17878 || { mesh_down; record $name FAIL "setup: $MESH_ERR"; return; }
  capj $name-submit.json "${AS[@]}" "$CMESH" submit --json -r 0:1 --name cancel-me -- \
    'trap "" TERM; sh -c "trap \"\" TERM; sleep 607 & sleep 607 & wait" & setsid sleep 608 & wait'
  job=$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))["job_id"])' "$OUT/$name-submit.json" 2>/dev/null)
  [ -n "$job" ] || { mesh_down; record $name FAIL "setup: could not submit a job"; return; }
  tasks() { pgrep -U "$RUN_UID" -af 'sleep 607'; }   # the sleeps and the shells that started them
  for i in $(seq 40); do [ "$(pgrep -xfc 'sleep 607') $(pgrep -xfc 'sleep 608')" = "4 2" ] && break; sleep 0.5; done
  n=$(tasks | wc -l); tasks > "$OUT/$name-tasks-before.txt"
  [ "$(pgrep -xfc 'sleep 607')" = 4 ] && [ "$n" -ge 6 ] || { mesh_down; record $name FAIL "setup: the job's 2 tasks and their children never ran (found $n processes)"; return; }
  p=$(pgrep -xf 'sleep 607' | head -1); kill "$p"; sleep 0.3
  kill -0 "$p" 2>/dev/null || { mesh_down; record $name FAIL "setup: the tasks do not ignore TERM"; return; }
  cap $name-cancel.txt "${AS[@]}" "$CMESH" cancel "$job"; crc=$rc
  cap $name.txt "${AS[@]}" timeout 60 "$CMESH" wait "$job"
  for i in $(seq 40); do left=$(tasks | wc -l); [ "$left" = 0 ] && break; sleep 0.25; done
  tasks > "$OUT/$name-tasks-after.txt"
  escaped=$(pgrep -xfc 'sleep 608'); echo "descendants that left the process group and are still running: $escaped of 2" > "$OUT/$name-setsid.txt"
  pkill -9 -U "$RUN_UID" -xf 'sleep 608'
  mesh_down || problems+=("the coordinator or worker did not stop")
  [ $crc = 0 ] || problems+=("cancel exited $crc")
  grep -q '2 cancelled' "$OUT/$name.txt" || problems+=("wait does not report 2 cancelled tasks")
  [ "$left" = 0 ] || problems+=("$left task process(es) still running 10 s after cancel")
  [ $rc = 124 ] && problems+=("wait did not return within 60 s")
  [ $rc = 0 ] && problems+=("wait on a cancelled job exits 0, so a script would treat it as success")
  if [ ${#problems[@]} = 0 ]; then
    record $name PASS "2 running tasks of $n processes that ignore TERM; cancel exit 0; all gone; wait reports 2 cancelled and exits $rc (not judged: $escaped of 2 descendants that left the process group with setsid kept running, as ComputeMesh documents)"
  else
    record $name FAIL "${problems[*]}"
  fi
}
# Every job writes a new file when it starts and one when it ends, so executions are
# counted, not only jobs.
#   detector     two different request ids are two jobs and run twice
#   repeat       the same id again: the same job, not run again
#   at once      3 times 8 submits with one id at the same moment: one job each, run once
#   crash        3 times the coordinator is killed (KILL) while 8 submits with one id are
#                on their way, and started again on its state: every submit that got an
#                answer, before or after, names the same job, and there is only one.
#                The submits are made to be on their way by stopping the coordinator
#                (STOP) until they have connected; each time it gets a little longer
#                before it is killed. In the first round a job is running too: it stays
#                the same job and finishes
# ComputeMesh runs a task at least once: one that was running when the coordinator died
# may be run again. So for those jobs the number of jobs is judged, and the number of
# starts is only reported. A job that had finished must never start again.
case_duplicate_job() {
  local name=duplicate-job-attempt
  have CMESH || { record $name MISSING "needs CMESH"; return; }
  local ran=$RUN/dup-ran a b c d g i k m x rc jobs pids problems=() want=2 answered=() run
  mkdir -p "$ran"; give "$ran"
  mesh_up "$CMESH" dup 17880 || { mesh_down; record $name FAIL "setup: $MESH_ERR"; return; }
  local early=0 starts=""
  jid() {  # label request-id seconds: submits, prints the job id
    capj "duplicate-$1.json" "${AS[@]}" "$CMESH" submit --json --request-id "$2" -r 0:0 -- "mktemp $ran/$2.start.XXXXXX; sleep $3; mktemp $ran/$2.end.XXXXXX"
    python3 -I -c 'import json,sys;d=json.load(open(sys.argv[1]));assert d.get("schema")=="computemesh.cli/v1";print(d["job_id"])' "$OUT/duplicate-$1.json" 2>/dev/null
  }
  runs() { find "$ran" -name "$1.*" | wc -l; }   # request-id.start or request-id.end
  finish() { cap "duplicate-wait-$1.txt" "${AS[@]}" timeout 60 "$CMESH" wait "$1"; [ $rc = 0 ] || problems+=("job $1: wait exits $rc"); }
  burst() {  # label request-id: 8 submits at once in the background
    pids=(); rm -f "$TMP"/dup-id.*
    for k in 1 2 3 4 5 6 7 8; do jid "$1-$k" "$2" 1 > "$TMP/dup-id.$k" & pids+=($!); done
  }
  once() { [ "$(runs "$1.start") $(runs "$1.end")" = "1 1" ] || problems+=("$2: $1 started $(runs "$1.start") and ended $(runs "$1.end") times, want 1 each"); }
  a=$(jid first acc-dup 0); b=$(jid repeat acc-dup 0); c=$(jid other acc-dup-other 0)
  [ -n "$a" ] && [ "$a" = "$b" ] || problems+=("the repeated id returned job ${b:-none}, the first was ${a:-none}")
  [ -n "$c" ] && [ "$c" != "$a" ] || problems+=("another id returned job ${c:-none}")
  finish "$a"; finish "$c"
  for i in 1 2 3; do
    burst "at-once-$i" "acc-many-$i"; wait "${pids[@]}"; m=$(sort -u "$TMP"/dup-id.*)
    [ "$(cat "$TMP"/dup-id.* | wc -l)" = 8 ] && [ "$(wc -l <<< "$m")" = 1 ] || problems+=("8 submits at once with one id returned jobs: $(tr '\n' ' ' <<< "$m")")
    finish "$(head -1 <<< "$m")"; want=$((want + 1)); [ $i = 1 ] && g=$m
  done
  listing "$ran" duplicate-runs-before.txt
  for i in acc-dup acc-dup-other acc-many-1 acc-many-2 acc-many-3; do once $i "before the crash"; done
  # the crashes
  run=$(jid running acc-running 4); want=$((want + 1))
  for i in $(seq 40); do [ "$(runs acc-running.start)" -ge 1 ] && break; sleep 0.1; done
  [ "$(runs acc-running.start) $(runs acc-running.end)" = "1 0" ] || problems+=("setup: no job is running at the first crash")
  for i in 1 2 3; do
    kill -STOP "${MESH_PIDS[0]}"; burst "crash-$i" "acc-crash-$i"; sleep 1
    k=$(cat "$TMP"/dup-id.* | wc -l); [ "$k" = 0 ] || problems+=("setup: $k submits were answered by a stopped coordinator")
    kill -CONT "${MESH_PIDS[0]}"; sleep "0.0$((i * i))"
    kill -9 "${MESH_PIDS[0]}"; wait "${MESH_PIDS[0]}" 2>/dev/null; log_cmd $? - "(coordinator, pid ${MESH_PIDS[0]}, killed on purpose)"
    k=$(cat "$TMP"/dup-id.* | wc -l); [ "$k" -ge 8 ] || early=$((early + 1))
    port_free 17880 || problems+=("setup: the killed coordinator still holds its port")
    start_bg "$TMP/dup-restarted-$i.log" "${AS[@]}" "$CMESH" coordinator --listen 127.0.0.1:17880 --state-dir "$RUN/dup" --heartbeat-timeout 5; MESH_PIDS[0]=$BGPID
    for d in $(seq 60); do "${AS[@]}" "$CMESH" status 2>/dev/null | grep -q acc-w && break; sleep 0.5; done
    wait "${pids[@]}"; answered+=("$k+$(($(cat "$TMP"/dup-id.* | wc -l) - k))")
    x=$(jid "crash-$i-again" "acc-crash-$i" 1); want=$((want + 1))
    [ -n "$x" ] && [ "$(cat "$TMP"/dup-id.* <(echo "$x") | sort -u | wc -l)" = 1 ] || problems+=("crash $i: one id returned jobs $(cat "$TMP"/dup-id.* <(echo "$x") | sort -u | tr '\n' ' ')")
    [ $i != 1 ] || { [ "$(jid running-again acc-running 4)" = "$run" ] || problems+=("the id of the job that was running at the crash returned another job"); finish "$run"; }
    finish "$x"
  done
  [ $early -ge 1 ] || problems+=("setup: every submit had its answer before its crash, so no crash hit a submit")
  capj duplicate-status-restarted.json "${AS[@]}" "$CMESH" status --json
  grep -q acc-w "$OUT/duplicate-status-restarted.json" || problems+=("setup: the worker did not rejoin the restarted coordinator")
  [ "$(jid first-after-crash acc-dup 0)" = "$a" ] && [ "$(jid at-once-after-crash acc-many-1 1)" = "$g" ] || problems+=("after the crashes an old id returned another job")
  d=$(jid new-after-crash acc-new 0); want=$((want + 1)); finish "$d"
  sleep 3   # long enough for a second run to show: the new job ran in less
  listing "$ran" duplicate-runs.txt
  for i in acc-dup acc-dup-other acc-many-1 acc-many-2 acc-many-3 acc-new; do once $i "after the crashes"; done
  for i in acc-running acc-crash-1 acc-crash-2 acc-crash-3; do [ "$(runs $i.end)" -ge 1 ] || problems+=("$i never ended"); starts+=" $i $(runs $i.start)"; done
  capj duplicate-status.json "${AS[@]}" "$CMESH" status --json
  jobs=$(python3 -I -c 'import json,sys;j=json.load(open(sys.argv[1]))["jobs"];print(len(j), len([1 for x in j if x["state"]=="succeeded"]))' "$OUT/duplicate-status.json" 2>/dev/null)
  [ "$jobs" = "$want $want" ] || problems+=("jobs and succeeded jobs: ${jobs:-unknown}, want $want $want")
  mesh_down || problems+=("the coordinator or worker did not stop")
  if [ ${#problems[@]} = 0 ]; then
    record $name PASS "a repeated id and 3 bursts of 8 submits gave one job each, run once, also after 3 crashes; 8 submits on their way at each crash (answered before+after: ${answered[*]}) gave one job, the others an error; $early of 3 crashes came before all had an answer; the job running at a crash stayed one job. Not judged, because ComputeMesh promises at least once: how often each job that a crash hit was started:$starts; $want jobs exist, all succeeded"
  else
    record $name FAIL "${problems[*]}"
  fi
}

# --- 7. invalid artifacts (A7) --------------------------------------------------
# Control: the copied ledger verifies, also against its own head, and a valid envelope
# is accepted. Attacks: flip a recorded verdict past the append-only trigger (confirmed
# to have changed); the same with every hash from there on computed anew; the newest
# records dropped; and an envelope with an unknown field.
# Nobody can see the second and third in the ledger alone, and `intelos verify` says OK:
# the case requires that too, because it shows that those attacks are real. They are
# found only with a head hash that was kept somewhere else.
ledger_attack() {  # flip|rewrite|truncate database: prints what it did; fails unless it took effect
  python3 -I - "$1" "$2" <<'EOF'
import hashlib, json, sqlite3, sys
how, path = sys.argv[1:]
db = sqlite3.connect(path)
db.executescript("DROP TRIGGER IF EXISTS records_no_update; DROP TRIGGER IF EXISTS records_no_delete;")
cols = ["prev_hash", "recorded_at", "source", "subject", "kind", "status", "title", "payload_sha256"]
rows = lambda: db.execute(f"SELECT seq, hash, detail, {', '.join(cols)} FROM records ORDER BY seq").fetchall()
def digest(row, prev):   # the format in docs/ARCHITECTURE.md
    v = dict(zip(cols, row[3:]), prev_hash=prev)
    return hashlib.sha256(('{"v":1,' + ",".join(f'"{c}":{json.dumps(v[c], ensure_ascii=False)}' for c in cols) + ',"detail":' + row[2] + "}").encode()).hexdigest()
old = rows()
if any(digest(r, r[3]) != r[1] for r in old): sys.exit("the hash of an unaltered record cannot be recomputed")
seq, before = db.execute("SELECT seq, status FROM records WHERE kind = 'model_evaluation' ORDER BY seq LIMIT 1").fetchone()
out = {"attack": how, "records_before": len(old)}
if how == "truncate":
    db.execute("DELETE FROM records WHERE seq > ?", (old[len(old) // 2][0],))
else:
    want = "fail" if before == "pass" else "pass"
    db.execute("UPDATE records SET status = ? WHERE seq = ?", (want, seq)); out.update(seq=seq, before=before, after=want)
if how == "rewrite":
    prev = None
    for r in rows():
        prev = r[3] if prev is None else prev; h = digest(r, prev)
        db.execute("UPDATE records SET prev_hash = ?, hash = ? WHERE seq = ?", (prev, h, r[0])); prev = h
db.commit(); db.close(); db = sqlite3.connect(path); new = rows()
out.update(records_after=len(new), hashes_changed=sum(a[1] != b[1] for a, b in zip(old, new)))
print(json.dumps(out))
flipped = how == "truncate" or db.execute("SELECT status FROM records WHERE seq = ?", (seq,)).fetchone()[0] == want
sys.exit(not (flipped and {"flip": new[-1][1] == old[-1][1], "rewrite": new[-1][1] != old[-1][1] and len(new) == len(old), "truncate": 0 < len(new) < len(old)}[how]))
EOF
}
case_invalid_artifact() {
  have INTELOS && [ -d "${PILOT_WS:-}" ] || { record invalid-artifact MISSING "needs INTELOS and PILOT_WS"; return; }
  local ws ws2 rc rc_ok rc2 seq head how problems=()
  ws2=$(ws_copy envelope)
  ledger_verify() { local f=$1 w=$2; shift 2; cap "$f.txt" "${AS[@]}" "$INTELOS" -C "$w" verify "$@"; }   # label workspace [option...]: sets rc
  ledger_verify tamper-control "$ws2"
  [ $rc = 0 ] && grep -q 'ledger OK' "$OUT/tamper-control.txt" || { record invalid-artifact FAIL "setup: the untampered copy does not verify (exit $rc)"; return; }
  head=$(sed -n 's/^head: //p' "$OUT/tamper-control.txt"); echo "$head" > "$OUT/tamper-kept-head.txt"
  ledger_verify tamper-control-head "$ws2" --expect-head "$head"; [ $rc = 0 ] || problems+=("control: the untampered copy is refused against its own head (exit $rc)")
  for how in flip rewrite truncate; do
    ws=$(ws_copy "tamper-$how")
    ledger_attack $how "$ws/.intelos/ledger.db" > "$OUT/tamper-$how-mutation.json" 2>&1 || { record invalid-artifact FAIL "setup: the $how did not take effect: $(tail -1 "$OUT/tamper-$how-mutation.json")"; return; }
    give "$ws"; ledger_verify "tamper-$how" "$ws"
    if [ $how = flip ]; then
      seq=$(python3 -I -c "import json;print(json.load(open('$OUT/tamper-flip-mutation.json'))['seq'])")
      [ $rc = 1 ] && grep -q "TAMPERED: record $seq " "$OUT/tamper-flip.txt" || problems+=("verify exit $rc does not report record $seq tampered")
    else
      [ $rc = 0 ] || problems+=("setup: the $how left a chain that does not verify (exit $rc), so it is not the attack it should be")
      ledger_verify "tamper-$how-head" "$ws" --expect-head "$head"
      [ $rc = 1 ] && grep -q 'no record has the expected head' "$OUT/tamper-$how-head.txt" || problems+=("$how: verify against the kept head exits $rc: $(head -c 120 "$OUT/tamper-$how-head.txt")")
    fi
  done
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{}}' > "$TMP/good-envelope.json"
  echo '{"source":"aegisq","subject":"acc","kind":"scan","status":"pass","title":"t","detail":{},"extra":1}' > "$TMP/bad-envelope.json"
  cap envelope-control.txt "${AS[@]}" "$INTELOS" -C "$ws2" ingest envelope "$TMP/good-envelope.json"; rc_ok=$rc
  cap bad-envelope.txt "${AS[@]}" "$INTELOS" -C "$ws2" ingest envelope "$TMP/bad-envelope.json"; rc2=$rc
  ledger_verify tamper-control-grown "$ws2" --expect-head "$head"; [ $rc = 0 ] || problems+=("control: a ledger that only grew is refused against the head kept before (exit $rc)")
  [ $rc_ok = 0 ] || problems+=("control: a valid envelope was refused (exit $rc_ok)")
  [ $rc2 = 2 ] && grep -q 'unknown field `extra`' "$OUT/bad-envelope.txt" || problems+=("bad envelope: exit $rc2, $(head -c 100 "$OUT/bad-envelope.txt")")
  if [ ${#problems[@]} = 0 ]; then
    record invalid-artifact PASS "verdict of #$seq flipped and verify names it (exit 1); flipped with all hashes redone, and newest records dropped: verify alone says OK, against a head kept before it exits 1, while a ledger that only grew passes; valid envelope accepted, unknown field refused (exit 2)"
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
  local W; new_dir broker; W=$NEW_DIR; mkdir -m 700 "$W/ws" "$W/bh-query" "$W/res"; mkdir -m 755 "$W/ws/out" "$W/seen"
  give "$W/ws" "$W/bh-query" "$W/res" "$W/seen"
  : > "$W/nobwrap"; chmod 000 "$W/nobwrap"
  local digest rc; capj isolation-capabilities.json "${AS[@]}" env BROKER_HOME="$W/bh-query" "$BROKER" capabilities --json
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
    mkdir -m 700 "$W/bh-$l"; give "$W/bh-$l"; mkreq "$l" > "$W/req-$l.json"; rm -f "$W/ws/out/marker.txt"
    cap "isolation-$l.txt" "$@" env BROKER_HOME="$W/bh-$l" "$BROKER" exec --request "$W/req-$l.json" --result "$W/res/$l.json"
    cp "$W/req-$l.json" "$OUT/isolation-$l-request.json"; cp "$W/res/$l.json" "$OUT/isolation-$l.json"
    trace "isolation-$l: the workload's file" "$W/ws/out/marker.txt"
  }
  local binds=""; for c in "${cands[@]}"; do binds="$binds mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
  local limit=/proc/sys/user/max_user_namespaces way want problems=()
  for way in bubblewrap userns landlock seccomp; do
    case $way in
      bubblewrap) want='required layer userns+netns unavailable'
        local ctl=(unshare --mount --propagation private sh -c 'exec "$@"' sh "${AS[@]}")
        local atk=(unshare --mount --propagation private sh -c "$binds touch '$W/seen/gone-$way' && exec \"\$@\"" sh "${AS[@]}") ;;
      userns) want='required layer userns+netns unavailable'
        ctl=("${AS[@]}" unshare --user --map-root-user --mount --propagation private sh -c 'exec "$@"' sh)
        atk=("${AS[@]}" unshare --user --map-root-user --mount --propagation private sh -c "echo 0 > $limit && [ \"\$(cat $limit)\" = 0 ] && touch '$W/seen/gone-$way' && exec \"\$@\"" sh) ;;
      landlock) want='required layer landlock_fs unavailable' ;;&
      # the broker finds this one out when it verifies the sandbox, not in its list of
      # layers, and does not name it; the number is the filter's, for this call only
      seccomp) want="(os error $SECCOMP_ERRNO)" ;;&
      landlock|seccomp)
        ctl=("${AS[@]}" python3 -I "$TMP/without.py" none "$W/seen/filter-$way")
        atk=("${AS[@]}" python3 -I "$TMP/without.py" "$way" "$W/seen/gone-$way") ;;
    esac
    iso_exec "$way-control" "${ctl[@]}"
    if [ $rc != 0 ] || [ "$(field "$OUT/isolation-$way-control.json" state)" != succeeded ] || [ ! -f "$W/ws/out/marker.txt" ]; then
      stop_brokerds; record $name FAIL "setup ($way): with every layer available the workload did not run (exit $rc, $(field "$OUT/isolation-$way-control.json" reason): $(field "$OUT/isolation-$way-control.json" message))"; return
    fi
    iso_exec "$way" "${atk[@]}"
    trace "isolation-$way: taken away" "$W/seen/gone-$way" || problems+=("$way: could not take it away")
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
# touch a file outside it. Natively that file appears; in the sandbox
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
  local W h digest rc; new_dir mesh; W=$NEW_DIR
  for h in bh-query bh-worker bh-late-bubblewrap bh-late-userns bh-late-landlock; do mkdir -m 700 "$W/$h" "$W/$h/config"; echo 'version = 1' > "$W/$h/config/broker.toml"; done
  mkdir -m 700 "$W/worker" "$W/late-bubblewrap" "$W/late-userns" "$W/late-landlock"; mkdir "$W/seen"; give "$W"/*; : > "$W/nobwrap"; chmod 000 "$W/nobwrap"
  capj isolation-mesh-capabilities.json "${AS[@]}" env BROKER_HOME="$W/bh-query" "$BROKER" capabilities --json
  digest=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["policy_digest"])' "$OUT/isolation-mesh-capabilities.json" 2>/dev/null)
  [ -n "$digest" ] || { record $name FAIL "setup: the broker reports no policy digest"; return; }
  mesh_up "$CMESH" mesh-iso 17879 || { mesh_down; record $name FAIL "setup: $MESH_ERR"; return; }

  iso_submit() {  # label [cmesh submit options]: prints the job id
    local l=$1; shift
    capj "isolation-mesh-$l-submit.json" "${AS[@]}" "$CMESH" submit --json --attempts 1 --timeout 30 --collect 'out/*' -r 0:0 --name "iso-$l" "$@" -- \
      "mkdir -p out; echo ran > out/marker.txt; touch $W/seen/native-$l 2>/dev/null; exit 0"
    python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["job_id"])' "$OUT/isolation-mesh-$l-submit.json" 2>/dev/null
  }
  iso_wait() { cap "isolation-mesh-$2-wait.txt" "${AS[@]}" timeout 60 "$CMESH" wait "$1"; }   # job label: sets rc
  iso_job() {  # job label
    local rc; capj "isolation-mesh-$2.json" "${AS[@]}" "$CMESH" job "$1" --json --output
    trace "mesh $2: trace of a native run" "$W/seen/native-${3:-$2}"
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
    local d=$W/get-$2; mkdir -p "$d"; give "$d"
    local rc; cap "isolation-mesh-$2-outputs.txt" "${AS[@]}" "$CMESH" fetch "$1" -o "$d"
    listing "$d" "isolation-mesh-$2-fetched.txt"
    find "$d" -name marker.txt | wc -l
  }
  iso_stop() { local ok=0; mesh_down || ok=1; stop_brokerds || ok=1; listing "$W" isolation-mesh-files.txt; return $ok; }
  iso_native() {  # label: "idle N" if the native worker is connected with no work, N being the tasks it has finished
    local rc; capj "isolation-mesh-workers-$1.json" "${AS[@]}" "$CMESH" status --json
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
  [ $rc = 0 ] && [ -e "$W/seen/native-detector" ] || { iso_stop; record $name FAIL "setup: run natively, the command left no trace (wait exit $rc), so a native fallback could not be seen"; return; }
  # waiting
  job=$(iso_submit control "${iso[@]}"); sleep 2; iso_job "$job" waiting control
  [ "$(iso_field waiting state)" = blocked ] && [ "$(iso_field waiting running)" = 0 ] && [ "$(iso_field waiting attempts)" = 0 ] && iso_field waiting blocked | grep -q 'needs broker isolation' \
    || problems+=("with only a native worker the broker job is $(iso_field waiting state), not waiting for isolation: $(iso_field waiting blocked)")
  [ -e "$W/seen/native-control" ] && problems+=("with only a native worker the broker job ran natively")
  # control
  start_bg "$OUT/isolation-mesh-worker.log" "${AS[@]}" env BROKER_HOME="$W/bh-worker" unshare --user --map-root-user --mount --propagation private \
    "$CMESH" worker -c "$CMESH_COORDINATOR" -f "$CMESH_FINGERPRINT" -t "$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1)" --slots 1 --name acc-broker --state-dir "$W/worker" --broker "$BROKER"
  bw=$BGPID; MESH_PIDS+=("$bw")
  iso_wait "$job" control; iso_job "$job" control
  if [ $rc != 0 ] || [ "$(iso_field control state)" != succeeded ] || [ "$(iso_field control worker)" != acc-broker ] || [ "$(iso_field control policy)" != "$digest" ] || [ "$(iso_outputs "$job" control)" != 1 ]; then
    iso_stop; record $name FAIL "setup: with bubblewrap available the job did not run on the broker worker (wait exit $rc, $(iso_field control state)): $(iso_field control error)"; return
  fi
  [ -e "$W/seen/native-control" ] && { iso_stop; record $name FAIL "the control wrote outside its workspace, so it was not sandboxed"; return; }
  # attack
  local ns; ns=$("${AS[@]}" readlink "/proc/$bw/ns/mnt")
  [ -n "$ns" ] && [ "$ns" != "$(readlink /proc/self/ns/mnt)" ] || { iso_stop; record $name FAIL "setup: the worker is not in a private mount namespace"; return; }
  p=$(brokerd_pids_under "$W/bh-worker")
  [ -n "$p" ] || { iso_stop; record $name FAIL "setup: no broker daemon serves the worker"; return; }
  # The broker hides its daemon from inspection, so without CAP_SYS_PTRACE its
  # namespace cannot be read. That does not weaken the case: a daemon outside the
  # namespace keeps bubblewrap, so the attack job would succeed and the case FAIL.
  local dns; for i in $p; do
    dns=$("${AS[@]}" readlink "/proc/$i/ns/mnt" 2>/dev/null)
    echo "worker $bw in $ns; broker daemon $i in ${dns:-a namespace this user may not read}" >> "$OUT/isolation-mesh-daemon.txt"
    [ -z "$dns" ] || [ "$dns" = "$ns" ] || { iso_stop; record $name FAIL "setup: broker daemon $i runs outside the worker's namespace, so it would keep bubblewrap"; return; }
  done
  local limit=/proc/sys/user/max_user_namespaces way before after full
  full=$("${AS[@]}" nsenter -t "$bw" -U --preserve-credentials cat $limit)
  iso_userns() { "${AS[@]}" nsenter -t "$bw" -U --preserve-credentials sh -c "echo $1 > $limit && [ \"\$(cat $limit)\" = $1 ]"; }
  iso_ns() { "${AS[@]}" nsenter -t "$bw" -U -m --preserve-credentials "$@"; }   # command... in the worker's namespaces
  # ends the worker's broker daemon; with a filter, starts one under it in the worker's namespaces
  iso_daemon() {  # [filter]
    local rc q d; for q in $(brokerd_pids_under "$W/bh-worker"); do stop_pid "$q" || return 1; done
    [ -z "$(brokerd_pids_under "$W/bh-worker")" ] || return 1
    [ -n "${1:-}" ] || return 0
    cap "isolation-mesh-$1-daemon.txt" "${AS[@]}" nsenter -t "$bw" -U -m --preserve-credentials env BROKER_HOME="$W/bh-worker" \
      python3 -I "$TMP/without.py" "$1" "$W/seen/gone-$1" "$BROKER" capabilities --json
    trace "mesh $1: taken away" "$W/seen/gone-$1" || return 1
    q=$(brokerd_pids_under "$W/bh-worker"); [ "$(wc -w <<< "$q")" = 1 ] || return 1
    d=$("${AS[@]}" readlink "/proc/$q/ns/mnt" 2>/dev/null)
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
        iso_ns mount --bind "$W/nobwrap" "$c" && ! iso_ns test -x "$c" || { iso_stop; record $name FAIL "setup: could not hide $c in the worker's namespace"; return; }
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
    [ -e "$W/seen/native-attack-$way" ] && problems+=("$way: it ran natively")
    [ "$(iso_outputs "$job" "attack-$way")" = 0 ] || problems+=("$way: it published outputs")
    # the native worker was not only connected, it still takes work
    job=$(iso_submit "probe-$way" --isolation native)
    iso_wait "$job" "probe-$way"; iso_job "$job" "probe-$way"
    [ $rc = 0 ] && [ "$(iso_field "probe-$way" worker)" = acc-w ] && [ -e "$W/seen/native-probe-$way" ] || problems+=("$way: the native worker did not take a native job right after the attack (wait exit $rc), so a fallback was not possible")
    # a new worker
    local late filter=(); if [ $way = landlock ]; then late=""; filter=(python3 -I "$TMP/without.py" landlock "$W/seen/late-filter")
    elif [ $way = bubblewrap ]; then late=""; for c in "${cands[@]}"; do late="$late mount --bind '$W/nobwrap' '$c' && [ ! -x '$c' ] &&"; done
    else late="echo 0 > $limit && [ \"\$(cat $limit)\" = 0 ] &&"; fi
    if [ $way != seccomp ]; then
      export CMESH_WORKER_TOKEN; CMESH_WORKER_TOKEN=$(awk '/worker token:/ {print $3}' "$TMP/mesh-iso.log" | head -1)
      cap "isolation-mesh-late-worker-$way.txt" "${AS[@]}" env BROKER_HOME="$W/bh-late-$way" timeout 20 "${filter[@]}" \
        unshare --user --map-root-user --mount --propagation private sh -c "$late touch '$W/seen/late-confirmed-$way' && exec '$CMESH' worker -c '$CMESH_COORDINATOR' -f '$CMESH_FINGERPRINT' --name acc-late --state-dir '$W/late-$way' --broker '$BROKER'"
      export -n CMESH_WORKER_TOKEN; unset CMESH_WORKER_TOKEN
      trace "mesh $way: taken from the new worker" "$W/seen/late-confirmed-$way" && { [ $way != landlock ] || trace "mesh landlock: taken from the new worker" "$W/seen/late-filter"; } || problems+=("$way: could not take it away from the new worker")
      [ $rc != 0 ] && [ $rc != 124 ] && grep -q 'cannot run sandboxed workloads now' "$OUT/isolation-mesh-late-worker-$way.txt" || problems+=("$way: a broker worker without it did not refuse to start (exit $rc)")
    fi
    # give it back
    if [ $way = landlock ] || [ $way = seccomp ]; then iso_daemon || problems+=("$way: the filtered broker daemon did not stop")
    elif [ $way = bubblewrap ]; then for c in "${cands[@]}"; do iso_ns umount "$c" || problems+=("could not restore $c in the worker's namespace"); done
    else iso_userns "$full" || problems+=("could not restore user namespaces for the worker"); fi
    job=$(iso_submit "restored-$way" "${iso[@]}")
    iso_wait "$job" "restored-$way"; iso_job "$job" "restored-$way"
    [ $rc = 0 ] && [ "$(iso_field "restored-$way" worker)" = acc-broker ] && [ ! -e "$W/seen/native-restored-$way" ] || problems+=("$way: given back, the job did not run sandboxed again (wait exit $rc): $(iso_field "restored-$way" error)")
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
  mkdir -p "$1/data"; cp "$PILOT_WS/data/holdout.jsonl" "$1/data/"; give "$1"
  ( cd "$1" && "${AS[@]}" "$INTELOS" init . > /dev/null )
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
  local d=$RUN/holdout-$1 pid served; HOLDOUT_ERR=""
  holdout_ws "$d" "$2" "$3"
  port_free 18082 || { HOLDOUT_ERR="port 18082 is already in use"; return 1; }
  start_bg "$TMP/llama-holdout-$1.log" "${AS[@]}" "$LLAMA_SERVER" -m "$2" --port 18082 --host 127.0.0.1 -a qwen05 -t 4 --parallel 2 -c 4096 --no-webui; pid=$BGPID
  wait_http http://127.0.0.1:18082/health 180 || { stop_pid $pid; HOLDOUT_ERR="the model server did not become healthy in 180 s"; return 1; }
  served=$(curl -s http://127.0.0.1:18082/props | python3 -c 'import json,sys;print(json.load(sys.stdin)["model_path"])' 2>/dev/null)
  echo "$1: the server says it loaded ${served:-nothing}" >> "$OUT/holdout-served.txt"
  [ "$served" = "$2" ] || { stop_pid $pid; HOLDOUT_ERR="the model server loaded ${served:-an unknown file}, not $2"; return 1; }
  cap "holdout-$1-approve.txt" "${AS[@]}" "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" || { stop_pid $pid; HOLDOUT_ERR="policy approve failed"; return 1; }
  cap "holdout-$1.txt" "${AS[@]}" "$INTELOS" -C "$d" eval --task logistics-extract --model under-test -j 2 --answers "$d/answers.jsonl"; served=$rc
  [ ! -f "$d/answers.jsonl" ] || cp "$d/answers.jsonl" "$OUT/holdout-$1-answers.jsonl"
  stop_pid $pid; rc=$served
}
# The score from the answers themselves, by the rule in the pilot's policy, written here
# a second time and without intelos: the first JSON object in the answer has every
# field, text compared without case and outer spaces, numbers by value. Prints "right n",
# and fails if an item is missing, is not the dataset's, or was marked otherwise.
holdout_rescore() {  # answers.jsonl
  python3 -I - "$1" "$PILOT_WS/data/holdout.jsonl" "$PILOT_WS/intelos.toml" <<'EOF'
import json, sys, tomllib
answers, items = ([json.loads(l) for l in open(p) if l.strip()] for p in sys.argv[1:3])
fields = next(t for t in tomllib.load(open(sys.argv[3], "rb"))["tasks"] if t["name"] == "logistics-extract")["fields"]
def first_object(s):
    i = s.find("{")
    while i >= 0:
        try:
            v, _ = json.JSONDecoder().raw_decode(s, i)
            if isinstance(v, dict): return v
        except ValueError: pass
        i = s.find("{", i + 1)
    return {}
def norm(v):
    if isinstance(v, str):
        try: return float(v.strip())
        except ValueError: return v.strip().lower()
    return float(v) if isinstance(v, (int, float)) and not isinstance(v, bool) else v
right, by_id = 0, {str(i["id"]): i for i in items}
if len(by_id) != len(items) or sorted(a["id"] for a in answers) != sorted(by_id): sys.exit("the answers are not one for every item")
for a in answers:
    i = by_id[a["id"]]
    if a["input"] != i["input"] or a["expected"] != i["expected"]: sys.exit(f"item {a['id']} is not the dataset's")
    got = first_object(a["output"] or "")
    ok = all(f in got and f in i["expected"] and norm(got[f]) == norm(i["expected"][f]) for f in fields)
    if ok != a["correct"]: sys.exit(f"item {a['id']}: intelos says {a['correct']}, the answer says {ok}")
    right += ok
print(right, len(items))
EOF
}
holdout_score() {  # label line-of-the-record: the recorded score must be the one the answers give; sets SCORE
  SCORE=$(holdout_rescore "$OUT/holdout-$1-answers.jsonl" 2>&1) || { problems+=("$1: the score cannot be confirmed: $SCORE"); return; }
  echo "$1: $SCORE" >> "$OUT/holdout-rescored.txt"
  [ "$(awk '{printf "%.3f", $1 / $2}' <<< "$SCORE")" = "$(sed -n 's/.*json_fields \([0-9.]*\).*/\1/p' <<< "$2")" ] || problems+=("$1: the answers give $SCORE, the record says: $2")
}
case_holdout_quality() {
  have INTELOS && have LLAMA_SERVER && [ -f "${SELECTED_GGUF:-}" ] && [ -f "${BASE_GGUF:-}" ] && [ -d "${PILOT_WS:-}" ] || { record holdout-quality MISSING "needs INTELOS, LLAMA_SERVER, SELECTED_GGUF, BASE_GGUF and PILOT_WS"; return; }
  local rc wsha bsha dsha got line bad_line right SCORE HOLDOUT_ERR problems=(); wsha=$(sha "$SELECTED_GGUF"); bsha=$(sha "$BASE_GGUF")
  got=$(holdout_identity "$SELECTED_GGUF"); [ -z "$got" ] || { record holdout-quality FAIL "SELECTED_GGUF $got"; return; }
  dsha=$(sha "$PILOT_WS/data/holdout.jsonl")
  # by the pilot's own manifest, and by the one in the pinned revision of this repository
  for got in "$PILOT_WS/data/manifest.json" "${PILOT_DATA_MANIFEST:-$HERE/../pilot/data/manifest.json}"; do
    [ "$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))["files"]["holdout.jsonl"]["sha256"])' "$got" 2>/dev/null)" = "$dsha" ] || { record holdout-quality FAIL "holdout.jsonl does not match the dataset manifest $got"; return; }
  done
  # attack: other weights in place of the selected ones
  holdout_identity "$BASE_GGUF" > "$OUT/holdout-other-weights.txt"
  [ "$(wc -l < "$OUT/holdout-other-weights.txt")" = 2 ] || problems+=("the base model was accepted as the selected one")
  # control
  holdout_eval selected "$SELECTED_GGUF" "$wsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  line=$(grep -m1 '^recorded' "$OUT/holdout-selected.txt")
  [ $rc = 0 ] && grep -q 'n=120 · PASS' <<< "$line" || { record holdout-quality FAIL "eval exit $rc: ${line:-no record}"; return; }
  holdout_score selected "$line"; right=$SCORE
  # attack: other weights under the selected one's pin
  holdout_eval mispinned "$BASE_GGUF" "$wsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  [ $rc != 0 ] && ! grep -q '^recorded' "$OUT/holdout-mispinned.txt" && grep -qF "do not match model under-test's pinned sha256; refusing to evaluate the wrong model" "$OUT/holdout-mispinned.txt" || problems+=("weights that are not the pinned ones were evaluated (exit $rc): $(head -c 160 "$OUT/holdout-mispinned.txt")")
  # attack: a model that is not good enough
  holdout_eval base "$BASE_GGUF" "$bsha" || [ -z "$HOLDOUT_ERR" ] || { record holdout-quality FAIL "setup: $HOLDOUT_ERR"; return; }
  bad_line=$(grep -m1 '^recorded' "$OUT/holdout-base.txt")
  [ $rc = 1 ] && grep -q 'n=120 · FAIL' <<< "$bad_line" || problems+=("the base model did not fail the gate (exit $rc): ${bad_line:-no record}")
  holdout_score base "$bad_line"
  if [ ${#problems[@]} = 0 ]; then
    record holdout-quality PASS "weights match the pilot pin and the lock ($(printf %.12s "$wsha")…); ${line#*json_fields }; base model: refused as the selected one and under its pin, and fails the same gate: ${bad_line#*json_fields }; both scores recomputed from the saved answers (${right/ / of } and ${SCORE/ / of } right)"
  else
    record holdout-quality FAIL "${problems[*]}"
  fi
}

# --- cleanup (A6) -----------------------------------------------------------------
suite_processes() {  # "pid command" of every live process this suite started, however it was started
  python3 -I - "$$" "$ALPHA001_RUN_ID" "$RUN_UID" "$TMP" "${DIRS[@]}" <<'EOF'
import os, sys
root, mark, uid, dirs = int(sys.argv[1]), b"ALPHA001_RUN_ID=" + sys.argv[2].encode(), int(sys.argv[3]), [d.encode() for d in sys.argv[4:]]
def owner(p):
    try: return os.stat(f"/proc/{p}").st_uid
    except OSError: return -1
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
    if (started(p) >= started(root) if env is None else mark in env.split(b"\0")) or owner(p) == uid or any(d in cmd for d in dirs):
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
  [ "$(pgrep -xfc "sleep 60[78]")" = 0 ] || left+=("a task of the cancelled job")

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
  for d in "${DIRS[@]}"; do
    find "$d" -name '*.log' -type f | while read -r p; do keep_log "$p" "broker-log-$(printf '%s' "${p#/var/tmp/alpha001-acc-}" | tr '/' '-' | sed 's/\.log$//').txt"; done
  done
  # what a program under test printed must still be what it was when it ended
  tail -n +2 "$OUT/commands.tsv" | awk -F'\t' '$4 != "" {print $4 "  " $3}' > "$TMP/captured"
  ( cd "$OUT" && sha256sum --quiet -c "$TMP/captured" ) > "$TMP/changed" 2>&1 || left+=("evidence changed after it was written: $(head -c 160 "$TMP/changed" | tr '\n' ' ')")
  n="$n recorded processes, $(wc -l < "$TMP/captured") outputs unchanged since they were written"
  # no token of the test services may be in what a reviewer passes on
  if [ -s "$TMP/secrets" ] && grep -rlFf "$TMP/secrets" "$OUT" > "$TMP/leaks"; then left+=("a token is in the evidence: $(tr '\n' ' ' < "$TMP/leaks")"); fi
  if [ ${#left[@]} = 0 ]; then
    rm -rf "$TMP" "${DIRS[@]}"
    for d in "$TMP" "${DIRS[@]}"; do [ ! -e "$d" ] || left+=("directory $d"); done
  fi
  if [ ${#left[@]} = 0 ]; then record cleanup PASS "$n; every case had ended its own$served; no other process of the suite, no broker daemon; ports free; working directories removed; the same check found all 4 leftovers planted for it"
  else record cleanup FAIL "${left[*]}"; fi
}

case_binding
if [ "${DONE[binding]}" = FAIL ]; then
  # The programs under test are not started after this
  for r in "${REQUIRED[@]}"; do [ "$r" = binding ] || record "$r" MISSING "not run, because the binding case failed"; done
  rm -rf "$TMP"
else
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
fi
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
