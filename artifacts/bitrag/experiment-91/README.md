# Experiment 91: CyclicGoldBitTree (E91-CGBT)

LLM-less な Rust コンパイルエラー分類実験。float 禁止・ハイパーパラメータ禁止の制約下で
GOLD 系列 + XOR バタフライ集約 + 整数化分類器による pass/fail 判定を行う。

## ビルドと実行

**重要**: 実行はワークスペースルートから行う。データセットパスが相対パスで `artifacts/bitrag/dataset-rustc-ui/` を指すため、
`experiment-91` ディレクトリに `cd` した状態で実行するとパスが解決されない。

```bash
# ワークスペースルートで実行
cargo build --manifest-path artifacts/bitrag/experiment-91/Cargo.toml --release
artifacts/bitrag/experiment-91/target/release/e91_cgbt
```

または `pnpm` 経由でビルド後に実行する場合：

```bash
cargo build --manifest-path artifacts/bitrag/experiment-91/Cargo.toml --release && \
  artifacts/bitrag/experiment-91/target/release/e91_cgbt
```

データセット `artifacts/bitrag/dataset-rustc-ui/` の `pass/` 20件・`fail/` 20件を読み込む。

## 期待される出力

実行後、以下のファイルが `results/` に生成される：

| ファイル | 内容 |
|---------|------|
| `heatmap.png` | depth × criteria 平均値ヒートマップ (pass vs fail) |
| `root_sample.png` | 根サンプル (GF(2) シンドローム) 64 bit 可視化 |
| `rf_accuracy.png` | 7-seed RF 精度棒グラフ (sep stump / per-depth Gini / 多数決) |
| `result.md` | 全指標の詳細レポート (GOLD自己相関・分割結果・精度) |

標準出力には以下の形式でステップ進行と精度が表示される：

```
[Step 1] GOLD 系列生成...
  degree=10 (L=1023): peak=1023 sidelobe_max=1 PSR×10=10230 [AC-GATE-OK]
[Step 6] syndrome 統計...
  pass XOR prototype (64-bit): 0101...
  pass XOR prototype syndrome: 32
  fail XOR prototype (64-bit): 1010...
  fail XOR prototype syndrome: 30
  prototype XOR Hamming distance: N
[Step 5] ランダムフォレスト (7 seed)...
  seed 0 (decimation=2): sep[d6/Gini]=65%  gini[d2/Gini]=70%
  ...
  多数決 (stump) acc=67%  多数決 (per-depth Gini) acc=70%
========================================================================
E91-CGBT 完了  最良 sep-stump 分割: d6/Gini
主要分類器 (per-depth Gini 多段階) 多数決精度: 70%  [FINAL]
比較 sep-stump 多数決精度: 67%
```

## 分類器設計

### 主要分類器 (per-depth Gini 多段階) — FINAL

RF の各 seed では **`classify_gini_multidepth`** を主要分類器として採用している。
各深度 d (d=0..=DEPTH) で `gini_gain_at_depth()` を呼び出し、
その深度で Gini 利得が最大となる分割を選択する。
DEPTH+1 深度の予測を多数決して最終ラベルを決定する。

7-seed RF 多数決精度 (per-depth Gini): **70% [FINAL]**

### 比較用実装 (sep-stump)

`gini_gain_best_split` / `classify_gini` は `#[allow(dead_code)]` で参照実装として保持。
単一分割 Gini stump の 7-seed 多数決精度は 67% (比較値)。

### 基準実装の近似

| 基準 | 実装 | 備考 |
|------|------|------|
| EntrEst | `popcount(w ^ w.rotate_right(1))` | ビット遷移数近似 (Shannon log 不使用, float 禁止のため) |
| Sort16 | `popcount(w >> 48)` | MBS 上位 16bit 密度 (explicit top-k ビット位置ではない) |
| Gini | `mean(2p(64-p))` where `p=popcount(w)` | 整数化 Gini 不純度代理 |

### 入力上限

N_LEAVES=256 × 8 B = **最大 2048 バイト** でトランケート。
それ以上の入力は先頭 2048 バイトのみ使用。短い場合は 0 パディング。

## 仕様との乖離 (Implementation Deviations)

本実験は float 禁止・整数演算のみという制約下での代替実装を含む。
以下の表は理論的仕様と実際の実装の乖離を明示する。

| 仕様項目 | 理論的定義 | 実際の実装 | 制約 |
|---------|-----------|-----------|------|
| エントロピー基準 (EntrEst) | Shannon 情報量 H = -Σ p log₂ p | ビット遷移数 `popcount(w ^ w.rotate_right(1))` | log 計算 = float 必要 |
| ソート統計 (Sort16) | top-k ビット位置の明示的抽出 | 上位 16bit 密度 `popcount(w >> 48)` | sort = O(n log n), 複雑 |
| 分類器方針 | root-only シンドローム判定 | per-depth Gini 多段階投票 (DEPTH+1 深度) | root-only は精度不足 |
| 入力処理 | 任意長バイト列 | 先頭 2048 バイトに truncate (N_LEAVES=256 × 8 B) | 木サイズ固定 |

## Smoke テスト

```bash
# ワークスペースルートから
bash artifacts/bitrag/experiment-91/smoke_test.sh
```
