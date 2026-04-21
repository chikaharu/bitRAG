#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

# ------------------------------------------------------------
# ビルド (浮動小数演算混入が無いことを source 側で確認)
# ------------------------------------------------------------
# 行頭コメント (//) は除外して検出する
if grep -vE '^\s*//' src/main.rs | grep -nE '\bf32\b|\bf64\b|as f32|as f64'; then
  echo "FAIL: float type detected in src/main.rs (non-comment line)" >&2
  exit 2
fi

cargo build --release

# ------------------------------------------------------------
# 実行
# ------------------------------------------------------------
mkdir -p results
./target/release/experiment-163a-int-power-iter > results/result.txt 2>&1
echo "OK: results/result.txt"
