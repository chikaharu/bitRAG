#!/bin/bash
set -euo pipefail
cd /home/runner/workspace/artifacts/bitrag/experiment-159-github-mixture
cargo build --release
mkdir -p results
./target/release/experiment-159-github-mixture > results/result.txt 2>&1
