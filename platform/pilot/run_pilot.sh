#!/usr/bin/env bash
# Alpha 001 pilot runner. See PLAN.md for what is measured and the pass bar.
#
#   run_pilot.sh identity     check weights, template and dataset digests
#   run_pilot.sh evaluate     serve each candidate in turn and evaluate it
#   run_pilot.sh select       apply the pre-registered selection rule
#   run_pilot.sh deploy       deploy the selected candidate, try to deploy the
#                             failing one (must be refused), serve and query
#   run_pilot.sh mesh         two ComputeMesh workers: sharded evaluation,
#                             cancellation, worker-failure recovery
#   run_pilot.sh rollback     redeploy, roll back, check the alias
#   run_pilot.sh evidence     verify the ledger chain and export it
#
# Needs: intelos (on PATH or $INTELOS), $LLAMA_SERVER, $CMESH, and for `mesh`
# two OS users (cmw1, cmw2) for the workers. Every command's output goes to
# results/; nothing is edited by hand afterwards.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
cd "$HERE"
INTELOS=${INTELOS:-intelos}
RES=$HERE/results
mkdir -p "$RES"
TASK=logistics-extract
HOST_USD_PER_HOUR=0.20   # PLAN.md: assumption, for comparing candidates only

log() { echo "[$(date -u +%FT%TZ)] $*" | tee -a "$RES/pilot.log"; }
die() { log "FAILED: $*"; exit 1; }
sha() { sha256sum "$1" | cut -d' ' -f1; }

# name port weights extra-flags...
serve() {
  local name=$1 port=$2 weights=$3; shift 3
  "$LLAMA_SERVER" -m "$weights" --port "$port" --host 127.0.0.1 -a qwen05 \
    -t 4 --parallel 2 -c 4096 --no-webui "$@" > "$RES/server-$name.log" 2>&1 &
  echo $! > "$RES/server-$name.pid"
  for _ in $(seq 1 120); do
    curl -sf "http://127.0.0.1:$port/health" > /dev/null && return 0
    sleep 1
  done
  die "llama-server for $name did not become healthy"
}
stop() {
  local pid; pid=$(cat "$RES/server-$1.pid" 2>/dev/null) || return 0
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; rm -f "$RES/server-$1.pid"
}
peak_rss_kib() { awk '/VmHWM/ {print $2}' "/proc/$(cat "$RES/server-$1.pid")/status"; }

candidate_flags() {
  case $1 in
    qwen05-base)     echo "8081 models/qwen2.5-0.5b-instruct-q4_k_m.gguf" ;;
    qwen05-prompted) echo "8082 models/qwen2.5-0.5b-instruct-q4_k_m.gguf --jinja --chat-template-file prompted.jinja" ;;
    qwen05-lora)     echo "8083 models/qwen05-lora-q8_0.gguf" ;;
    qwen05-broken)   echo "8084 models/qwen2.5-0.5b-instruct-q4_k_m.gguf -n 8" ;;
    qwen05-lora-v2)  echo "8086 models/qwen05-lora-v2-q8_0.gguf" ;;
    qwen05-broken-v2) echo "8085 models/qwen2.5-0.5b-instruct-q4_k_m.gguf --jinja --chat-template-file broken.jinja" ;;
  esac
}
CANDIDATES=${CANDIDATES:-"qwen05-base qwen05-prompted qwen05-lora qwen05-broken qwen05-broken-v2"}

identity() {
  log "identity: models --hash"
  "$INTELOS" models --hash | tee "$RES/identity-models.txt"
  grep -q "differ\|mismatch\|does not match" "$RES/identity-models.txt" && die "a weights digest does not match its pin"
  local t; t=$(sha prompted.jinja)
  [ "$t" = 0e2f7ab5fe2768577d4ad50797c42546823bdb9569f99840e9a2440e7a01a70d ] || die "prompted.jinja digest $t is not the pinned one"
  python3 - <<'EOF' || die "dataset digests do not match data/manifest.json"
import hashlib, json
m = json.load(open("data/manifest.json"))
for f, info in m["files"].items():
    h = hashlib.sha256(open("data/" + f, "rb").read()).hexdigest()
    assert h == info["sha256"], (f, h)
    print(f, h)
EOF
  log "identity: ok"
}

evaluate() {
  [ -f "$RES/candidates.tsv" ] || printf 'model\teval_exit\twall_s\tpeak_rss_kib\tweights_sha256\n' > "$RES/candidates.tsv"
  for m in $CANDIDATES; do
    # shellcheck disable=SC2046
    set -- $(candidate_flags "$m")
    local port=$1 weights=$2; shift 2
    [ -f "$weights" ] || { log "evaluate: $m has no weights ($weights); skipped"; continue; }
    log "evaluate: serving $m on :$port ($*)"
    serve "$m" "$port" "$weights" "$@"
    local t0 t1 rc
    t0=$(date +%s.%N)
    "$INTELOS" eval --task "$TASK" --model "$m" -j 2 > "$RES/eval-$m.txt" 2>&1; rc=$?
    t1=$(date +%s.%N)
    local rss; rss=$(peak_rss_kib "$m")
    stop "$m"
    printf '%s\t%s\t%.1f\t%s\t%s\n' "$m" "$rc" "$(echo "$t1 - $t0" | bc)" "$rss" "$(sha "$weights")" >> "$RES/candidates.tsv"
    log "evaluate: $m exit $rc"; tail -4 "$RES/eval-$m.txt" | tee -a "$RES/pilot.log"
  done
  "$INTELOS" log --kind model_evaluation --format json -n 50 > "$RES/evaluations.json"
}

select_candidate() {
  HOST_USD_PER_HOUR=$HOST_USD_PER_HOUR python3 - "$RES" <<'EOF' | tee "$RES/selection.txt"
import csv, json, os, sys
res = sys.argv[1]
rate = float(os.environ["HOST_USD_PER_HOUR"])
rows = {r["model"]: r for r in csv.DictReader(open(f"{res}/candidates.tsv"), delimiter="\t")}
evals = {}
for rec in json.load(open(f"{res}/evaluations.json")):
    m = (rec["detail"].get("model") or {}).get("name")
    if m in rows and m not in evals:          # newest first: keep the latest
        evals[m] = rec
out = []
for m, r in rows.items():
    e = evals.get(m)
    d = e["detail"] if e else {}
    r_ = d.get("result") or {}
    n, k = r_.get("n"), r_.get("successes")
    lo = (r_.get("ci") or {}).get("low")
    p50 = (d.get("cost") or {}).get("p50_latency_ms")
    rss_mib = int(r["peak_rss_kib"]) / 1024
    wall = float(r["wall_s"])
    reasons = []
    if not e or e["status"] != "pass":
        reasons.append(f"evaluation {e['status'] if e else 'missing'} (lower bound {lo} vs 0.80, n={n})")
    if p50 is None or p50 > 4000:
        reasons.append(f"median latency {p50} ms > 4000 ms")
    if rss_mib > 2048:
        reasons.append(f"peak RSS {rss_mib:.0f} MiB > 2048 MiB")
    cost = (wall * rate / 3600) / k if k else None
    out.append({"model": m, "eligible": not reasons, "reasons": reasons, "n": n, "correct": k,
                "accuracy": (k / n) if n else None, "wilson_lo": lo, "p50_ms": p50,
                "eval_wall_s": wall, "peak_rss_mib": round(rss_mib, 1),
                "usd_per_correct": cost, "record_seq": e["seq"] if e else None,
                "weights_sha256": r["weights_sha256"]})
elig = sorted((o for o in out if o["eligible"]), key=lambda o: o["usd_per_correct"])
sel = elig[0]["model"] if elig else None
json.dump({"rule": "lowest usd_per_correct among eligible (PLAN.md)", "host_usd_per_hour": rate,
           "candidates": out, "selected": sel}, open(f"{res}/selection.json", "w"), indent=1)
for o in out:
    c = f"${o['usd_per_correct']:.7f}" if o["usd_per_correct"] else "-"
    print(f"{o['model']:16} {'ELIGIBLE' if o['eligible'] else 'rejected':9} acc={o['accuracy']} lo={o['wilson_lo']} "
          f"p50={o['p50_ms']}ms rss={o['peak_rss_mib']}MiB cost/correct={c} {'; '.join(o['reasons'])}")
print("selected:", sel)
EOF
}
selected() { python3 -c "import json;print(json.load(open('$RES/selection.json'))['selected'] or '')"; }

deploy() {
  local sel; sel=$(selected)
  [ -n "$sel" ] || die "no candidate was selected; nothing to deploy"
  log "deploy: refusing the failing controls"
  for b in qwen05-broken qwen05-broken-v2; do
    if "$INTELOS" deploy logistics --model "$b" --task "$TASK" > "$RES/deploy-$b.txt" 2>&1; then
      die "$b was deployed; the gate must refuse it"
    fi
    tee -a "$RES/pilot.log" < "$RES/deploy-$b.txt"
  done
  log "deploy: $sel"
  "$INTELOS" deploy logistics --model "$sel" --task "$TASK" 2>&1 | tee "$RES/deploy.txt" || die "deploying $sel failed"
  "$INTELOS" route --task "$TASK" --class restricted 2>&1 | tee "$RES/route.txt"
  # shellcheck disable=SC2046
  set -- $(candidate_flags "$sel"); local port=$1 weights=$2; shift 2
  serve "$sel" "$port" "$weights" "$@"
  "$INTELOS" serve --listen 127.0.0.1:8787 > "$RES/gateway.log" 2>&1 & local gw=$!
  sleep 2
  log "deploy: three holdout requests through the gateway (alias logistics)"
  head -3 data/holdout.jsonl | while read -r line; do
    python3 - "$line" <<'EOF' | tee -a "$RES/gateway-requests.txt"
import json, sys, urllib.request
item = json.loads(sys.argv[1])
body = {"model": "logistics", "messages": [{"role": "user", "content": item["input"]}],
        "intelos": {"task": "logistics-extract", "data_class": "restricted"}}
req = urllib.request.Request("http://127.0.0.1:8787/v1/chat/completions", json.dumps(body).encode(),
                             {"Content-Type": "application/json"})
try:
    r = json.load(urllib.request.urlopen(req, timeout=120))
    print(json.dumps({"id": item["id"], "served_by": r.get("model"),
                      "answer": r["choices"][0]["message"]["content"], "expected": item["expected"]}))
except urllib.error.HTTPError as e:
    print(json.dumps({"id": item["id"], "http_error": e.code, "body": e.read().decode()[:300]}))
EOF
  done
  kill $gw; stop "$sel"
  "$INTELOS" deployments 2>&1 | tee "$RES/deployments.txt"
}

rollback() {
  # qwen05-lora-v2 (a second personalized version, trained after selection)
  # passes the bar but is worse than the deployed qwen05-lora.
  local sel; sel=$(selected)
  log "rollback: promote must refuse a candidate that is not significantly better"
  if "$INTELOS" promote logistics --candidate qwen05-lora-v2 --task "$TASK" > "$RES/promote-v2.txt" 2>&1; then
    log "rollback: promote accepted qwen05-lora-v2 (unexpected)"; cat "$RES/promote-v2.txt"; return 1
  fi
  tee -a "$RES/pilot.log" < "$RES/promote-v2.txt"
  log "rollback: deploy qwen05-lora-v2 directly (it passes the bar), then roll back"
  "$INTELOS" deploy logistics --model qwen05-lora-v2 --task "$TASK" 2>&1 | tee "$RES/deploy-v2.txt" || die "deploying qwen05-lora-v2 failed"
  "$INTELOS" deployments 2>&1 | tee "$RES/deployments-v2.txt"
  "$INTELOS" rollback logistics 2>&1 | tee "$RES/rollback.txt" || die "rollback failed"
  "$INTELOS" deployments 2>&1 | tee "$RES/deployments-after-rollback.txt"
  grep -q "logistics .*→ $sel " "$RES/deployments-after-rollback.txt" || die "after rollback the alias does not point at $sel"
  log "rollback: alias logistics → $sel again"
}

evidence() {
  "$INTELOS" verify 2>&1 | tee "$RES/verify.txt" || die "ledger chain does not verify"
  "$INTELOS" log --format json -n 1000 > "$RES/ledger.json"
  "$INTELOS" status 2>&1 | tee "$RES/status.txt"
}

case ${1:-} in
  identity) identity ;;
  evaluate) evaluate ;;
  select) select_candidate ;;
  deploy) deploy ;;
  mesh) "$HERE/mesh.sh" ;;
  rollback) rollback ;;
  evidence) evidence ;;
  all) identity && evaluate && select_candidate && deploy && "$HERE/mesh.sh" && rollback && evidence ;;
  *) sed -n 2,16p "$0"; exit 2 ;;
esac
