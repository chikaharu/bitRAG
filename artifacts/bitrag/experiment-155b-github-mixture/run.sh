#!/usr/bin/env bash
  # E155B-GITHUB-MIXTURE 実行スクリプト (統一テンプレ: scheduler env source + cargo build + results 出力)
  set -euo pipefail
  cd "$(dirname "$0")"

  SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
  # shellcheck source=../scheduler/env.sh
  source "$SCHEDULER_DIR/env.sh"

  echo "[run.sh] cargo build --release"
  cargo build --release 2>&1 | tail -5

  mkdir -p results
  echo "[run.sh] exec ./target/release/experiment-155b-github-mixture"
  exec ./target/release/experiment-155b-github-mixture > results/result.txt 2>&1
  