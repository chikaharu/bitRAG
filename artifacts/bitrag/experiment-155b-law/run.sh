#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

mkdir -p results
exec ./target/release/experiment-155b-law > results/result.txt 2>&1
