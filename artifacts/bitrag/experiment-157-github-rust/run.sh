#!/bin/bash
set -euo pipefail
cd /home/runner/workspace/artifacts/bitrag/experiment-157-github-rust
cargo build --release && ./target/release/experiment-157-github-rust > results/result.txt 2>&1
