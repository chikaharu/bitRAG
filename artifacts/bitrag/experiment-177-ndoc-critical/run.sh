#!/usr/bin/env bash
# E177: scheduler 経由で sweep.sh を qsub し qwait で完了を待つ
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

JOB=$(qsub bash "$(pwd)/sweep.sh")
echo "[submit] job=${JOB}"
qwait "${JOB}"
qlog "${JOB}" || true
