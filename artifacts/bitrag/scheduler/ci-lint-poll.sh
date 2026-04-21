#!/usr/bin/env bash
# ci-lint-poll.sh — lint-poll を CI ジョブとして実行するラッパー
#
# 使い方（直接実行）:
#   bash artifacts/bitrag/scheduler/ci-lint-poll.sh
#
# 使い方（スケジューラ経由）:
#   LINT_JOB=$(qsub bash artifacts/bitrag/scheduler/ci-lint-poll.sh \
#              | grep -oP '(?<=JOB )\d+')
#   echo "lint job: $LINT_JOB"
#
# 後続ジョブをブロックする例:
#   qsub --after "$LINT_JOB" bash next-step.sh
#   # lint が FAIL(exit=1) なら next-step.sh は実行されない
#
# 終了コード:
#   0 — 違反なし（PASS）
#   1 — 1 件以上の違反を検出（FAIL）。後続ジョブは --after で自動ブロックされる。
#   2 — lint-poll.sh が見つからない / 引数エラー

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LINT_POLL="${SCRIPT_DIR}/lint-poll.sh"
LOG_DIR="${SCRIPT_DIR}/logs"

# ログファイルのパス（タイムスタンプ付き）
TIMESTAMP="$(date '+%Y%m%d-%H%M%S')"
LOG_FILE="${LOG_DIR}/lint-poll-${TIMESTAMP}.log"

# ------------------------------------------------------------------ #
# 前提チェック
# ------------------------------------------------------------------ #
if [[ ! -f "${LINT_POLL}" ]]; then
  echo "[ci-lint-poll] ERROR: lint-poll.sh が見つかりません: ${LINT_POLL}" >&2
  exit 2
fi

mkdir -p "${LOG_DIR}"

# ------------------------------------------------------------------ #
# lint-poll.sh 実行（stdout/stderr をログと画面に同時出力）
# ------------------------------------------------------------------ #
echo "[ci-lint-poll] 開始: $(date '+%Y-%m-%d %H:%M:%S')"
echo "[ci-lint-poll] ログ: ${LOG_FILE}"

{
  echo "=== ci-lint-poll 実行ログ ==="
  echo "開始時刻: $(date '+%Y-%m-%d %H:%M:%S')"
  echo "ホスト: $(hostname 2>/dev/null || echo unknown)"
  echo "作業ディレクトリ: $(pwd)"
  echo ""
} > "${LOG_FILE}"

# lint-poll.sh を実行し、stdout/stderr を画面とログファイルに同時出力する
# 引数をそのまま lint-poll.sh に転送する（TARGET_DIR / --self-test など）
set +e
bash "${LINT_POLL}" "$@" 2>&1 | tee -a "${LOG_FILE}"
EXIT_CODE=${PIPESTATUS[0]}
set -e

# ------------------------------------------------------------------ #
# 結果サマリーをログに追記
# ------------------------------------------------------------------ #
{
  echo ""
  echo "=== 実行結果 ==="
  echo "終了時刻: $(date '+%Y-%m-%d %H:%M:%S')"
  echo "exit code: ${EXIT_CODE}"
  if (( EXIT_CODE == 0 )); then
    echo "結果: PASS — 違反なし"
  else
    echo "結果: FAIL — 違反を検出（exit=${EXIT_CODE}）"
    echo ""
    echo "対処: ls/while-sleep ポーリングの代わりに qwait-mark を使うこと。"
    echo "  詳細: artifacts/bitrag/EXPERIMENT_TEMPLATE/README.md"
  fi
} >> "${LOG_FILE}"

# ------------------------------------------------------------------ #
# CI サマリー出力
# ------------------------------------------------------------------ #
if (( EXIT_CODE == 0 )); then
  echo "[ci-lint-poll] PASS — 違反なし  (log=${LOG_FILE})"
else
  echo "[ci-lint-poll] FAIL — 違反検出  (exit=${EXIT_CODE}, log=${LOG_FILE})" >&2
  echo "[ci-lint-poll] 後続ジョブ（--after で依存設定済み）は実行されません。" >&2
fi

exit "${EXIT_CODE}"
