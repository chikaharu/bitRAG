#!/usr/bin/env bash
# scheduler 経由で run.sh を投入し完了まで待つ。
# qlog (ジョブ標準出力) と qstat (ジョブ状態) を results/qlog.txt に永続化する。
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

mkdir -p results
QSUB_OUT=$(qsub bash "$(pwd)/run.sh")
JOB=$(echo "$QSUB_OUT" | grep -oE 'JOB [0-9]+' | head -1 | awk '{print $2}')
echo "[submit] job=${JOB}"
qwait "${JOB}"

QLOG=results/qlog.txt
{
  echo "===== qstat (job ${JOB}) ====="
  qstat "${JOB}" || true
  echo ""
  echo "===== qlog  (job ${JOB}) ====="
  qlog  "${JOB}" || true
} > "${QLOG}"
echo "[submit] persisted scheduler qlog/qstat → ${QLOG}"
