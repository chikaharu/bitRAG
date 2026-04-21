#!/bin/bash
set -euo pipefail
cd /home/runner/workspace/artifacts/bitrag/experiment-159-law
cargo build --release && ./target/release/experiment-159-law > results/result.txt 2>&1
