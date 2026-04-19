#!/usr/bin/env bash
# E115: 多言語データセット収集 (Rust は E114 を再利用)
set -euo pipefail
ROOT=artifacts/bitrag/experiment-115
DEST=$ROOT/dataset
CLONES=$ROOT/_clones
TARGET_PER_LANG="${1:-200}"
mkdir -p "$DEST" "$CLONES"

# (lang, ext, repo, repo, ...) — 各言語小さめリポジトリを 2-3 個
declare -A REPOS
REPOS[python]="psf/requests pallets/flask pallets/click"
REPOS[javascript]="expressjs/express axios/axios chartjs/Chart.js"
REPOS[go]="gin-gonic/gin spf13/cobra urfave/cli"
REPOS[c]="antirez/redis curl/curl jqlang/jq"
declare -A EXT
EXT[python]="py"; EXT[javascript]="js"; EXT[go]="go"; EXT[c]="c"

echo "=== E115-FETCH-START ==="
echo "TARGET_PER_LANG=$TARGET_PER_LANG"

for lang in python javascript go c; do
  ext="${EXT[$lang]}"
  out="$DEST/$lang"
  mkdir -p "$out"
  count=$(ls "$out" 2>/dev/null | wc -l)
  echo ""
  echo "[$lang] 既存=$count → 目標=$TARGET_PER_LANG"
  if [ "$count" -ge "$TARGET_PER_LANG" ]; then echo "  スキップ"; continue; fi

  for repo in ${REPOS[$lang]}; do
    if [ "$count" -ge "$TARGET_PER_LANG" ]; then break; fi
    name=$(basename "$repo")
    cdir="$CLONES/${lang}_${name}"
    if [ ! -d "$cdir" ]; then
      echo "  [clone] $repo"
      git clone --depth=1 --quiet "https://github.com/$repo.git" "$cdir" 2>&1 | tail -1 || { echo "  ✗ 失敗"; continue; }
    fi
    files=$(find "$cdir" -name "*.${ext}" ! -path "*/.git/*" ! -path "*/node_modules/*" ! -path "*/test*" ! -path "*/Test*" 2>/dev/null)
    added=0
    for f in $files; do
      if [ "$count" -ge "$TARGET_PER_LANG" ]; then break; fi
      sz=$(stat -c%s "$f" 2>/dev/null || echo 0)
      if [ "$sz" -lt 200 ] || [ "$sz" -gt 102400 ]; then continue; fi
      rel=${f#$cdir/}
      safe=$(echo "${name}__${rel}" | tr '/' '_')
      cp "$f" "$out/$safe"
      count=$((count + 1)); added=$((added + 1))
    done
    echo "    → $name から $added 件 (累計 $count)"
  done
done

# Rust は E114 のデータを sym-link
RUST_OUT="$DEST/rust"
if [ ! -d "$RUST_OUT" ]; then
  mkdir -p "$RUST_OUT"
  ls artifacts/bitrag/experiment-114/dataset/batch_1 | head -$TARGET_PER_LANG | while read f; do
    cp "artifacts/bitrag/experiment-114/dataset/batch_1/$f" "$RUST_OUT/$f"
  done
  echo ""
  echo "[rust] E114 から $TARGET_PER_LANG 件コピー"
fi

echo ""
echo "=== 集計 ==="
for d in "$DEST"/*/; do
  printf "  %-12s : %d 件\n" "$(basename $d)" "$(ls $d | wc -l)"
done
echo "=== E115-FETCH-END ==="
