#!/usr/bin/env bash
# bitrag-sched デーモン起動スクリプト

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

SOCKET_PATH="/tmp/bitrag-scheduler.sock"
LOG_PATH="/tmp/bitrag-sched.log"

if [ -S "$SOCKET_PATH" ]; then
  echo "[start.sh] デーモンはすでに起動しています (socket=$SOCKET_PATH)"
  exit 0
fi

echo "[start.sh] ビルド中..."
cargo build --release -q 2>&1
cargo build --release --bin qrun -q 2>&1

export PATH="$SCRIPT_DIR/target/release:$PATH"

echo "[start.sh] デーモン起動..."
setsid nohup ./target/release/bitrag-sched >> "$LOG_PATH" 2>&1 &
DAEMON_PID=$!
echo "[start.sh] PID=$DAEMON_PID  log=$LOG_PATH"

# 起動確認 (最大 3 秒待機)
for i in 1 2 3 4 5 6; do
  sleep 0.5
  if [ -S "$SOCKET_PATH" ]; then
    echo "[start.sh] 起動完了 ✓"
    echo ""
    echo "  ジョブ投入:  qsub <コマンド>"
    echo "  状態確認:    qstat"
    echo "  ログ確認:    qlog <id>"
    echo "  完了待機:    qwait <id>"
    echo "  完了待機+マーカー: qwait-mark <id> [--marker <path>]"
    echo "  一括投入+待機: qrun <コマンド> [引数...]"
    echo "  停止:        ./stop.sh"
    echo ""
    echo "  (PATH=$SCRIPT_DIR/target/release:\$PATH)"
    echo ""
    echo "  実験スクリプトから PATH を設定するには:"
    echo "    source $SCRIPT_DIR/env.sh"
    exit 0
  fi
done

echo "[start.sh] 起動に失敗しました。ログを確認してください: $LOG_PATH"
exit 1
