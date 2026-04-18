#!/usr/bin/env bash
# E93 smoke test: ビルド → 実行 → 出力ファイル存在確認 + stdout マーカー確認
# 実行: ワークスペースルートから bash artifacts/bitrag/experiment-93/smoke_test.sh

set -e

MANIFEST="artifacts/bitrag/experiment-93/Cargo.toml"
BIN="artifacts/bitrag/experiment-93/target/release/e93_incremental"
RESULTS="artifacts/bitrag/experiment-93/results"

echo "[smoke] ビルド..."
cargo build --manifest-path "$MANIFEST" --release

echo "[smoke] 実行..."
OUTPUT="$("$BIN" 2>&1)"
echo "$OUTPUT"

echo "[smoke] 出力ファイル確認..."
for f in diff.patch REVIEW.md compile_pass_rate.tsv result.md; do
    if [ -f "$RESULTS/$f" ]; then
        echo "  OK: $RESULTS/$f"
    else
        echo "  FAIL: $RESULTS/$f が存在しない" >&2
        exit 1
    fi
done

echo "[smoke] stdout マーカー確認..."
check_marker() {
    if echo "$OUTPUT" | grep -qF "$1"; then
        echo "  OK: '$1'"
    else
        echo "  FAIL: '$1' が stdout に存在しない" >&2
        exit 1
    fi
}

check_marker "Equivalence assertion"
check_marker "IDF² match:"
check_marker "XCORR match: 64/64 shifts"
check_marker "Throughput:"
check_marker "pass-class: ok="
check_marker "fail-class: fail="
check_marker "fix-oracle ranking:"
check_marker "[FINAL]"

echo "[smoke] 全チェック PASS"
