#!/usr/bin/env bash
# Builds the program `intelos` of one commit, and the library that watches it: build.sh COMMIT FOLDER
# COMMIT is one of the two that known.json has. FOLDER must not exist. Nothing in the checkout is changed.
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: build.sh COMMIT FOLDER" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
commit=$(git -C "$here" rev-parse --verify "$1^{commit}")
grep -q "^ \"$commit\": {" "$here/known.json" || { echo "known.json knows nothing about $commit" >&2; exit 2; }
[ ! -e "$2" ] || { echo "$2 is there already" >&2; exit 2; }
mkdir -p "$2/source" "$2/bin"
build=$(cd "$2" && pwd)

# From the top: in a subfolder git would archive only that subfolder.
git -C "$(git -C "$here" rev-parse --show-toplevel)" archive --format=tar "$commit" | tar -x -C "$build/source"
# The last commit that changed this folder, or zeros if it has changes that are in no commit.
harness=$(git -C "$here" log -1 --format=%H -- "$here")
if [ -z "$harness" ] || [ -n "$(git -C "$here" status --porcelain -- "$here")" ]; then
  echo "note: the harness has changes that are in no commit" >&2
  harness=0000000000000000000000000000000000000000000000000000000000000000
fi
printf '{"intelligenceos": "%s", "harness": "%s"}\n' "$commit" "$harness" > "$build/build.json"

mkdir "$build/simulations"
for name in prevote-lossy power-later-torn; do
  cp "$build/source/contracts/chronos/simulation-evidence/1/fixtures/valid/$name-scenario-envelope.json" "$build/simulations/$name.json"
done
gcc -O2 -fPIC -shared -Wall -Wextra -Werror -o "$build/points.so" "$here/points.c" -ldl
cargo build --release --locked --bin intelos --manifest-path "$build/source/Cargo.toml" --target-dir "$build/target"
mv "$build/target/release/intelos" "$build/bin/intelos"
echo "$build/bin/intelos"
