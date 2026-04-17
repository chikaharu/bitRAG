#!/usr/bin/env bash
# LKML 系公開ミラー (spinics.net) から本文を取得し、
# 平文 HTML を一切ディスクに書かずに e82 ingest-stdin へ直結パイプする。
# urls.txt は msg ID のみで PII を含まない。
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/release/e82"
N=${1:-80}
[ -x "$BIN" ] || { echo "build first: cargo build --release"; exit 1; }
mkdir -p "$ROOT/raw"

# index ページから msg ID 抽出 (PII なし)
URLS=$(curl -sA "BitRAG-research/1.0" --max-time 15 \
  "https://www.spinics.net/lists/kernel/" \
  | grep -oE 'href="msg[0-9]+\.html"' \
  | sed 's/href="//; s/"//' | head -"$N")

i=0
for u in $URLS; do
  i=$((i+1))
  full="https://www.spinics.net/lists/kernel/$u"
  # 平文 HTML はファイルに残さない: curl -> 標準出力 -> e82 ingest-stdin
  curl -sA "BitRAG-research/1.0" --max-time 8 "$full" \
    | "$BIN" ingest-stdin "$i" "$full" || true
done
echo "anonymized: $(ls "$ROOT/raw" 2>/dev/null | wc -l) files"
