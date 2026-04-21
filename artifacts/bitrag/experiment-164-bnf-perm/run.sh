#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

cargo build --release

mkdir -p results
./target/release/experiment-164-bnf-perm > results/result.txt 2>&1
echo "OK: results/result.txt"
