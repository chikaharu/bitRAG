# E177 結果サマリ — Mixture NDOC 臨界点の特定

## 実行
- 3 コーパス × NDOC ∈ {13,14,15,16,17,18,19} を 1 単位刻みで sweep
- 各 (corpus, NDOC) で AAᵀ mod 2 の rank, det 奇偶, popcount min/max を計測
- すべての NDOC で `cargo build --release` は pass (詳細は `results/sweep.txt`)

## マトリクス (✓ = AAᵀ mod 2 非特異 = rank=NDOC)

```
corpus\NDOC   13   14   15   16   17   18   19
law            ✓    ✓    ✗    ✗    ✗    ✓    ✓
rust           ✗    ✗    ✓    ✓    ✗    ✗    ✗
mixture        ✓    ✗    ✓    ✗    ✓    ✓    ✗
```

## rank(AAᵀ mod 2)

```
corpus\NDOC   13   14   15   16   17   18   19
law           13   14   13   15   16   18   19
rust          12   12   15   16   16   17   17
mixture       13   12   15   15   17   18   18
```

## 「初めて非特異化した NDOC」 (= 単純な NDOC*)

- law:     NDOC = 13
- rust:    NDOC = 15
- mixture: NDOC = 13

## 知見
- E174c で示唆された「Mixture: NDOC ∈ {4,12} 特異 / {20,32} 非特異」は
  単調なしきい値ではなく, 13–19 の範囲で **✓✗の振動** が観測された
  (mixture: ✓✗✓✗✓✓✗).
- law / rust 単独でも同様に振動し, NDOC* は単一の臨界点ではなく
  rank 欠落量がパリティ的な不整合 (popcount and_pop の mod 2 が
  特定 NDOC で線形依存を作る) によって決まることが示唆される.
- popcount min/max は NDOC が増えるほど seg_w が縮小し, popcount が
  単調減少する (例: mixture: 13→18 で pop_max 19828→17239), が
  rank との単純相関は確認できない.

## Out of scope (次タスクへ繰り越し)
- 経験式 (NDOC*, seg_w, popcount からの予測式)
- ℤ Smith 標準形 / bigint det
- recall / retrieval 評価

## ファイル
- `src/main.rs` — F2 ガウス消去で AAᵀ mod 2 の rank を計算
- `sweep.sh` — NDOC sed-replace + cargo build + 3 コーパス run
- `results/sweep.txt` — 全 build / run の生ログ
- `results/summary.txt` — マトリクス + rank + NDOC*
- `results/raw.tsv` — `(corpus, NDOC, rank, mark)` の TSV
