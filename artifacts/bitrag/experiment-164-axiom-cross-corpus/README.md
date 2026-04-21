# E164: A6/A7/A8 反証ベンチ on 新コーパス (英語文学)

## 目的

`THEORY_FORMALIZATION.md §6.2` で提案した追加公理候補:

- **A6 (測度有界性)**  μ_top60% / μ_total ≥ 60%
- **A7 (tropical rank 支配)**  AND popcount 行列の tropical SVD k=8 で argmax 復元率 ≥ 80% (= Rust 87% パターン)
- **A8 (Gram 第一固有方向支配)**  σ_1²(BB^T) / Σ σ_j² ≥ 60%

これらは 3 コーパス (法律・Rust・混合) の観察に基づくため、**別ドメイン 1 つを
追加して同じ計算を回し、公理として一般化できるか反証できるか** を確認する。

## 新コーパス

- パス: `artifacts/bitrag/corpora/english_pride_prejudice.txt`
- 出典: Project Gutenberg #1342 (Jane Austen, *Pride and Prejudice*) の本文 (header/footer 除去, 先頭 700,000 byte)
- サイズ: 700,000 byte (≤ 1 MB)
- 文字数 (chars): 691,294
- ドメイン: 英語文学 (法律 / Rust とは語彙・文法・記号集合が大きく異なる)

## 走行

```bash
bash run.sh
# → results/result.txt
```

ビルドは `cargo build --release`。`f32`/`f64` の混入は run.sh 冒頭の grep で
ビルド前に検出して fail させる (浮動小数禁止)。

## アルゴリズム vendoring 元

- 整数 Power Iteration on Gram: `experiment-163a-int-power-iter/src/main.rs`
- Tropical SVD (greedy rank-1 deflation): `experiment-163d-tropical-svd/src/main.rs`

新コーパス 1 本に絞って結果を 1 ファイルに統合し、A6/A7/A8 の verdict
(PASS / FAIL → 反証) と既存 3 コーパスとの比較表を出力する。

## 結果サマリ

| コーパス             | σ_1²/Σ G_doc | σ_1²/Σ G_idf | tropical k=8 AND top-1 |
|----------------------|--------------|--------------|------------------------|
| 法律 6 法 (既存)     | 93.48%       | 76.56%       | 37%                    |
| GitHub Rust (既存)   | (未集計)     | (未集計)     | 87%                    |
| 混合 (既存)          | (未集計)     | (未集計)     | 50%                    |
| **English P&P (新)** | **99.10%**   | **91.32%**   | **12%**                |

| 公理 | 予測 | English での実測 | 判定 |
|------|------|------------------|------|
| A6   | μ_top60% / μ_total ≥ 60% | **88.97%**     | **PASS** (4 コーパス目で再現) |
| A7   | tropical k=8 top-1 ≥ 80% | **12%**        | **FAIL → A7 反証** |
| A8   | σ_1²/Σ ≥ 60%             | G_doc 99.10%, G_idf 91.32% | **PASS** (むしろ更に強い) |

## 解釈

- **A8 は強化された**: 英語文学では σ_1²/Σ が 99% に達し、第一固有方向支配は
  3 コーパスより更に顕著。E161 12.5% 壁の理論的根拠が一段固まる。
- **A6 は再現**: μ_top60% / μ_total = 88.97% で 4 コーパス全てが ≥ 60% を満たす。
  測度有界性 (の運用化) は公理化に耐える可能性が増した。
- **A7 は反証された**: 英語文学での tropical k=8 AND argmax 復元率は 12%
  (= 1/NSEG の一様ベースライン水準) で、Rust の 87% パターンは
  **コーパス依存の特異現象** であることが示された。すなわち A7
  「tropical rank 支配は語彙均質性に支配される」という主張のうち、
  「常に支配する」と読める公理化は誤りで、Rust のような **語彙均質性の
  高い** コーパスでのみ成立する **条件付き定理** に格下げするのが妥当。

## 副次観察

- 英語 P&P の leaves popcount は [14747, 13541, 13003, 13132, 13217, 13004,
  13253, 13207] と極めて均一。これは法律 (max/min ≈ 1.39) や Rust
  (max/min ≈ 1.32) より均一だが、**それでも A7 は FAIL** したため、
  popcount 均一性は tropical 復元の十分条件ではない。
- σ_1²/Σ が 99% という極端な集中は、英語の n-gram (4-char) が日常語彙に
  強く集中する性質 (Zipf) と整合的。

## 反映先

- `THEORY_FORMALIZATION.md §6.2` 末尾に「実証 / 反証」段落を追記済み。
