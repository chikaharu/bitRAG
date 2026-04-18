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
| `rf_accuracy.png` | 7-seed RF 精度棒グラフ (sep stump / Gini stump / 多数決) |
| `result.md` | 全指標の詳細レポート (GOLD自己相関・分割結果・精度) |

標準出力には以下の形式でステップ進行と精度が表示される：

```
[Step 1] GOLD 系列生成...
  degree=10 (L=1023): peak=1023 sidelobe_max=... PSR×10=...
[Step 5] ランダムフォレスト (7 seed)...
  seed 0 (phase=0): sep[d7 Gini]=65%  gini[d2 Gini]=70%
  ...
  多数決 (stump) acc=70%  多数決 (per-depth) acc=70%
E91-CGBT 完了  最良分割: d7/Gini 多数決精度: 70%
```

## 分類器設計の選択

RF の各 seed では **単一分割 Gini stump** (`gini_gain_best_split`) を採用している。
多段階 per-depth 分類器 (`classify_multidepth`) は参照実装として保持されているが、
N=40 の小規模データでは多段階投票が過学習に近い振る舞いを示したため、
単純な単一 Gini stump + 7-seed 多数決を主要分類器として選択した。
