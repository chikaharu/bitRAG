#!/usr/bin/env bash
# bitrag-sched デーモン停止スクリプト

SOCKET_PATH="/tmp/bitrag-scheduler.sock"

if [ ! -S "$SOCKET_PATH" ]; then
  echo "[stop.sh] デーモンが起動していません"
  exit 0
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
echo "[stop.sh] デーモンに停止を送信..."
echo "QUIT" | "$SCRIPT_DIR/target/release/qsub" /dev/null 2>/dev/null || \
  printf "QUIT\n" | nc -U "$SOCKET_PATH" 2>/dev/null || \
  pkill -f bitrag-sched

rm -f "$SOCKET_PATH"
echo "[stop.sh] 停止しました"
