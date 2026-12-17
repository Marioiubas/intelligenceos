#!/usr/bin/env bash
# Alpha 001 pilot, ComputeMesh part. One coordinator and two workers, each
# worker as its own OS user (cmw1, cmw2), all on THIS host. This exercises
# scheduling, leases, cancellation and recovery from a dead worker. It is not
# a two-machine deployment, and its results must not be reported as one.
#
# Needs $CMESH (computemesh pivot/services 0a8c35c), $LLAMA_SERVER, intelos,
# and results/selection.json from `run_pilot.sh select`.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
cd "$HERE"
INTELOS=${INTELOS:-intelos}
RES=$HERE/results/mesh
mkdir -p "$RES"
STATE=$(mktemp -d /tmp/alpha001-mesh.XXXXXX)
chmod 755 "$STATE"
log() { echo "[$(date -u +%FT%TZ)] $*" | tee -a "$RES/mesh.log"; }
fail=0
check() { if eval "$2"; then log "PASS  $1"; else log "FAIL  $1"; fail=1; fi; }
cleanup() {
  for p in $(cat "$STATE"/*.pid 2>/dev/null); do kill "$p" 2>/dev/null; done
  pkill -u cmw1 -f "cmesh worker" 2>/dev/null; pkill -u cmw2 -f "cmesh worker" 2>/dev/null
  wait 2>/dev/null
}
trap cleanup EXIT

SEL=$(python3 -c "import json;print(json.load(open('results/selection.json'))['selected'] or '')")
[ -n "$SEL" ] || { log "no selected candidate"; exit 1; }

# --- coordinator ---------------------------------------------------------
"$CMESH" coordinator --listen 127.0.0.1:7878 --state-dir "$STATE/coord" \
  --heartbeat-timeout 5 > "$STATE/coord.log" 2>&1 &
echo $! > "$STATE/coord.pid"
for _ in $(seq 30); do grep -q "admin token" "$STATE/coord.log" && break; sleep 0.5; done
FP=$(grep -o 'sha256:[0-9a-f]\{64\}' "$STATE/coord.log" | head -1)
WT=$(awk '/worker token:/ {print $3}' "$STATE/coord.log" | head -1)
AT=$(awk '/admin token:/ {print $3}' "$STATE/coord.log" | head -1)
[ -n "$FP" ] && [ -n "$WT" ] && [ -n "$AT" ] || { log "coordinator did not start"; cat "$STATE/coord.log"; exit 1; }
export CMESH_COORDINATOR=127.0.0.1:7878 CMESH_FINGERPRINT=$FP CMESH_ADMIN_TOKEN=$AT INTELOS_CMESH=$CMESH
log "coordinator up, fingerprint $FP (tokens not logged)"

# Weights the workers can read, so each shard checks the served model against the pin.
WROOT=$STATE/weights
mkdir -p "$WROOT/models"
cp "$(readlink -f models/qwen2.5-0.5b-instruct-q4_k_m.gguf)" "$WROOT/models/"
[ -f models/qwen05-lora-q8_0.gguf ] && cp "$(readlink -f models/qwen05-lora-q8_0.gguf)" "$WROOT/models/"
chmod -R a+rX "$WROOT"

start_worker() {  # user
  runuser -u "$1" -- env INTELOS_WEIGHTS_ROOT="$WROOT" "$CMESH" worker -c 127.0.0.1:7878 -f "$FP" -t "$WT" \
    --slots 1 --name "$1" --state-dir "/home/$1/.computemesh" > "$STATE/$1.log" 2>&1 &
  echo $! > "$STATE/$1.pid"
}
start_worker cmw1; start_worker cmw2
for _ in $(seq 40); do
  [ "$("$CMESH" status --json | python3 -c 'import json,sys;print(len(json.load(sys.stdin)["workers"]))')" = 2 ] && break
  sleep 0.5
done
"$CMESH" status --json > "$RES/status-start.json"
check "two workers joined" '[ "$(python3 -c "import json;print(len(json.load(open(\"$RES/status-start.json\"))[\"workers\"]))")" = 2 ]'

# --- serve the selected model, evaluate it across the two workers ----------
# shellcheck disable=SC1090
source <(sed -n '/^candidate_flags()/,/^}/p' run_pilot.sh)
# shellcheck disable=SC2046
set -- $(candidate_flags "$SEL"); PORT=$1 WEIGHTS=$2; shift 2
"$LLAMA_SERVER" -m "$WEIGHTS" --port "$PORT" --host 127.0.0.1 -a qwen05 -t 4 --parallel 2 -c 4096 --no-webui "$@" \
  > "$STATE/llama.log" 2>&1 &
echo $! > "$STATE/llama.pid"
for _ in $(seq 120); do curl -sf "http://127.0.0.1:$PORT/health" > /dev/null && break; sleep 1; done

log "sharded evaluation of $SEL: 4 shards over 2 workers"
"$INTELOS" eval --mesh --shards 4 --task logistics-extract --model "$SEL" -j 1 > "$RES/eval-mesh.txt" 2>&1
rc=$?
check "sharded evaluation passes (exit $rc)" '[ $rc = 0 ]'
"$INTELOS" log --kind model_evaluation --format json -n 1 > "$RES/eval-mesh-record.json"
MJOB=$(python3 -c "import json;print(json.load(open('$RES/eval-mesh-record.json'))[0]['detail']['execution']['computemesh']['job'])")
"$CMESH" job "$MJOB" --json > "$RES/eval-mesh-job.json"
check "both workers ran shards of job $MJOB" \
  '[ "$(python3 -c "import json;print(len({t[\"worker\"] for t in json.load(open(\"$RES/eval-mesh-job.json\"))[\"tasks\"]}))")" = 2 ]' 
python3 - "$RES/eval-mesh-record.json" <<'EOF' | tee -a "$RES/mesh.log"
import json, sys
r = json.load(open(sys.argv[1]))[0]
d = r["detail"]
shards = d.get("execution", {}).get("shards") or []
print("record", r["seq"], r["status"], "score", d["result"]["score"], "n", d["result"]["n"])
for s in shards:
    print("  shard", s.get("shard"), "ok", s.get("ok"), "host", s.get("host"), "items", s.get("items"),
          "weights", (s.get("weights_sha256") or "none")[:12])
EOF

# --- worker failure: kill one worker while its task runs -------------------
log "failure recovery: kill worker cmw2 mid-task"
JOB=$("$CMESH" submit --json -r 0:3 --attempts 3 --name recovery -- 'sleep 8; echo task {i} done on $(whoami)' \
  | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
sleep 3
pkill -KILL -u cmw2 -f "cmesh worker"
log "killed cmw2's worker (SIGKILL); waiting on job $JOB"
"$CMESH" wait "$JOB" --json > "$RES/recovery-wait.json"; rc=$?
"$CMESH" job "$JOB" --json --output > "$RES/recovery-job.json"
check "job $JOB succeeds after losing a worker (exit $rc)" '[ $rc = 0 ]'
python3 - "$RES/recovery-job.json" <<'EOF2' | tee -a "$RES/mesh.log"
import json, sys
j = json.load(open(sys.argv[1]))
for t in j["tasks"]:
    print("  task", t["index"], t["status"], "worker", t["worker"], "attempts", t["attempts"], "ms", t["duration_ms"])
EOF2
check "all 4 tasks succeeded, each after running for at least 8 s" \
  'python3 -c "import json,sys;t=json.load(open(\"$RES/recovery-job.json\"))[\"tasks\"];sys.exit(0 if len(t)==4 and all(x[\"status\"]==\"succeeded\" and x[\"duration_ms\"]>=8000 for x in t) else 1)"'
# The job JSON does not count a requeue after a lost worker in `attempts`, so
# the coordinator's own log line is the evidence (token lines are not copied).
grep -E "worker (joined|left)|requeued|task aborted" "$STATE/coord.log" | sed 's/\x1b\[[0-9;]*m//g' > "$RES/coordinator-events.log"
check "the coordinator requeued the killed worker's task" 'grep -qE "worker left .*requeued=[1-9]" "$RES/coordinator-events.log"'
start_worker cmw2

# --- cancellation ----------------------------------------------------------
log "cancellation: submit, cancel, wait"
JOB=$("$CMESH" submit --json -r 0:3 --name cancel-me -- sleep 120 | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
sleep 2
"$CMESH" cancel "$JOB" --json > "$RES/cancel.json"
"$CMESH" wait "$JOB" --json > "$RES/cancel-wait.json"; rc=$?
check "a cancelled job reports state cancelled" 'grep -q "\"state\":\"cancelled\"" "$RES/cancel-wait.json"'
check "waiting on a cancelled job exits nonzero (exit $rc)" '[ $rc != 0 ]'
"$INTELOS" mesh --subject alpha001-cancel -- wait "$JOB" > "$RES/cancel-intelos.txt" 2>&1; rc=$?
check "intelos records the cancelled job as not passing (exit $rc)" '[ $rc != 0 ]'

# --- duplicate submission --------------------------------------------------
log "duplicate submission with the same request id"
A=$("$CMESH" submit --json --request-id alpha001-dup -r 0:1 --name dup -- echo {i} | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
B=$("$CMESH" submit --json --request-id alpha001-dup -r 0:1 --name dup -- echo {i} | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
echo "first $A second $B" > "$RES/duplicate.txt"
check "a repeated request id returns the same job ($A = $B)" '[ "$A" = "$B" ]'

"$CMESH" status --json > "$RES/status-end.json"
grep -E "worker (joined|left)|requeued|task aborted" "$STATE/coord.log" | sed 's/\x1b\[[0-9;]*m//g' > "$RES/coordinator-events.log"
log "mesh part done (fail=$fail)"
exit $fail
