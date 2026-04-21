#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$DIR"

if grep -RnE '\bf(32|64)\b' src/ >/dev/null; then
  echo "[guard] float (f32/f64) detected in src/ — abort" >&2
  grep -RnE '\bf(32|64)\b' src/ >&2 || true
  exit 3
fi

cargo build --release --quiet
mkdir -p results

BIN="./target/release/experiment-template"

"$BIN" doe     | tee results/doe.json
"$BIN" run     | tee results/run.json
"$BIN" observe | tee results/observe.json
