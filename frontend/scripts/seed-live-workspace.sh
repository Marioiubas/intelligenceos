#!/usr/bin/env bash
# Create a local Intelligence OS workspace for the Studio's live mode.
#
#   scripts/seed-live-workspace.sh <dir> [--codeproof <report.json|project>] \
#       [--neuralsurgeon <run dir>] [--envelope <aegisq envelope.json>]
#
# Copies examples/order-extraction (synthetic data), approves its policy and
# ingests any engine output you point it at. It never downloads anything or
# contacts a model. Then start the Studio with:
#
#   INTELOS_BIN=$(command -v intelos) INTELOS_WORKSPACE=<dir> pnpm --dir apps/studio dev
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
intelos="${INTELOS_BIN:-$(command -v intelos || echo "$repo/target/release/intelos")}"
[ -x "$intelos" ] || { echo "intelos not found: build it (cargo build --release) or set INTELOS_BIN" >&2; exit 1; }

dir="${1:?usage: seed-live-workspace.sh <dir> [--codeproof P] [--neuralsurgeon P] [--envelope P]}"
shift
if [ -e "$dir/.intelos" ]; then echo "$dir already has a workspace; refusing to overwrite it" >&2; exit 1; fi

mkdir -p "$dir"
cp "$repo/examples/order-extraction/intelos.toml" "$repo/examples/order-extraction/orders.jsonl" "$dir/"
"$intelos" init "$dir" >/dev/null
"$intelos" policy approve -C "$dir" --by "studio demo" --note "seeded for Studio live mode" >/dev/null

while [ $# -gt 0 ]; do
  case "$1" in
    --codeproof) "$intelos" ingest -C "$dir" codeproof "$2"; shift 2 ;;
    --neuralsurgeon) "$intelos" ingest -C "$dir" neuralsurgeon "$2"; shift 2 ;;
    --envelope) "$intelos" ingest -C "$dir" envelope "$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

"$intelos" status -C "$dir"
echo
echo "Workspace ready: $dir"
