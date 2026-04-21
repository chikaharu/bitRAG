#!/usr/bin/env bash
# lint-poll.sh — 禁止 ls ポーリングパターン検出ツール
#
# 使い方:
#   ./lint-poll.sh [TARGET_DIR]
#   ./lint-poll.sh --self-test
#
# TARGET_DIR を省略した場合は artifacts/bitrag/experiment-* ディレクトリを
# スキャンする（scheduler/ / node_modules/ / target/ は常に除外）。
#
# 終了コード:
#   0 — 違反なし（pass）
#   1 — 1 件以上の違反を検出（fail）
#   2 — 引数エラー

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCRIPT_SELF="${SCRIPT_DIR}/lint-poll.sh"
BITRAG_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

# ------------------------------------------------------------------ #
# セルフテストモード
# ------------------------------------------------------------------ #
if [[ "${1:-}" == "--self-test" ]]; then
  tmpdir=$(mktemp -d)
  trap 'rm -rf "${tmpdir}"' EXIT

  # 違反あり: while sleep ポーリング (shell)
  cat > "${tmpdir}/bad_sleep.sh" << 'HEREDOC'
#!/bin/bash
while sleep 2; do
  ls ./output/
done
HEREDOC

  # 違反あり: while true + ls (shell)
  cat > "${tmpdir}/bad_loop.sh" << 'HEREDOC'
#!/bin/bash
while true; do
  ls -la ./done/
  sleep 1
done
HEREDOC

  # 違反なし: qwait-mark のみ (shell)
  cat > "${tmpdir}/good.sh" << 'HEREDOC'
#!/bin/bash
JOB_ID=$(qsub "node exp.mjs" | grep -oP '(?<=JOB )\d+')
qwait-mark "$JOB_ID"
if grep -q '^1$' ./processed; then
  echo "success"
fi
HEREDOC

  # 違反なし: JS ファイル内の while ループ（ls 使用なし）
  cat > "${tmpdir}/normal.mjs" << 'HEREDOC'
import { readdir } from 'fs/promises';
async function waitForFile() {
  while (true) {
    const files = await readdir('./output');
    if (files.length > 0) break;
    await new Promise(r => setTimeout(r, 500));
  }
}
HEREDOC

  all_passed=1

  cleandir=$(mktemp -d)
  cp "${tmpdir}/good.sh" "${cleandir}/"
  cp "${tmpdir}/normal.mjs" "${cleandir}/"
  if bash "${BASH_SOURCE[0]}" "${cleandir}" > /dev/null 2>&1; then
    echo "PASS: clean dir exits 0"
  else
    echo "FAIL: clean dir should exit 0"
    all_passed=0
  fi
  rm -rf "${cleandir}"

  violdir=$(mktemp -d)
  cp "${tmpdir}/bad_sleep.sh" "${violdir}/"
  if bash "${BASH_SOURCE[0]}" "${violdir}" > /dev/null 2>&1; then
    echo "FAIL: while-sleep violation should exit 1"
    all_passed=0
  else
    echo "PASS: while-sleep violation exits 1"
  fi
  rm -rf "${violdir}"

  violdir2=$(mktemp -d)
  cp "${tmpdir}/bad_loop.sh" "${violdir2}/"
  if bash "${BASH_SOURCE[0]}" "${violdir2}" > /dev/null 2>&1; then
    echo "FAIL: while+ls violation should exit 1"
    all_passed=0
  else
    echo "PASS: while+ls violation exits 1"
  fi
  rm -rf "${violdir2}"

  if (( all_passed )); then
    echo "--- self-test: PASSED ---"
    exit 0
  else
    echo "--- self-test: FAILED ---"
    exit 1
  fi
fi

# ------------------------------------------------------------------ #
# 対象ディレクトリ解決
# ------------------------------------------------------------------ #
if [[ $# -ge 1 ]]; then
  if [[ ! -d "$1" ]]; then
    echo "ERROR: ディレクトリが見つかりません: $1" >&2
    exit 2
  fi
  TARGET_DIR="$(cd "$1" && pwd)"
  USE_GLOB=0
else
  TARGET_DIR="${BITRAG_ROOT}"
  USE_GLOB=1
fi

# ------------------------------------------------------------------ #
# grep 共通オプション: scheduler/ / node_modules/ / target/ を除外
# lint-poll.sh 自身も除外
# ------------------------------------------------------------------ #
GREP_EXCLUDE_DIRS=(
  --exclude-dir=scheduler
  --exclude-dir=node_modules
  --exclude-dir=target
  --exclude-dir=".git"
)
GREP_COMMON=( -rn "${GREP_EXCLUDE_DIRS[@]}" )

# デフォルト（USE_GLOB=1）時は experiment-* ディレクトリのみを対象にする
if (( USE_GLOB )); then
  # glob 展開して配列に格納する
  SEARCH_ROOTS=( "${TARGET_DIR}"/experiment-*/ )
else
  SEARCH_ROOTS=( "${TARGET_DIR}" )
fi

# ------------------------------------------------------------------ #
# while ブロック内の ls を検出する関数（シェルファイル専用）
# grep -l で候補ファイルを事前絞り込みしてから行追跡を実施する
# ------------------------------------------------------------------ #
detect_ls_in_while_shell() {
  # while と ls が両方含まれるシェルファイルだけ絞り込む
  local candidates
  candidates=$(grep "${GREP_COMMON[@]}" -l '\bwhile\b' \
    --include="*.sh" --include="*.bash" \
    "${SEARCH_ROOTS[@]}" 2>/dev/null \
    | grep -v "${SCRIPT_SELF}" || true)

  [[ -z "${candidates}" ]] && return

  while IFS= read -r file; do
    # ls を含まないファイルはスキップ
    grep -qP '\bls\b' "${file}" 2>/dev/null || continue

    local in_while=0
    local lineno=0
    while IFS= read -r line; do
      lineno=$(( lineno + 1 ))
      # shell コメント行をスキップ
      [[ "${line}" =~ ^[[:space:]]*'#' ]] && continue
      # while の開始を検出
      if [[ "${line}" =~ ^[[:space:]]*while[[:space:]] ]]; then
        in_while=$(( in_while + 1 ))
      fi
      # done で while ブロックを閉じる
      if [[ "${line}" =~ ^[[:space:]]*done([[:space:]]|$) ]] && (( in_while > 0 )); then
        in_while=$(( in_while - 1 ))
      fi
      # while ブロック内で ls コマンドを使用
      if (( in_while > 0 )); then
        if echo "${line}" | grep -qP '(^|\s|\||;|&&|\|\||\()ls(\s|$|\s+-|\||\))' 2>/dev/null; then
          echo "${file}:${lineno}:${line}"
        fi
      fi
    done < "${file}"
  done <<< "${candidates}"
}

# ------------------------------------------------------------------ #
# スキャン
# ------------------------------------------------------------------ #
VIOLATIONS=0

echo "=== lint-poll: 禁止 ls ポーリングパターン スキャン ==="
echo "対象ディレクトリ: ${TARGET_DIR}"
echo ""

# ---- パターン1: while sleep ポーリングループ（全ファイル対象） ----
# 行頭アンカー ^\s*while\s+sleep により文字列リテラル/echo 内マッチを回避。
# shell コメント行は # で始まるため ^\s*# が先にくるのでマッチしない。
echo "--- [1/3] while sleep ポーリングループ ---"
while IFS= read -r match; do
  [[ "${match}" == "${SCRIPT_SELF}"* ]] && continue
  echo "FAIL  ${match}"
  VIOLATIONS=$(( VIOLATIONS + 1 ))
done < <(grep "${GREP_COMMON[@]}" -P '^\s*while\s+sleep' \
  --include="*.sh" --include="*.bash" --include="*.mjs" --include="*.js" --include="*.ts" \
  "${SEARCH_ROOTS[@]}" 2>/dev/null || true)

# ---- パターン2: while ループ内の ls 使用（シェルファイル .sh/.bash のみ） ----
# done ベースのブロック追跡は shell 専用。JS/TS は対象外。
# grep -l による事前絞り込みで処理対象ファイル数を最小化する。
echo ""
echo "--- [2/3] while ループ内の ls 使用 (shell files only) ---"
while IFS= read -r match; do
  echo "FAIL  ${match}"
  VIOLATIONS=$(( VIOLATIONS + 1 ))
done < <(detect_ls_in_while_shell)

# ---- パターン3: watch ls（全ファイル対象、行頭アンカー） ----
echo ""
echo "--- [3/3] watch ls パターン ---"
while IFS= read -r match; do
  [[ "${match}" == "${SCRIPT_SELF}"* ]] && continue
  echo "FAIL  ${match}"
  VIOLATIONS=$(( VIOLATIONS + 1 ))
done < <(grep "${GREP_COMMON[@]}" -P '^\s*watch\b.*\bls\b' \
  --include="*.sh" --include="*.bash" --include="*.mjs" --include="*.js" --include="*.ts" \
  "${SEARCH_ROOTS[@]}" 2>/dev/null || true)

# ------------------------------------------------------------------ #
# 結果サマリー
# ------------------------------------------------------------------ #
echo ""
echo "=============================="
if (( VIOLATIONS == 0 )); then
  echo "PASS: 違反なし (0 件)"
  exit 0
else
  echo "FAIL: ${VIOLATIONS} 件の違反を検出"
  echo ""
  echo "修正方法: ls/while-sleep ポーリングの代わりに qwait-mark を使うこと。"
  echo "  例) qwait-mark \"\$JOB_ID\"  # ./processed に 1 または -1 を追記して待機"
  echo "  詳細: artifacts/bitrag/EXPERIMENT_TEMPLATE/README.md"
  exit 1
fi
