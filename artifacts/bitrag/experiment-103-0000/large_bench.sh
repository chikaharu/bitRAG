#!/usr/bin/env bash
# E103-0000 大規模ベンチマーク: dataset-rustc-ui/pass 全件評価
# 実行: ワークスペースルートから bash artifacts/bitrag/experiment-103-0000/large_bench.sh
#
# 出力:
#   artifacts/bitrag/experiment-103-0000/results/large_bench.md  — サマリ Markdown
#   artifacts/bitrag/experiment-103-0000/results/large_bench.tsv — 全件 TSV
#   artifacts/bitrag/experiment-103-0000/results/bench/          — 合成 .rs ファイル群

set -e

MANIFEST="artifacts/bitrag/experiment-103-0000/Cargo.toml"
BIN="artifacts/bitrag/experiment-103-0000/target/release/e103_0000_synth"
RESULTS="artifacts/bitrag/experiment-103-0000/results"

echo "[large_bench] ビルド..."
cargo build --manifest-path "$MANIFEST" --release

echo "[large_bench] 大規模ベンチマーク実行 (dataset-rustc-ui/pass 全件)..."
OUTPUT="$("$BIN" --large-bench 2>&1)"
echo "$OUTPUT"

echo "[large_bench] 出力ファイル確認..."
for f in large_bench.md large_bench.tsv; do
    if [ -f "$RESULTS/$f" ]; then
        echo "  OK: $RESULTS/$f"
    else
        echo "  FAIL: $RESULTS/$f が存在しない" >&2
        exit 1
    fi
done

echo "[large_bench] ベンチ結果サマリ..."
FINAL_LINE=$(echo "$OUTPUT" | grep "\[E103-0000 BENCH FINAL\]" | head -1 || true)
if [ -z "$FINAL_LINE" ]; then
    echo "  FAIL: BENCH FINAL 行が見つからない" >&2
    exit 1
fi
echo "  $FINAL_LINE"

echo "[large_bench] 全チェック PASS"
echo "[large_bench] レポート: $RESULTS/large_bench.md"
