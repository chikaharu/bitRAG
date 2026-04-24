#!/usr/bin/env bash
# corpus-rust-10k: GitHub から 10000 件の Rust ファイルを収集
#
# 使い方:
#   bash artifacts/bitrag/corpus-rust-10k/fetch.sh
#
# 出力: artifacts/bitrag/corpus-rust-10k/dataset/<repo>__<path>.rs
#       artifacts/bitrag/corpus-rust-10k/index.tsv  (ファイルごと: repo, path, size)
#       artifacts/bitrag/corpus-rust-10k/logs/fetch.log
#
# 認証不要: git clone --depth=1。レート制限なし。
# clone は ./clones/<repo_basename>/ に置かれ、抽出後そのまま残す (再実行高速化)。
# 必要なら手動で rm -rf clones/ で削除。

set -uo pipefail
cd "$(dirname "$0")"

# 存在しないリポジトリで replit-git-askpass がハングするのを防止
export GIT_TERMINAL_PROMPT=0
export GIT_ASKPASS=/bin/true
export GCM_INTERACTIVE=Never
unset SSH_ASKPASS

TARGET=10000
DEST=dataset
CLONES=clones
LOG=logs/fetch.log
INDEX=index.tsv
mkdir -p "$DEST" "$CLONES" logs
: > "$LOG"
: > "$INDEX"
echo -e "repo\tpath\tsize_bytes\tcount" >> "$INDEX"

# 大規模 Rust リポジトリ (約 60 件)
# 各リポジトリは 100〜3000 個の .rs を含む。重複排除して 10000 を狙う。
REPOS=(
  # コア (compiler / tooling)
  "rust-lang/cargo" "rust-lang/rust-clippy" "rust-lang/rustlings"
  "rust-lang/rust-analyzer" "rust-lang/regex" "rust-lang/rust-bindgen"
  "rust-lang/mdBook" "rust-lang/rustup"
  # CLI
  "BurntSushi/ripgrep" "sharkdp/bat" "sharkdp/fd" "sharkdp/hyperfine"
  "ogham/exa" "eza-community/eza" "ClementTsang/bottom"
  "dust-cli/dust" "dalance/procs" "rust-net/dust"
  "starship/starship" "zellij-org/zellij" "ajeetdsouza/zoxide"
  # ネットワーク / サーバ
  "tokio-rs/tokio" "tokio-rs/axum" "hyperium/hyper"
  "actix/actix-web" "rwf2/Rocket" "seanmonstar/reqwest"
  "ekzhang/bore"
  # データ / 解析
  "pola-rs/polars" "apache/datafusion" "vectordotdev/vector"
  "tantivy-search/tantivy" "meilisearch/meilisearch"
  # エディタ / 端末
  "alacritty/alacritty" "helix-editor/helix" "lapce/lapce"
  "wez/wezterm" "neovide/neovide" "nushell/nushell"
  # ブロックチェーン / 暗号
  "paritytech/polkadot-sdk" "MystenLabs/sui" "near/nearcore"
  "matter-labs/zksync-era" "tikv/tikv" "foundry-rs/foundry"
  # ゲーム / グラフィック
  "bevyengine/bevy" "gfx-rs/wgpu" "FyroxEngine/Fyrox"
  # ML
  "huggingface/candle" "tracel-ai/burn"
  # ビルド / DevOps
  "casey/just" "mozilla/sccache" "rustdesk/rustdesk"
  # Web フレームワーク / WASM
  "denoland/deno" "swc-project/swc"
  # サーバライブラリ
  "serde-rs/serde" "rayon-rs/rayon" "clap-rs/clap"
  "diesel-rs/diesel" "launchbadge/sqlx"
  # その他大規模
  "facebook/sapling" "qdrant/qdrant"
)

echo "=== corpus-rust-10k FETCH START ===" | tee -a "$LOG"
echo "TARGET=$TARGET REPOS=${#REPOS[@]}" | tee -a "$LOG"
echo "" | tee -a "$LOG"

count=0
repo_idx=0
total_repos=${#REPOS[@]}

for repo in "${REPOS[@]}"; do
  repo_idx=$((repo_idx + 1))
  if [ "$count" -ge "$TARGET" ]; then
    echo "[done] target $TARGET reached" | tee -a "$LOG"
    break
  fi

  name=$(echo "$repo" | tr '/' '_')
  clone_dir="$CLONES/$name"

  if [ ! -d "$clone_dir/.git" ]; then
    rm -rf "$clone_dir"
    echo "[$repo_idx/$total_repos] clone $repo (count=$count/$TARGET)" | tee -a "$LOG"
    if ! timeout 180 git clone --depth=1 --quiet --filter=blob:none \
         "https://github.com/$repo.git" "$clone_dir" 2>>"$LOG"; then
      echo "  ✗ clone fail (timeout or error)" | tee -a "$LOG"
      rm -rf "$clone_dir"
      continue
    fi
    # blobless clone では .rs を読むのに blob 取得が必要 → checkout で fetch
    (cd "$clone_dir" && git checkout HEAD -- . 2>>"../../$LOG" || true)
  else
    echo "[$repo_idx/$total_repos] cache $repo (count=$count/$TARGET)" | tee -a "$LOG"
  fi

  added=0
  while IFS= read -r f; do
    if [ "$count" -ge "$TARGET" ]; then break; fi
    sz=$(stat -c%s "$f" 2>/dev/null || echo 0)
    if [ "$sz" -lt 200 ] || [ "$sz" -gt 102400 ]; then continue; fi
    rel=${f#$clone_dir/}
    safe=$(echo "${name}__${rel}" | tr '/' '_' | tr -d ' ')
    # ファイル名長制限 (255 byte)
    if [ ${#safe} -gt 240 ]; then
      safe=$(echo -n "$safe" | tail -c 240)
    fi
    if [ -e "$DEST/$safe" ]; then continue; fi
    cp "$f" "$DEST/$safe"
    count=$((count + 1))
    added=$((added + 1))
    echo -e "$repo\t$rel\t$sz\t$count" >> "$INDEX"
  done < <(find "$clone_dir" -name "*.rs" \
            ! -path "*/target/*" ! -path "*/.git/*" \
            ! -path "*/build/*" ! -path "*/dist/*" 2>/dev/null)

  echo "  → added $added (total $count/$TARGET)" | tee -a "$LOG"

  # 進捗を 5 リポジトリごとにファイル数で確認
  if [ $((repo_idx % 5)) -eq 0 ]; then
    actual=$(ls "$DEST" 2>/dev/null | wc -l)
    echo "  [progress] disk file count = $actual" | tee -a "$LOG"
  fi
done

actual=$(ls "$DEST" 2>/dev/null | wc -l)
sz=$(du -sh "$DEST" 2>/dev/null | awk '{print $1}')
clone_sz=$(du -sh "$CLONES" 2>/dev/null | awk '{print $1}')

echo "" | tee -a "$LOG"
echo "=== summary ===" | tee -a "$LOG"
echo "  files collected   : $count" | tee -a "$LOG"
echo "  files on disk     : $actual" | tee -a "$LOG"
echo "  dataset size      : $sz" | tee -a "$LOG"
echo "  clones cache size : $clone_sz" | tee -a "$LOG"
echo "  index             : $INDEX ($(wc -l < "$INDEX") lines)" | tee -a "$LOG"
echo "=== corpus-rust-10k FETCH END ===" | tee -a "$LOG"
