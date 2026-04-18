#!/usr/bin/env bash
# E92-CGBT-Full smoke test: ビルド → 実行 → 出力ファイル + stdout マーカー確認
# 実行: ワークスペースルートから bash artifacts/bitrag/experiment-92/smoke_test.sh

set -e

MANIFEST="artifacts/bitrag/experiment-92/Cargo.toml"
BIN="artifacts/bitrag/experiment-92/target/release/e92_cgbt_full"
RESULTS="artifacts/bitrag/experiment-92/results"

echo "[smoke] ビルド..."
cargo build --manifest-path "$MANIFEST" --release

echo "[smoke] 実行..."
OUTPUT="$("$BIN" 2>&1)"
echo "$OUTPUT"

echo "[smoke] 出力ファイル確認..."
for f in heatmap.png cv_accuracy.png tier_ablation.png result.md; do
    if [ -f "$RESULTS/$f" ]; then
        echo "  OK: $RESULTS/$f"
    else
        echo "  FAIL: $RESULTS/$f が存在しない" >&2
        exit 1
    fi
done

echo "[smoke] stdout マーカー確認..."

check_marker() {
    local marker="$1"
    if echo "$OUTPUT" | grep -qF "$marker"; then
        echo "  OK: '$marker'"
    else
        echo "  FAIL: '$marker' が stdout に存在しない" >&2
        exit 1
    fi
}

check_marker "5-fold CV mean"
check_marker "Tier1"
check_marker "Tier2"
check_marker "Tier3"
check_marker "prototype (64-bit)"
check_marker "[FINAL]"

echo "[smoke] 全チェック PASS"
