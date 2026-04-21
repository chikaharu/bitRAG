#!/usr/bin/env bash
# lint-poll-report.sh — lint-poll 実行履歴レポート
#
# 使い方:
#   bash artifacts/bitrag/scheduler/lint-poll-report.sh
#   bash artifacts/bitrag/scheduler/lint-poll-report.sh -n 10   # 最新 10 件のみ
#
# 終了コード:
#   0 — 全件 PASS（または対象ログなし）
#   1 — 1 件以上の FAIL を含む

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOG_DIR="${SCRIPT_DIR}/logs"

# ------------------------------------------------------------------ #
# オプション解析
# ------------------------------------------------------------------ #
LIMIT=0   # 0 = 全件

usage() {
  echo "使い方: $(basename "$0") [-n N]" >&2
  echo "  -n N   最新 N 件に絞り込む" >&2
  exit 2
}

while getopts ":n:h" opt; do
  case "${opt}" in
    n)
      if ! [[ "${OPTARG}" =~ ^[0-9]+$ ]] || (( OPTARG < 1 )); then
        echo "ERROR: -n には正の整数を指定してください: ${OPTARG}" >&2
        exit 2
      fi
      LIMIT="${OPTARG}"
      ;;
    h) usage ;;
    :) echo "ERROR: -${OPTARG} には引数が必要です" >&2; usage ;;
    ?) echo "ERROR: 不明なオプション: -${OPTARG}" >&2; usage ;;
  esac
done

# ------------------------------------------------------------------ #
# ログファイル収集（ファイル名でソート = 時刻昇順）
# ------------------------------------------------------------------ #
if [[ ! -d "${LOG_DIR}" ]]; then
  echo "ログディレクトリが見つかりません: ${LOG_DIR}"
  exit 0
fi

mapfile -t ALL_LOGS < <(
  ls "${LOG_DIR}"/lint-poll-*.log 2>/dev/null | sort
)

if (( ${#ALL_LOGS[@]} == 0 )); then
  echo "lint-poll ログが見つかりません: ${LOG_DIR}/lint-poll-*.log"
  exit 0
fi

# -n で末尾 N 件に絞る
if (( LIMIT > 0 )); then
  START=$(( ${#ALL_LOGS[@]} - LIMIT ))
  (( START < 0 )) && START=0
  LOGS=( "${ALL_LOGS[@]:${START}}" )
else
  LOGS=( "${ALL_LOGS[@]}" )
fi

# ------------------------------------------------------------------ #
# 各ログを解析してレコードを構築
# ------------------------------------------------------------------ #
# records[i] = "DATETIME|RESULT|VIOLATIONS"
RECORDS=()

for log in "${LOGS[@]}"; do
  fname="$(basename "${log}")"

  # ファイル名から日時を取得: lint-poll-YYYYMMDD-HHMMSS.log
  if [[ "${fname}" =~ lint-poll-([0-9]{4})([0-9]{2})([0-9]{2})-([0-9]{2})([0-9]{2})([0-9]{2})\.log ]]; then
    Y="${BASH_REMATCH[1]}" M="${BASH_REMATCH[2]}" D="${BASH_REMATCH[3]}"
    h="${BASH_REMATCH[4]}" m="${BASH_REMATCH[5]}" s="${BASH_REMATCH[6]}"
    DATETIME="${Y}-${M}-${D} ${h}:${m}:${s}"
  else
    DATETIME="(不明)"
  fi

  # 結果と違反件数をログ本文から抽出
  RESULT="UNKNOWN"
  VIOLATIONS="-"

  if grep -q '結果: PASS' "${log}" 2>/dev/null; then
    RESULT="PASS"
    VIOLATIONS="0"
  elif grep -q '結果: FAIL' "${log}" 2>/dev/null; then
    RESULT="FAIL"
    # "FAIL: N 件の違反を検出" の N を取得
    VCOUNT="$(grep -oP 'FAIL:\s+\K[0-9]+(?=\s+件)' "${log}" 2>/dev/null | tail -1)"
    VIOLATIONS="${VCOUNT:-?}"
  fi

  RECORDS+=( "${DATETIME}|${RESULT}|${VIOLATIONS}|${fname}" )
done

# ------------------------------------------------------------------ #
# テーブル出力
# ------------------------------------------------------------------ #
COL1="日時"
COL2="結果"
COL3="違反数"
COL4="ログファイル"

W1=19; W2=6; W3=6

# ファイル名列の幅を動的に決定
W4=${#COL4}
for rec in "${RECORDS[@]}"; do
  fname="${rec##*|}"
  (( ${#fname} > W4 )) && W4=${#fname}
done

SEP_LINE="$(printf '%*s' $(( W1 + W2 + W3 + W4 + 13 )) '' | tr ' ' '-')"

echo "${SEP_LINE}"
printf "| %-*s | %-*s | %-*s | %-*s |\n" \
  "${W1}" "${COL1}" "${W2}" "${COL2}" "${W3}" "${COL3}" "${W4}" "${COL4}"
echo "${SEP_LINE}"

HAS_FAIL=0

for rec in "${RECORDS[@]}"; do
  IFS='|' read -r dt result viol fname <<< "${rec}"

  # FAIL は赤字、UNKNOWN は黄字で強調表示（ANSI 対応端末のみ）
  if [[ "${result}" == "FAIL" ]]; then
    HAS_FAIL=1
    if [[ -t 1 ]]; then
      result_disp="\033[1;31mFAIL\033[0m  "
    else
      result_disp="FAIL  "
    fi
  elif [[ "${result}" == "UNKNOWN" ]]; then
    if [[ -t 1 ]]; then
      result_disp="\033[1;33m????\033[0m  "
    else
      result_disp="????  "
    fi
  else
    result_disp="PASS  "
  fi

  printf "| %-*s | ${result_disp}| %-*s | %-*s |\n" \
    "${W1}" "${dt}" "${W3}" "${viol}" "${W4}" "${fname}"
done

echo "${SEP_LINE}"

# ------------------------------------------------------------------ #
# フッター
# ------------------------------------------------------------------ #
TOTAL=${#RECORDS[@]}
FAIL_COUNT=0
PASS_COUNT=0
UNKNOWN_COUNT=0
for rec in "${RECORDS[@]}"; do
  if [[ "${rec}" == *"|FAIL|"* ]]; then
    FAIL_COUNT=$(( FAIL_COUNT + 1 ))
  elif [[ "${rec}" == *"|PASS|"* ]]; then
    PASS_COUNT=$(( PASS_COUNT + 1 ))
  else
    UNKNOWN_COUNT=$(( UNKNOWN_COUNT + 1 ))
  fi
done

echo ""
if (( LIMIT > 0 )); then
  echo "表示: 最新 ${TOTAL} 件 / 全 ${#ALL_LOGS[@]} 件"
else
  echo "表示: 全 ${TOTAL} 件"
fi
if (( UNKNOWN_COUNT > 0 )); then
  echo "PASS: ${PASS_COUNT} 件  FAIL: ${FAIL_COUNT} 件  不明: ${UNKNOWN_COUNT} 件"
else
  echo "PASS: ${PASS_COUNT} 件  FAIL: ${FAIL_COUNT} 件"
fi

if (( HAS_FAIL )); then
  echo ""
  echo "FAIL が含まれています。詳細は各ログファイルを参照してください:"
  echo "  ${LOG_DIR}/"
  exit 1
fi

exit 0
