#!/usr/bin/env bash
# ci/lint-pipeline.sh — lint-poll を CI パイプラインのジョブとして投入する
#
# このスクリプトは ci-lint-poll.sh をスケジューラ経由で qsub し、
# 返されたジョブ ID を stdout に出力する。
# 後続ジョブは --after で lint ジョブの成否に依存できる。
#
# 使い方:
#   LINT_JOB=$(bash ci/lint-pipeline.sh)
#   qsub --after "$LINT_JOB" bash next-step.sh   # lint FAIL → next-step は実行されない
#
#   # --after に前段ジョブを指定してパイプラインを直列に繋ぐ場合:
#   LINT_JOB=$(bash ci/lint-pipeline.sh --after "$PREV_JOB")
#
#   # オーナー付き投入（owner スコープで並列数を管理する場合）:
#   LINT_JOB=$(bash ci/lint-pipeline.sh --owner ci)
#
# 終了コード:
#   0 — ジョブ投入成功（ジョブ ID を stdout に出力済み）
#   1 — デーモンへの接続失敗 / 投入失敗

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCHED_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

QSUB="${SCHED_DIR}/target/release/qsub"
CI_LINT="${SCHED_DIR}/ci-lint-poll.sh"

# ------------------------------------------------------------------ #
# 前提チェック
# ------------------------------------------------------------------ #
if [[ ! -x "${QSUB}" ]]; then
  echo "[lint-pipeline] ERROR: qsub バイナリが見つかりません: ${QSUB}" >&2
  echo "[lint-pipeline] 先に cargo build --release を実行してください" >&2
  exit 1
fi

if [[ ! -f "${CI_LINT}" ]]; then
  echo "[lint-pipeline] ERROR: ci-lint-poll.sh が見つかりません: ${CI_LINT}" >&2
  exit 1
fi

SCHED_SOCK="${SCHED_SOCKET:-${SCHED_DIR}/scheduler.sock}"
if [[ ! -S "${SCHED_SOCK}" ]]; then
  echo "[lint-pipeline] ERROR: スケジューラデーモンが起動していません (socket=${SCHED_SOCK})" >&2
  echo "[lint-pipeline] 先に start.sh を実行してください" >&2
  exit 1
fi

# ------------------------------------------------------------------ #
# qsub へ転送するオプションを収集（--owner, --after など）
# ------------------------------------------------------------------ #
QSUB_OPTS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --owner)
      QSUB_OPTS+=("--owner" "$2"); shift 2 ;;
    --after)
      shift
      while [[ $# -gt 0 && "$1" =~ ^[0-9]+$ ]]; do
        QSUB_OPTS+=("--after" "$1"); shift
      done ;;
    *)
      echo "[lint-pipeline] 不明なオプション: $1" >&2; exit 1 ;;
  esac
done

# ------------------------------------------------------------------ #
# ジョブ投入
# ------------------------------------------------------------------ #
OUTPUT=$("${QSUB}" "${QSUB_OPTS[@]}" bash "${CI_LINT}" 2>&1)
JOB_ID=$(echo "${OUTPUT}" | grep -oP '(?<=JOB )\d+' || true)

if [[ -z "${JOB_ID}" ]]; then
  echo "[lint-pipeline] ERROR: ジョブ投入に失敗しました" >&2
  echo "${OUTPUT}" >&2
  exit 1
fi

echo "[lint-pipeline] lint ジョブ投入完了: JOB ${JOB_ID}" >&2
echo "[lint-pipeline] 後続ジョブ: qsub --after ${JOB_ID} <コマンド>" >&2
echo "${JOB_ID}"
