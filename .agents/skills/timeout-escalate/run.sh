#!/usr/bin/env bash
# timeout-escalate: 5→10→20→40→80→160 秒と 2 倍ずつ増やしながら実行する
# 使い方: bash .agents/skills/timeout-escalate/run.sh <コマンド> [引数...]
#         source .agents/skills/timeout-escalate/run.sh && run_escalating <コマンド> [引数...]

# ── 関数定義 ──────────────────────────────────────────────────────────────────
run_escalating() {
  if [ $# -eq 0 ]; then
    echo "[timeout-escalate] 使い方: run_escalating <コマンド> [引数...]" >&2
    return 1
  fi

  local t=2
  local max=120
  local attempt=1
  local marker_path="${BITRAG_CASCADE_DONE:-/tmp/bitrag-cascade.done}"

  while true; do
    rm -f "${marker_path}"

    echo "[timeout-escalate] 試行 ${attempt}: タイムアウト=${t}s → $*"
    timeout "${t}" "$@"
    local code=$?

    if [ "${code}" -eq 0 ] || [ -f "${marker_path}" ]; then
      if [ -f "${marker_path}" ] && [ "${code}" -ne 0 ]; then
        echo "[timeout-escalate] 正常終了マーカー検出 (終了コード=${code}, 試行=${attempt})"
      else
        echo "[timeout-escalate] 成功 (試行=${attempt}, タイムアウト=${t}s)"
      fi
      rm -f "${marker_path}"
      return 0
    fi

    if [ "${code}" -ne 124 ]; then
      echo "[timeout-escalate] コマンド失敗 (終了コード=${code}、タイムアウト以外のため中断)" >&2
      return "${code}"
    fi

    echo "[timeout-escalate] タイムアウト (${t}s 経過)"

    if [ "${t}" -ge "${max}" ]; then
      echo "[timeout-escalate] 最大タイムアウト ${max}s でも完了せず。中断。" >&2
      return 124
    fi

    t=$(( t * 2 ))
    if [ "${t}" -gt "${max}" ]; then t=${max}; fi
    attempt=$(( attempt + 1 ))
  done
}

# ── スクリプトとして直接実行された場合 ────────────────────────────────────────
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -euo pipefail
  if [ $# -eq 0 ]; then
    echo "使い方: $0 <コマンド> [引数...]" >&2
    exit 1
  fi
  run_escalating "$@"
fi
