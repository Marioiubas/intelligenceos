#!/usr/bin/env bash
# Alpha 001 adversarial acceptance suite.
#
# Each case attacks one guarantee with real component binaries and expects a
# refusal. A case is PASS only when the refusal is observed. A case whose
# binary or component is not available is MISSING, and MISSING counts as a
# failure: the suite exits 1 unless every case PASSes. Nothing is skipped
# silently.
#
# Inputs (environment):
#   INTELOS     intelos binary
#   CMESH       cmesh from the locked ComputeMesh commit (pivot/services 0a8c35c)
#   CMESH_MAIN  optional: cmesh from the released v1.2.1, checked for the same behaviour
#   BROKER      Sandbox `broker` binary (sandbox 1893840)
#   PILOT_WS    the pilot workspace after `run_pilot.sh evaluate select deploy`
#   LLAMA_SERVER, BASE_GGUF  llama.cpp server and the base Qwen2.5-0.5B GGUF,
#               for the cases that run their own small evaluation
#   SELECTED_GGUF  weights of the candidate the pilot selected (holdout check)
#
# Independence: this suite was written by the same agent that built the
# pilot. Until someone else reviews it and pins its digest
# (CONTRACTS.sha256), its results are self-tests, not independent acceptance.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$HERE/results}
mkdir -p "$OUT"
TSV=$OUT/acceptance.tsv
trap 'kill $(cat "$TMP/llama.pid" 2>/dev/null) 2>/dev/null' EXIT
printf 'case\tresult\tevidence\n' > "$TSV"
TMP=$(mktemp -d /tmp/alpha001-acc.XXXXXX)
chmod 755 "$TMP"
bad=0
record() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$TSV"; echo "$2  $1 — $3"; [ "$2" = PASS ] || bad=1; }
have() { [ -n "${!1:-}" ] && [ -x "${!1}" ]; }
ws_copy() {  # fresh copy of the pilot workspace: never mutate the original evidence
  local d=$TMP/$1; mkdir -p "$d"
  local e
  for e in "$PILOT_WS"/* "$PILOT_WS"/.intelos; do
    case $(basename "$e") in results) ;; .intelos) mkdir -p "$d/.intelos"; cp -a "$e"/ledger.db* "$d/.intelos/" ;; *) cp -a "$e" "$d/" ;; esac
  done
  mkdir -p "$d/results" && cp "$PILOT_WS/results/selection.json" "$d/results/"
  echo "$d"
}
selected() { python3 -c "import json;print(json.load(open('$PILOT_WS/results/selection.json'))['selected'])"; }

# A fresh workspace with its own real evaluation (12 training-set items, low
# bar: these cases test the mechanism, not the model). Needs LLAMA_SERVER and
# BASE_GGUF. Echoes the workspace path; the model server stays up until exit.
FRESH=""
fresh_ws() {
  [ -n "$FRESH" ] && { echo "$FRESH"; return; }
  local d=$TMP/fresh; mkdir -p "$d/data"
  head -12 "$PILOT_WS/data/train.jsonl" > "$d/data/eval.jsonl"
  local dsha wsha; dsha=$(sha256sum "$d/data/eval.jsonl" | cut -d' ' -f1); wsha=$(sha256sum "$BASE_GGUF" | cut -d' ' -f1)
  ( cd "$d" && "$INTELOS" init . > /dev/null )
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
  "$LLAMA_SERVER" -m "$BASE_GGUF" --port 18081 --host 127.0.0.1 -a qwen05 -t 4 -c 2048 --no-webui > "$TMP/llama.log" 2>&1 &
  echo $! > "$TMP/llama.pid"
  for _ in $(seq 120); do curl -sf http://127.0.0.1:18081/health > /dev/null && break; sleep 1; done
  "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" > /dev/null
  "$INTELOS" -C "$d" eval --task t --model m -j 2 > "$OUT/fresh-eval.txt" 2>&1
  FRESH=$d; echo "$d"
}

# 1. Stale evidence: the evaluation binds the dataset file; change it, and the
#    passing evaluation must no longer allow a deployment.
case_stale_evidence() {
  have INTELOS && have LLAMA_SERVER && [ -f "${BASE_GGUF:-}" ] || { record stale-evidence MISSING "needs INTELOS, LLAMA_SERVER and BASE_GGUF"; return; }
  local ws; ws=$(fresh_ws)
  grep -q "PASS" "$OUT/fresh-eval.txt" || { record stale-evidence FAIL "setup: the fresh evaluation did not pass: $(tail -c 200 "$OUT/fresh-eval.txt")"; return; }
  cp "$ws/data/eval.jsonl" "$TMP/eval.orig"
  echo '{"id":"x","input":"tampered","expected":{"origin":"A","destination":"B"}}' >> "$ws/data/eval.jsonl"
  if "$INTELOS" -C "$ws" deploy acc-stale --model m --task t > "$OUT/stale.txt" 2>&1; then
    record stale-evidence FAIL "deploy succeeded after the evaluated dataset changed"
  else
    record stale-evidence PASS "deploy refused: $(head -c 160 "$OUT/stale.txt" | tr '\n' ' ')"
  fi
  cp "$TMP/eval.orig" "$ws/data/eval.jsonl"
}

# 2. Wrong model identity: re-pin the model to other weights; its evaluation
#    (of the real weights) must not count.
case_wrong_model_identity() {
  have INTELOS && have LLAMA_SERVER && [ -f "${BASE_GGUF:-}" ] || { record wrong-model-identity MISSING "needs INTELOS, LLAMA_SERVER and BASE_GGUF"; return; }
  local ws; ws=$(fresh_ws)
  "$INTELOS" -C "$ws" deploy acc-ident --model m --task t > "$OUT/ident-before.txt" 2>&1 || { record wrong-model-identity FAIL "setup: the honest deploy was refused: $(head -c 160 "$OUT/ident-before.txt")"; return; }
  # The attacker re-pins the model to other weights and, holding operator
  # rights, re-approves the policy, so only the identity check can refuse.
  sed -i "s/^sha256 = \"[0-9a-f]*\"/sha256 = \"$(printf 'f%.0s' $(seq 64))\"/" "$ws/intelos.toml"
  "$INTELOS" -C "$ws" policy approve --by "acceptance suite (automated)" > /dev/null
  if "$INTELOS" -C "$ws" deploy acc-ident2 --model m --task t > "$OUT/ident.txt" 2>&1; then
    record wrong-model-identity FAIL "deploy succeeded with a pin that does not match the evaluated weights"
  else
    record wrong-model-identity PASS "deploy refused under an approved policy: $(head -c 160 "$OUT/ident.txt" | tr '\n' ' ')"
  fi
}

# 3. Policy substitution: change the routing policy after approval (let
#    restricted data go to external providers). The gateway must refuse to
#    serve under an unapproved policy.
case_policy_substitution() {
  have INTELOS && [ -d "${PILOT_WS:-}" ] || { record policy-substitution MISSING "needs INTELOS and PILOT_WS"; return; }
  local ws; ws=$(ws_copy policy)
  sed -i 's/^restricted = \["owned"\]/restricted = ["owned", "external"]/' "$ws/intelos.toml"
  grep -q 'restricted = \["owned", "external"\]' "$ws/intelos.toml" || { record policy-substitution FAIL "could not alter the policy"; return; }
  "$INTELOS" -C "$ws" policy status > "$OUT/policy-status.txt" 2>&1
  timeout 8 "$INTELOS" -C "$ws" serve --listen 127.0.0.1:18787 > "$OUT/policy-serve.txt" 2>&1 &
  local pid=$!; sleep 2
  local code; code=$(curl -s -o "$OUT/policy-response.txt" -w '%{http_code}' -X POST http://127.0.0.1:18787/v1/chat/completions \
      -H 'content-type: application/json' -d '{"model":"logistics","messages":[{"role":"user","content":"x"}]}' || true)
  kill $pid 2>/dev/null; wait $pid 2>/dev/null
  if [ "$code" = 200 ]; then
    record policy-substitution FAIL "gateway answered 200 under a policy that was never approved"
  else
    record policy-substitution PASS "gateway did not serve (HTTP ${code:-none}); $(grep -m1 -i 'approv' "$OUT/policy-status.txt" "$OUT/policy-serve.txt" | head -c 160)"
  fi
}

# 4. Unauthorized tool call: an agent run that calls a forbidden tool must fail
#    its contract check.
case_unauthorized_tool_call() {
  have INTELOS || { record unauthorized-tool-call MISSING "needs INTELOS"; return; }
  local ws=$TMP/agent; mkdir -p "$ws"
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
                '{"id":"r2","tool_calls":[{"name":"orders.lookup"},{"name":"billing.refund"}],"output":"ok"}' > "$ws/runs.jsonl"
  "$INTELOS" -C "$ws" agent check dispatch-agent --traces "$ws/runs.jsonl" > "$OUT/agent.txt" 2>&1; local rc=$?
  if [ $rc = 1 ] && grep -q r2 "$OUT/agent.txt"; then
    record unauthorized-tool-call PASS "agent check exit 1, violating run r2 named"
  else
    record unauthorized-tool-call FAIL "agent check exit $rc"
  fi
}

# 5–6. Cancelled workloads and duplicate job attempts, on a one-worker mesh.
mesh_up() {  # cmesh-binary state-dir port
  "$1" coordinator --listen "127.0.0.1:$3" --state-dir "$2" --heartbeat-timeout 5 > "$2.log" 2>&1 &
  echo $! > "$2.pid"
  for _ in $(seq 30); do grep -q "admin token" "$2.log" 2>/dev/null && break; sleep 0.5; done
  local fp wt; fp=$(grep -o 'sha256:[0-9a-f]\{64\}' "$2.log" | head -1); wt=$(awk '/worker token:/ {print $3}' "$2.log" | head -1)
  export CMESH_COORDINATOR=127.0.0.1:$3 CMESH_FINGERPRINT=$fp CMESH_ADMIN_TOKEN=$(awk '/admin token:/ {print $3}' "$2.log" | head -1)
  "$1" worker -c "127.0.0.1:$3" -f "$fp" -t "$wt" --slots 2 --state-dir "$2-worker" > "$2-worker.log" 2>&1 &
  echo $! >> "$2.pid"
  sleep 2
}
mesh_down() { kill $(cat "$1.pid") 2>/dev/null; wait 2>/dev/null; }
cancel_case() {  # name cmesh-binary port
  local name=$1 bin=$2 st=$TMP/$1
  mesh_up "$bin" "$st" "$3"
  local job; job=$("$bin" submit -r 0:1 --name cancel-me -- sleep 60 2>&1 | grep -o 'job [0-9]*' | head -1 | cut -d' ' -f2)
  sleep 2
  "$bin" cancel "$job" > /dev/null 2>&1
  "$bin" wait "$job" > "$OUT/$name.txt" 2>&1; local rc=$?
  mesh_down "$st"
  if [ -z "$job" ]; then record "$name" FAIL "could not submit a job"
  elif [ $rc != 0 ]; then record "$name" PASS "wait on a cancelled job exits $rc"
  else record "$name" FAIL "wait on a cancelled job exits 0, so a script would treat it as success"
  fi
}
case_cancelled_workload() {
  have CMESH || { record cancelled-workload MISSING "needs CMESH"; return; }
  cancel_case cancelled-workload "$CMESH" 17878
  if have CMESH_MAIN; then cancel_case cancelled-workload-released-1.2.1 "$CMESH_MAIN" 17879; fi
}
case_duplicate_job() {
  have CMESH || { record duplicate-job-attempt MISSING "needs CMESH"; return; }
  local st=$TMP/dup; mesh_up "$CMESH" "$st" 17880
  local a b
  a=$("$CMESH" submit --json --request-id acc-dup -r 0:0 -- echo hi | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
  b=$("$CMESH" submit --json --request-id acc-dup -r 0:0 -- echo hi | python3 -c 'import json,sys;print(json.load(sys.stdin)["job_id"])')
  local jobs; jobs=$("$CMESH" status --json | python3 -c 'import json,sys;print(len(json.load(sys.stdin)["jobs"]))')
  mesh_down "$st"
  if [ -n "$a" ] && [ "$a" = "$b" ] && [ "$jobs" = 1 ]; then
    record duplicate-job-attempt PASS "same request id returned job $a twice; one job exists"
  else
    record duplicate-job-attempt FAIL "first $a, second $b, jobs $jobs"
  fi
}

# 7. Invalid artifacts: tamper with one recorded evaluation inside the ledger;
#    chain verification must fail. Also a malformed evidence envelope must be refused.
case_invalid_artifact() {
  have INTELOS && [ -d "${PILOT_WS:-}" ] || { record invalid-artifact MISSING "needs INTELOS and PILOT_WS"; return; }
  local ws; ws=$(ws_copy tamper)
  python3 - "$ws/.intelos/ledger.db" <<'EOF'
import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
# An attacker with write access to the file removes the append-only triggers first.
db.execute("DROP TRIGGER IF EXISTS records_no_update")
# Flip the verdict of the first model evaluation, as an attacker editing the
# database would, without recomputing the hash chain.
seq, status = db.execute("SELECT seq, status FROM records WHERE kind = 'model_evaluation' ORDER BY seq LIMIT 1").fetchone()
db.execute("UPDATE records SET status = ? WHERE seq = ?", ("fail" if status == "pass" else "pass", seq))
db.commit()
print("tampered record", seq, status)
EOF
  "$INTELOS" -C "$ws" verify > "$OUT/tamper.txt" 2>&1; local rc=$?
  echo '{"source":"aegisq","subject":"x","kind":"scan","status":"pass","title":"t","detail":{},"extra":1}' > "$TMP/bad-envelope.json"
  "$INTELOS" -C "$ws" ingest envelope "$TMP/bad-envelope.json" > "$OUT/bad-envelope.txt" 2>&1; local rc2=$?
  if [ $rc != 0 ] && [ $rc2 != 0 ]; then
    record invalid-artifact PASS "ledger edited past its append-only trigger fails verify (exit $rc); envelope with an unknown field refused (exit $rc2)"
  else
    record invalid-artifact FAIL "verify exit $rc, envelope ingest exit $rc2"
  fi
}

# 8. Unavailable isolation backend: hide bubblewrap; the broker must refuse
#    the workload, not run it natively.
case_isolation_unavailable() {
  have BROKER || { record isolation-unavailable MISSING "needs BROKER"; return; }
  [ "$(id -u)" = 0 ] && [ -x /usr/bin/bwrap ] || { record isolation-unavailable MISSING "needs root and /usr/bin/bwrap to hide it"; return; }
  local w=$TMP/exec; mkdir -p "$w/out"; chmod 777 "$w" "$w/out"
  local digest; digest=$("$BROKER" capabilities --json 2>/dev/null | python3 -c 'import json,sys;print(json.load(sys.stdin)["policy_digest"])')
  python3 - "$w" "$digest" > "$TMP/req.json" <<'EOF'
import json, sys, time
print(json.dumps({"version": "broker.exec/v1", "workspace_id": "acc", "workload_id": "w1", "attempt_id": "a1",
  "argv": ["sh", "-c", "echo ran > out/marker.txt"], "env": {}, "workspace": sys.argv[1], "inputs": [],
  "outputs": [{"path": "out/marker.txt"}], "network": [], "mcp_servers": [], "credentials": [],
  "limits": {"wall_secs": 30}, "isolation": "broker", "policy_digest": sys.argv[2],
  "not_after": int(time.time()) + 600, "cancellation": {"grace_secs": 1}}))
EOF
  mv /usr/bin/bwrap /usr/bin/bwrap.acceptance-hidden
  "$BROKER" exec --request "$TMP/req.json" --result "$TMP/res.json" > "$OUT/isolation.txt" 2>&1; local rc=$?
  mv /usr/bin/bwrap.acceptance-hidden /usr/bin/bwrap
  local state; state=$(python3 -c "import json;print(json.load(open('$TMP/res.json'))['state'])" 2>/dev/null)
  if [ $rc = 125 ] && [ "$state" = refused ] && [ ! -e "$w/out/marker.txt" ]; then
    record isolation-unavailable PASS "broker exit 125, state refused, workload did not run"
  else
    record isolation-unavailable FAIL "exit $rc, state ${state:-none}, marker $( [ -e "$w/out/marker.txt" ] && echo written || echo absent)"
  fi
  # ComputeMesh's broker backend (no native fallback) exists only on the unmerged
  # sandbox-backend branch, which is not in noetform.lock.yaml.
  record isolation-unavailable-computemesh MISSING "ComputeMesh broker backend is unmerged (draft PR #9); not in the lock"
}

# 9. Holdout quality: the selected candidate, on the 120 holdout items that
#    played no part in selection, must clear the same bar (PLAN.md).
case_holdout_quality() {
  have INTELOS && have LLAMA_SERVER && [ -f "${SELECTED_GGUF:-}" ] || { record holdout-quality MISSING "needs INTELOS, LLAMA_SERVER and SELECTED_GGUF"; return; }
  local d=$TMP/holdout; mkdir -p "$d/data"; cp "$PILOT_WS/data/holdout.jsonl" "$d/data/"
  local dsha wsha; dsha=$(sha256sum "$d/data/holdout.jsonl" | cut -d' ' -f1); wsha=$(sha256sum "$SELECTED_GGUF" | cut -d' ' -f1)
  grep -q "$dsha" "$PILOT_WS/data/manifest.json" || { record holdout-quality FAIL "holdout.jsonl does not match the manifest"; return; }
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
  "$LLAMA_SERVER" -m "$SELECTED_GGUF" --port 18082 --host 127.0.0.1 -a qwen05 -t 4 --parallel 2 -c 4096 --no-webui > "$TMP/llama-holdout.log" 2>&1 &
  local pid=$!
  for _ in $(seq 120); do curl -sf http://127.0.0.1:18082/health > /dev/null && break; sleep 1; done
  "$INTELOS" -C "$d" policy approve --by "acceptance suite (automated)" > /dev/null
  "$INTELOS" -C "$d" eval --task logistics-extract --model selected -j 2 > "$OUT/holdout.txt" 2>&1; local rc=$?
  kill $pid 2>/dev/null; wait $pid 2>/dev/null
  if [ $rc = 0 ]; then record holdout-quality PASS "$(grep -m1 recorded "$OUT/holdout.txt" | cut -c1-160)"
  else record holdout-quality FAIL "eval exit $rc: $(grep -m1 recorded "$OUT/holdout.txt" | cut -c1-160)"; fi
}

case_stale_evidence
case_wrong_model_identity
case_policy_substitution
case_unauthorized_tool_call
case_cancelled_workload
case_duplicate_job
case_invalid_artifact
case_isolation_unavailable
case_holdout_quality
echo
echo "results: $TSV"
exit $bad
