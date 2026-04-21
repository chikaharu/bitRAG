#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release
mkdir -p results
exec ./target/release/experiment-155b-github-mixture > results/result.txt 2>&1
