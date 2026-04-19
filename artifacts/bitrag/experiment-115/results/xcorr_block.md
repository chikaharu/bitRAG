# E115-XCORR-BLOCK — XCORR + IDF² × u8 ブロック行列 × clone

**モデル**:
- u8 ブロック (1024 byte/block)
- **clone trigger**: 「+1 しようとする bit のセルが既に 255 飽和」 → clone (新規空ブロック push)
- = u8 自身が「もう吸収できない」と教えるまでブロックを使い切る、完全 data-driven
- hyperparameter なし (BLOCK_CAP 廃止)
- 学習: 各 sample の bit b → block[b] += 1 (saturating u8)
- 予測: argmax_c Σ_b IDF²[b] · x[b] · (Σ_block agg_c[b]) / total_c

## 静的 80/20

- 学習: 4 ms
- 予測: 2378 μs (787 samples)
- テスト精度: **0.2848** (45/158)
- 学習精度: 0.2480 (156/629)

## ブロック構成 (静的 80/20 学習後)

| lang | samples | blocks | block毎件数 | 最終max値 |
|------|---------|--------|-------------|-----------|
| rust | 200 | 1 | [200] | 176 |
| c | 200 | 1 | [200] | 195 |
| go | 193 | 1 | [193] | 182 |
| javascript | 115 | 1 | [115] | 103 |
| python | 79 | 1 | [79] | 70 |

## 混同行列 (静的)

| true \ pred | rust | c | go | javascript | python | total |
|---|---|---|---|---|---|---|
| **rust** | 1★ | 37 | 0 | 0 | 0 | 38 |
| **c** | 0 | 44★ | 0 | 0 | 0 | 44 |
| **go** | 0 | 40 | 0★ | 0 | 0 | 40 |
| **javascript** | 1 | 24 | 0 | 0★ | 0 | 25 |
| **python** | 0 | 11 | 0 | 0 | 0★ | 11 |

## prequential

- 累計精度: **0.2785** (44/158)
- 総時間: 539 ms (3 ms/step)
- clone events: 0

| lang | acc | hits | blocks |
|------|-----|------|--------|
| rust | 0.0000 | 0/38 | 1 |
| c | 1.0000 | 44/44 | 1 |
| go | 0.0000 | 0/40 | 1 |
| javascript | 0.0000 | 0/25 | 1 |
| python | 0.0000 | 0/11 | 1 |

CSV: `xcorr_block_prequential.csv`
