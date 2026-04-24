#!/usr/bin/env bash
# E221: corpus scaling round-trip
#
# 二条件で E185 beam decode → E207 graft repair を回し、結果を比較する。
#   baseline : E36/github_corpus (35 .rs)
#   scaled   : corpus-rust-10k/dataset (50MB cap, ~5000 file pool)
#
# 出力:
#   logs/<cond>.log              E185 stdout (per-doc rustc/jaccard 含む)
#   outputs/<cond>/              E185 が保存したデコード結果 (rust_doc000.rs ...)
#   outputs/<cond>_repaired/     E207 graft 修復後の出力 + 集計 (本スクリプトが移動)
#   results/summary.txt          条件比較

set -uo pipefail
ROOT=/home/runner/workspace/artifacts/bitrag
HERE=$ROOT/experiment-221-corpus-scaling
cd "$HERE"

E185=$ROOT/experiment-185-bitset-decoder/target/release/experiment-185-bitset-decoder
E207=$ROOT/experiment-207-rustc-graft-repair/target/release/e207-rustc-graft

BASELINE_CORPUS=$ROOT/experiment-36/github_corpus
SCALED_CORPUS=$ROOT/corpus-rust-10k/dataset

mkdir -p logs outputs/baseline outputs/scaled
mkdir -p outputs/baseline_repaired outputs/scaled_repaired
mkdir -p results
rm -f outputs/baseline/*.rs outputs/scaled/*.rs
rm -f outputs/baseline_repaired/*.rs outputs/scaled_repaired/*.rs

run_decode() {
  local cond="$1"
  local corpus="$2"
  local outdir="$HERE/outputs/$cond"
  local log="$HERE/logs/${cond}_decode.log"

  echo "=== [E185 decode] cond=$cond ===" | tee -a "$log"
  echo "  corpus = $corpus" | tee -a "$log"
  BITRAG_CORPUS=rust \
  BITRAG_CORPUS_DIR="$corpus" \
  BITRAG_CORPUS_MAX_BYTES=50000000 \
  BITRAG_DECODE_OUT_DIR="$outdir" \
  "$E185" 2>&1 | tee -a "$log" | tail -2
  echo "  -> outputs: $(ls "$outdir" 2>/dev/null | wc -l) files"
}

run_repair() {
  local cond="$1"
  local corpus="$2"
  local indir="$HERE/outputs/$cond"
  local outdir="$HERE/outputs/${cond}_repaired"
  local log="$HERE/logs/${cond}_repair.log"

  echo "=== [E207 repair] cond=$cond ===" | tee -a "$log"
  echo "  pool corpus = $corpus" | tee -a "$log"

  files=("$indir"/*.rs)
  if [ ${#files[@]} -eq 0 ] || [ ! -e "${files[0]}" ]; then
    echo "  [skip] no input files in $indir" | tee -a "$log"
    return 0
  fi

  BITRAG_CORPUS_DIR="$corpus" \
  BITRAG_POOL_MAX_FILES=2000 \
  "$E207" from-files 100 "${files[@]}" 2>&1 | tee -a "$log" | tail -3

  # E207 はデフォルトで pwd 基点の repair_out/ などに出力しない (stdout に結果報告)
  # 本実験では repair 前後の比較に E207 stdout の "PASS/FAIL/iter/err" 集計だけを使う。
  echo "  -> see $log for per-file iter/err summary"
}

aggregate() {
  local cond="$1"
  local log="$HERE/logs/${cond}_decode.log"
  local rlog="$HERE/logs/${cond}_repair.log"
  local out="$HERE/results/${cond}_stats.txt"

  {
    echo "## condition: $cond"
    echo
    echo "### decode (E185) — per-doc table"
    awk '/^  doc \|/{p=1} p && /^  [ 0-9]+ \|/{print} /micro-Jaccard/{print; p=0} /avg rustc/{print}' "$log"
    echo
    echo "### repair (E207) — summary lines"
    grep -E "^\[repair|^iter|PASS|FAIL|err=|file=" "$rlog" 2>/dev/null | head -50
    echo
  } > "$out"
  echo "  wrote $out"
}

T0=$(date +%s)
echo "=== E221 START $(date -Iseconds) ==="

# --- decode ---
run_decode baseline "$BASELINE_CORPUS"
run_decode scaled   "$SCALED_CORPUS"

# --- repair ---
run_repair baseline "$BASELINE_CORPUS"
run_repair scaled   "$SCALED_CORPUS"

# --- aggregate ---
aggregate baseline
aggregate scaled

# --- combined summary ---
{
  echo "# E221 summary  ($(date -Iseconds))"
  echo
  for c in baseline scaled; do cat "$HERE/results/${c}_stats.txt"; done
  echo "wall_sec=$(( $(date +%s) - T0 ))"
} > "$HERE/results/summary.txt"

echo "=== E221 END ($(date -Iseconds)) ==="
echo "  summary: $HERE/results/summary.txt"
