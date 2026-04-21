#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p results
exec ./target/release/experiment-155b-github-rust > results/result.txt 2>&1
