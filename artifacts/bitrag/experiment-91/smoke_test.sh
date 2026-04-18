#!/usr/bin/env bash
# E91-CGBT smoke test: ビルド → 実行 → 出力ファイル存在確認
# 実行: ワークスペースルートから bash artifacts/bitrag/experiment-91/smoke_test.sh

set -e

MANIFEST="artifacts/bitrag/experiment-91/Cargo.toml"
BIN="artifacts/bitrag/experiment-91/target/release/e91_cgbt"
RESULTS="artifacts/bitrag/experiment-91/results"

echo "[smoke] ビルド..."
cargo build --manifest-path "$MANIFEST" --release

echo "[smoke] 実行..."
"$BIN"

echo "[smoke] 出力ファイル確認..."
for f in heatmap.png root_sample.png rf_accuracy.png result.md; do
    if [ -f "$RESULTS/$f" ]; then
        echo "  OK: $RESULTS/$f"
    else
        echo "  FAIL: $RESULTS/$f が存在しない" >&2
        exit 1
    fi
done

echo "[smoke] 全チェック PASS"
