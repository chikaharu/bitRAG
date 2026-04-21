#!/bin/bash
set -euo pipefail
cd /home/runner/workspace/artifacts/bitrag/experiment-161-github-mixture

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

mkdir -p results
cargo build --release && ./target/release/experiment-161-github-mixture > results/result.txt 2>&1
