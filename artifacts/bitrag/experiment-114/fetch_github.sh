#!/usr/bin/env bash
# E114: GitHub から Rust ファイルを 1000 件単位で収集
#
# 使い方:
#   bash fetch_github.sh [BATCH] [TARGET_COUNT]
#     BATCH        : バッチ番号 (default 1)
#     TARGET_COUNT : 1バッチあたりの目標ファイル数 (default 1000)
#
# 認証不要: git clone --depth=1 でレート制限なし
#
# 収集先: artifacts/bitrag/experiment-114/dataset/batch_<N>/

set -euo pipefail
BATCH="${1:-1}"
TARGET="${2:-1000}"

ROOT=artifacts/bitrag/experiment-114
DEST=$ROOT/dataset/batch_${BATCH}
CLONES=$ROOT/dataset/_clones
mkdir -p "$DEST" "$CLONES"

# バッチごとの取得対象 (有名 Rust リポジトリ)
# 各リポジトリから src/**/*.rs を抽出。1ファイル ≈ 100-1000 行。
# 重複防止のため batch ごとにリポジトリを変える。
case "$BATCH" in
  1) REPOS=("rust-lang/cargo" "BurntSushi/ripgrep" "sharkdp/bat" "sharkdp/fd" "denoland/deno") ;;
  2) REPOS=("tokio-rs/tokio" "rust-lang/regex" "serde-rs/serde" "rayon-rs/rayon" "clap-rs/clap") ;;
  3) REPOS=("hyperium/hyper" "tokio-rs/axum" "rust-lang/rust-clippy" "rust-analyzer/rust-analyzer" "starship/starship") ;;
  4) REPOS=("alacritty/alacritty" "helix-editor/helix" "lapce/lapce" "wez/wezterm" "neovide/neovide") ;;
  5) REPOS=("paritytech/substrate" "MystenLabs/sui" "solana-labs/solana" "near/nearcore" "matter-labs/zksync-era") ;;
  *) echo "未定義 BATCH=$BATCH (1..5 のみ対応)"; exit 1 ;;
esac

echo "=== E114-FETCH-START ==="
echo "BATCH=$BATCH  TARGET=$TARGET"
echo "対象リポジトリ: ${REPOS[*]}"
echo ""

count=0
for repo in "${REPOS[@]}"; do
  if [ "$count" -ge "$TARGET" ]; then break; fi

  name=$(basename "$repo")
  clone_dir="$CLONES/$name"

  if [ ! -d "$clone_dir" ]; then
    echo "[clone] $repo (depth=1)"
    if ! git clone --depth=1 --quiet "https://github.com/$repo.git" "$clone_dir" 2>&1 | tail -2; then
      echo "  ✗ clone 失敗、スキップ"
      continue
    fi
  else
    echo "[cache] $repo は既存"
  fi

  # *.rs を全取得 (target/, .git/ のみ除外)
  files=$(find "$clone_dir" -name "*.rs" \
            ! -path "*/target/*" ! -path "*/.git/*" 2>/dev/null)

  added=0
  for f in $files; do
    if [ "$count" -ge "$TARGET" ]; then break; fi
    # ファイルサイズ制限: 100B-100KB (極端なものを除外)
    sz=$(stat -c%s "$f" 2>/dev/null || echo 0)
    if [ "$sz" -lt 100 ] || [ "$sz" -gt 102400 ]; then continue; fi
    # 一意な名前: <repo>__<相対パス>.rs (パス区切りを __ に)
    rel=${f#$clone_dir/}
    safe=$(echo "${name}__${rel}" | tr '/' '_')
    cp "$f" "$DEST/$safe"
    count=$((count + 1))
    added=$((added + 1))
  done
  echo "  → $name から $added 件 (累計 $count/$TARGET)"
done

echo ""
echo "=== 集計 ==="
echo "BATCH $BATCH 収集ファイル数: $count"
ls "$DEST" | wc -l | awk '{print "実ファイル数:", $1}'
du -sh "$DEST" | awk '{print "サイズ:", $1}'
echo "=== E114-FETCH-END ==="
