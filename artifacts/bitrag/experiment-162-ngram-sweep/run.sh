#!/usr/bin/env bash
  set -euo pipefail
  cd "$(dirname "$0")"
  SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
  source "$SCHEDULER_DIR/env.sh"
  echo "[run.sh] cargo build --release"
  cargo build --release 2>&1 | tail -5
  mkdir -p results
  echo "[run.sh] exec ./target/release/experiment-162-ngram-sweep"
  exec ./target/release/experiment-162-ngram-sweep > results/result.txt 2>&1
  