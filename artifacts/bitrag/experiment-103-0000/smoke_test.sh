#!/usr/bin/env bash
# E103-0000 smoke test: ビルド → 実行 → 出力ファイル / rustc 通過件数の確認
# 実行: ワークスペースルートから bash artifacts/bitrag/experiment-103-0000/smoke_test.sh

set -e

MANIFEST="artifacts/bitrag/experiment-103-0000/Cargo.toml"
BIN="artifacts/bitrag/experiment-103-0000/target/release/e103_0000_synth"
RESULTS="artifacts/bitrag/experiment-103-0000/results"

echo "[smoke] ビルド..."
cargo build --manifest-path "$MANIFEST" --release

echo "[smoke] 実行..."
OUTPUT="$("$BIN" 2>&1)"
echo "$OUTPUT"

echo "[smoke] 出力ファイル確認..."
for f in result.md synth_log.tsv; do
    if [ -f "$RESULTS/$f" ]; then
        echo "  OK: $RESULTS/$f"
    else
        echo "  FAIL: $RESULTS/$f が存在しない" >&2
        exit 1
    fi
done

echo "[smoke] 合成済み Rust ソース確認..."
n_rs=$(ls "$RESULTS"/synth_*.rs 2>/dev/null | wc -l)
if [ "$n_rs" -lt 1 ]; then
    echo "  FAIL: synth_*.rs が生成されていない" >&2
    exit 1
fi
echo "  OK: 合成 .rs ファイル数 = $n_rs"

echo "[smoke] stdout マーカー確認..."
check_marker() {
    if echo "$OUTPUT" | grep -qF "$1"; then
        echo "  OK: '$1'"
    else
        echo "  FAIL: '$1' が stdout に存在しない" >&2
        exit 1
    fi
}
check_marker "[E103-0000] loading corpus"
check_marker "[E103-0000] corpus snippets:"
check_marker "[E103-0000] vocab:"
check_marker "[E103-0000 FINAL] rustc-pass"

echo "[smoke] rustc 通過件数確認..."
PASS_LINE=$(echo "$OUTPUT" | grep "\[E103-0000 FINAL\]" || true)
PASS_NUM=$(echo "$PASS_LINE" | sed -E 's/.*rustc-pass ([0-9]+) \/ ([0-9]+).*/\1/')
TOTAL_NUM=$(echo "$PASS_LINE" | sed -E 's/.*rustc-pass ([0-9]+) \/ ([0-9]+).*/\2/')
if [ -z "$PASS_NUM" ] || [ "$PASS_NUM" -lt 1 ]; then
    echo "  FAIL: rustc 通過件数が 0 (= 合成失敗)" >&2
    exit 1
fi
echo "  OK: rustc 通過 $PASS_NUM / $TOTAL_NUM"

echo "[smoke] 全チェック PASS"
