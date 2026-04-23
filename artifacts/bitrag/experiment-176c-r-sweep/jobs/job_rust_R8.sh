#!/usr/bin/env bash
set -e
export BITRAG_CORPUS=rust
export BITRAG_R=8
export BITRAG_THREADS=2
exec "/home/runner/workspace/artifacts/bitrag/experiment-176c-r-sweep/target-ndoc16/release/experiment-176c-r-sweep" >"/home/runner/workspace/artifacts/bitrag/experiment-176c-r-sweep/results/run_rust_R8.txt" 2>&1
