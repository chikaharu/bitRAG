#!/bin/bash
set -euo pipefail
cd /home/runner/workspace/artifacts/bitrag/experiment-157-github-mixture
cargo build --release
mkdir -p results
./target/release/experiment-157-github-mixture > results/result.txt 2>&1
