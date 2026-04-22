#!/usr/bin/env bash
# E200 事前ガード + ビルド + smoke
set -euo pipefail

cd "$(dirname "$0")"

# 公理 A0: f32/f64 禁止チェック (// 始まりの行コメントは除外)
if grep -RInE '\bf32\b|\bf64\b' src/ | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' ; then
    echo "[A0 violation] f32/f64 detected in src/" >&2
    exit 2
fi

# ASCII path 強制 (実験ディレクトリ自身は ASCII)
case "$PWD" in
    *[!\ -~]*) echo "[ASCII] non-ASCII path: $PWD" >&2; exit 3;;
esac

cargo build --release --quiet
cargo test  --release --quiet
./target/release/e200_six_conditions | tee results/M1_dummy_smoke.tsv
