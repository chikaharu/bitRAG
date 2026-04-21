#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release 2>&1
mkdir -p results
./target/release/experiment-155-github-mixture > results/result.txt
echo "Done. Results saved to results/result.txt"
