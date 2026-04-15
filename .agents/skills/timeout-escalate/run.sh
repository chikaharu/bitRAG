#!/usr/bin/env bash
# timeout-escalate: タイムアウトを5秒から始め、5秒ずつ増やしながら最大60秒まで繰り返す
# 使い方: bash .agents/skills/timeout-escalate/run.sh <コマンド> [引数...]

set -euo pipefail

if [ $# -eq 0 ]; then
  echo "Usage: $0 <command> [args...]" >&2
  exit 1
fi

TIMEOUT=5
MAX_TIMEOUT=60
STEP=5
attempt=1

while true; do
  echo "[timeout-escalate] attempt ${attempt}: timeout=${TIMEOUT}s → $*"
  if timeout "${TIMEOUT}" "$@"; then
    echo "[timeout-escalate] succeeded (attempt=${attempt}, timeout=${TIMEOUT}s)"
    exit 0
  fi
  exit_code=$?
  # timeout(1) exits 124 on timeout; other codes = command failed (not retried)
  if [ "${exit_code}" -ne 124 ]; then
    echo "[timeout-escalate] command failed with exit code ${exit_code} (not a timeout). Aborting." >&2
    exit "${exit_code}"
  fi
  echo "[timeout-escalate] timed out after ${TIMEOUT}s"
  if [ "${TIMEOUT}" -ge "${MAX_TIMEOUT}" ]; then
    echo "[timeout-escalate] reached max timeout (${MAX_TIMEOUT}s). Giving up." >&2
    exit 124
  fi
  TIMEOUT=$(( TIMEOUT + STEP ))
  attempt=$(( attempt + 1 ))
done
