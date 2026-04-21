#!/usr/bin/env bash
# bitrag-sched デーモン起動スクリプト

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

SOCKET_PATH="${SCHED_SOCKET:-${SCRIPT_DIR}/scheduler.sock}"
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

    # ---------------------------------------------------------------- #
    # CI 自動化: lint-poll を初回チェック + 定期実行ジョブとして投入する
    # ---------------------------------------------------------------- #
    CI_LINT_PIPELINE="${SCRIPT_DIR}/ci/lint-pipeline.sh"
    CI_LINT_PERIODIC="${SCRIPT_DIR}/ci/lint-periodic.sh"

    if [[ -x "${CI_LINT_PIPELINE}" ]]; then
      echo ""
      echo "[start.sh] CI lint ジョブを自動投入中..."
      LINT_JOB_ID=$(bash "${CI_LINT_PIPELINE}" 2>/dev/null) || true
      if [[ -n "${LINT_JOB_ID}" ]]; then
        echo "[start.sh] lint ジョブ投入完了: JOB ${LINT_JOB_ID}"
        echo "[start.sh] ログ確認: qlog ${LINT_JOB_ID}"
      else
        echo "[start.sh] lint ジョブの投入に失敗しました（ログを確認してください）" >&2
      fi
    fi

    if [[ -x "${CI_LINT_PERIODIC}" ]]; then
      # "ci" オーナースコープを作成しておく（lint の子ジョブが使用する）
      # max-parallel 1 で同時実行 lint を 1 件に制限する
      # 注意: コントローラ自体は ci スコープに入れず、子ジョブのみ ci を使用する
      QOWNER="${SCRIPT_DIR}/target/release/qowner"
      if [[ -x "${QOWNER}" ]]; then
        "${QOWNER}" create ci --max-parallel 1 >/dev/null 2>&1 || true
      fi

      # コントローラは --owner なしで投入する（ci スロットを占有しないため）
      PERIODIC_OUT=$(qsub bash "${CI_LINT_PERIODIC}" 2>&1) || true
      PERIODIC_ID=$(echo "${PERIODIC_OUT}" | grep -oP '(?<=JOB )\d+' || true)
      if [[ -n "${PERIODIC_ID}" ]]; then
        echo "[start.sh] 定期 lint ジョブ投入完了: JOB ${PERIODIC_ID}  (間隔=${LINT_INTERVAL_SEC:-3600}s)"
      else
        echo "[start.sh] WARN: 定期 lint ジョブの投入に失敗しました。" >&2
        echo "[start.sh] WARN: 詳細: ${PERIODIC_OUT}" >&2
        echo "[start.sh] WARN: 手動投入: bash ${CI_LINT_PERIODIC}" >&2
      fi
    fi

    exit 0
  fi
done

echo "[start.sh] 起動に失敗しました。ログを確認してください: $LOG_PATH"
exit 1
