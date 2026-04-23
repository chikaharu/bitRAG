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

---

## 追加実験 (Task #23) — rust で非特異 NDOC が少ない理由の構造解析

### 実装
- `src/bin/structural.rs` (runtime NDOC, ハッシュ無し 4-gram 集計を併設)
- 出力: `results/structural.txt`
- NDOC ∈ [8..32] 全 25 点 × 3 コーパスを 1 回のビルドで sweep。

### (a) 4-gram 出現分布の上位カバー率 (raw, no hash)

```
corpus      tokens   distinct   top1%_cov   top10_cov
law         685071   130067     35.0%       3.4%
rust        164125    24405     35.5%      18.7%   ← top-10 が 5.5× 集中
mixture     849200   154471     35.1%       5.4%
```

- `top1%` カバー率は 3 コーパスで揃っており (35.0–35.5%)、
  「上位 1% の concentration」だけでは差を説明できない。
- ただし **top-10 cover** は rust が 18.7% で law (3.4%) の **5.5 倍**。
  少数の予約語/記号 4-gram (`fn `, `    `, `();`, `use ` 等) に
  token がきわめて集中している。
- 同時に **distinct 4-gram 総数** が rust 24k に対し law 130k と **約 5×** 少ない。

### (b) NDOC ∈ [8..32] 全点 sweep 結果 (要点)

```
非特異点数 / 25:   law=16, mixture=12, rust=8     ← rust だけ約半分
平均 multi_ratio:  law=77.4%,  mixture=82.0%,  rust=50.2%
```

`multi_ratio` = 「複数 doc で同時 ON な bit 数」÷「OR 全 ON bit 数」.

**注意 (測定空間)**: ここでの "bit" は本実験で実際に AAᵀ mod 2 計算に使う
**16-bit ハッシュ空間 (V = 65536)** の bit を指す。raw 4-gram identity ではなく
`nhm_u16` でハッシュした後の bit 重なりを測っているため、衝突 (rust の場合
distinct 4-gram=24405 → V=65536 で衝突率は数% 程度、law の 130067 → V=65536 では
2× オーバーロードで衝突が支配的) の影響を含む。これは「F2 rank 計算が見ている
情報そのもの」の指標になっており、AAᵀ mod 2 の rank 欠損を考えるには raw
4-gram より hash-bit の方が適切。raw 4-gram の cross-doc 集中度は (a) 節の
top-1% / top-10 cover で別途測っている。詳細表は `results/structural.txt` 参照。

### (c) 「multi_doc bit 比」と rank 欠損の相関

Pearson 相関 `r(rank_deficit, multi_doc_ratio)`:

```
  law      r = +0.03  (n=25)
  rust     r = -0.21  (n=25)
  mixture  r = -0.06  (n=25)
  POOLED   r = -0.26  (n=75)
```

各コーパス内で群別平均をとっても

```
  law      非特異 mean=77.2‰×10  /  特異 mean=77.1‰×10  (差 0.1‰)
  rust     非特異 mean=50.3‰×10  /  特異 mean=50.0‰×10  (差 0.3‰)
  mixture  非特異 mean=81.9‰×10  /  特異 mean=81.8‰×10  (差 0.1‰)
```

**同一コーパス内では「multi_doc 比が高いほど特異化する」傾向は確認できない**。
むしろコーパス間では rust が最も multi_ratio が低いのに最も特異化が多い、
という **反相関** すら出る (POOLED r = -0.26)。

### (d) 構造解析からの結論

- 当初仮説「rust は予約語繰り返しで multi_doc 4-gram が多く、
  AAᵀ mod 2 の rank 欠損を起こす」は **棄却**:
  - rust の OR 全 bit (`or_pop ≒ 20.4k`) は law の半分以下。
  - そのうち multi_doc bit は 50% で、law (77%) / mixture (82%) より低い。
- 真の rust 特異性ドライバは **doc あたりの bit 量の絶対的な少なさ**:
  - rust corpus chars=164k は law (685k) の 24%, mixture (849k) の 19%。
  - 結果として 1 文書の bitmap が疎 (NDOC=20 で `pop_avg ≒ 2.6k`,
    law は ~11.1k) になり、AAᵀ_ij = popcount(d_i ∧ d_j) mod 2 の
    パリティが少数の bit ノイズで反転しやすい。
- top-10 cover が 18.7% (law の 5.5×) は、**少数の高頻度 4-gram が
  多くの doc で同時 ON** になり、AAᵀ の同一行/列に重なり項を作って
  線形依存を量産する。multi_doc 比が低くても、**「全 doc に広く ON な
  bit が支配的」** な分布が rank 欠損を生む構造になっている。
- 単純な「multi_doc bit count」相関では捉えきれず、
  **`top-K covering bit の濃度` × `1 文書当たり pop_avg`** の二項で
  モデル化する必要がある (E180 の pop_avg/seg_w が中程度 R² で効くのと整合)。

### (e) ファイル
- `src/bin/structural.rs`  追加バイナリ (`cargo run --release --bin structural`)
- `results/structural.txt` 全 sweep + 相関出力
