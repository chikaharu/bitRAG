#!/usr/bin/env bash
# ci/lint-periodic.sh — lint-poll を定期的に自動投入するループジョブ
#
# このスクリプト自体をスケジューラにロングランジョブとして投入することで、
# cron 相当の定期実行を実現する。
#
# 使い方（スケジューラ経由で定期実行を開始する場合）:
#   qsub bash artifacts/bitrag/scheduler/ci/lint-periodic.sh
#
# 注意: このコントローラ自体は --owner なしで投入すること。
#   "ci" スコープ (max-parallel 1) は子ジョブ (ci-lint-poll.sh) が使用する。
#   コントローラに --owner ci を指定すると ci スロットが埋まり
#   子ジョブが実行されずデッドロックが発生する。
#
# 使い方（直接起動する場合）:
#   bash artifacts/bitrag/scheduler/ci/lint-periodic.sh
#
# 環境変数:
#   LINT_INTERVAL_SEC — lint チェックの間隔（秒）。デフォルト: 3600（1時間）
#   LINT_MAX_RUNS     — 実行回数の上限。0 は無制限。デフォルト: 0（無制限）
#
# 動作:
#   1. ci-lint-poll.sh を qsub で投入してジョブ ID を取得
#   2. qwait で完了を待つ
#   3. 結果をログに記録
#   4. LINT_INTERVAL_SEC 秒待機して繰り返す
#
# 終了コード:
#   0 — 正常終了（LINT_MAX_RUNS に達した場合）
#   1 — スケジューラへの接続失敗

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCHED_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

QSUB="${SCHED_DIR}/target/release/qsub"
QWAIT="${SCHED_DIR}/target/release/qwait"
QOWNER="${SCHED_DIR}/target/release/qowner"
CI_LINT="${SCHED_DIR}/ci-lint-poll.sh"
LOG_DIR="${SCHED_DIR}/logs"
SUMMARY_LOG="${LOG_DIR}/lint-periodic.log"

LINT_INTERVAL_SEC="${LINT_INTERVAL_SEC:-3600}"
LINT_MAX_RUNS="${LINT_MAX_RUNS:-0}"

# ------------------------------------------------------------------ #
# 前提チェック
# ------------------------------------------------------------------ #
for bin in "${QSUB}" "${QWAIT}" "${QOWNER}"; do
  if [[ ! -x "${bin}" ]]; then
    echo "[lint-periodic] ERROR: バイナリが見つかりません: ${bin}" >&2
    exit 1
  fi
done

# "ci" オーナースコープが存在しない場合は作成する（冪等）
"${QOWNER}" create ci --max-parallel 1 >/dev/null 2>&1 || true

if [[ ! -f "${CI_LINT}" ]]; then
  echo "[lint-periodic] ERROR: ci-lint-poll.sh が見つかりません: ${CI_LINT}" >&2
  exit 1
fi

mkdir -p "${LOG_DIR}"

# ------------------------------------------------------------------ #
# ループ
# ------------------------------------------------------------------ #
RUN_COUNT=0

echo "[lint-periodic] 開始: interval=${LINT_INTERVAL_SEC}s max_runs=${LINT_MAX_RUNS}"
echo "[lint-periodic] サマリーログ: ${SUMMARY_LOG}"

while true; do
  RUN_COUNT=$(( RUN_COUNT + 1 ))
  TIMESTAMP="$(date '+%Y-%m-%d %H:%M:%S')"

  echo ""
  echo "[lint-periodic] --- Run #${RUN_COUNT} at ${TIMESTAMP} ---"

  # lint ジョブを投入
  set +e
  SUBMIT_OUT=$("${QSUB}" --owner ci bash "${CI_LINT}" 2>&1)
  SUBMIT_RC=$?
  set -e

  if (( SUBMIT_RC != 0 )); then
    echo "[lint-periodic] ERROR: qsub 失敗 (exit=${SUBMIT_RC})" >&2
    echo "${SUBMIT_OUT}" >&2
    {
      echo "${TIMESTAMP}  RUN#${RUN_COUNT}  SUBMIT_FAIL  exit=${SUBMIT_RC}"
    } >> "${SUMMARY_LOG}"
    # デーモン停止の可能性があるため少し待って次のイテレーションへ
    sleep 30
    continue
  fi

  JOB_ID=$(echo "${SUBMIT_OUT}" | grep -oP '(?<=JOB )\d+' || true)
  if [[ -z "${JOB_ID}" ]]; then
    echo "[lint-periodic] WARN: ジョブ ID を解析できませんでした" >&2
    echo "${SUBMIT_OUT}" >&2
    {
      echo "${TIMESTAMP}  RUN#${RUN_COUNT}  PARSE_FAIL"
    } >> "${SUMMARY_LOG}"
    sleep 30
    continue
  fi

  echo "[lint-periodic] ジョブ投入: JOB ${JOB_ID}"

  # qwait で完了を待つ
  set +e
  "${QWAIT}" "${JOB_ID}"
  WAIT_RC=$?
  set -e

  RESULT_TS="$(date '+%Y-%m-%d %H:%M:%S')"

  if (( WAIT_RC == 0 )); then
    RESULT="PASS"
    echo "[lint-periodic] JOB ${JOB_ID}: PASS (違反なし)"
  else
    RESULT="FAIL(exit=${WAIT_RC})"
    echo "[lint-periodic] JOB ${JOB_ID}: FAIL — 違反検出 (exit=${WAIT_RC})" >&2
    echo "[lint-periodic] 詳細ログ: $(ls -t "${LOG_DIR}"/lint-poll-*.log 2>/dev/null | head -1 || echo 'なし')" >&2
  fi

  # サマリーログに追記（TSV 形式: 開始日時 / run番号 / JOB_ID / 結果）
  {
    printf '%s\t%s\t%s\t%s\t%s\n' \
      "${TIMESTAMP}" "RUN#${RUN_COUNT}" "JOB_${JOB_ID}" "${RESULT}" "${RESULT_TS}"
  } >> "${SUMMARY_LOG}"

  # 上限チェック
  if (( LINT_MAX_RUNS > 0 && RUN_COUNT >= LINT_MAX_RUNS )); then
    echo "[lint-periodic] 最大実行回数 (${LINT_MAX_RUNS}) に達しました。終了します。"
    exit 0
  fi

  echo "[lint-periodic] 次回実行まで ${LINT_INTERVAL_SEC}s 待機..."
  sleep "${LINT_INTERVAL_SEC}"
done
