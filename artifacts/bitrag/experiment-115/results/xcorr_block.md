# E115-XCORR-BLOCK — XCORR + IDF² × u8 ブロック行列 × clone

**モデル**:
- u8 ブロック (1024 byte/block)、255 サンプルで clone (新規空ブロック push)
- 学習: 各 sample の bit b → block[b] += 1 (saturating u8)
- 予測: argmax_c Σ_b IDF²[b] · x[b] · (Σ_block agg_c[b]) / total_c
- 純整数 (saturating add, popcount, XOR, ilog2)

## 静的 80/20

- 学習: 3 ms
- 予測: 2423 μs (787 samples)
- テスト精度: **0.2848** (45/158)
- 学習精度: 0.2480 (156/629)

## ブロック構成 (静的 80/20 学習後)

| lang | samples | blocks | 最終ブロック使用 |
|------|---------|--------|------------------|
| rust | 200 | 4 | 11/255 |
| c | 200 | 4 | 11/255 |
| go | 193 | 4 | 4/255 |
| javascript | 115 | 2 | 52/255 |
| python | 79 | 2 | 16/255 |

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
- 総時間: 559 ms (3 ms/step)
- clone events: 3

| lang | acc | hits | blocks |
|------|-----|------|--------|
| rust | 0.0000 | 0/38 | 4 |
| c | 1.0000 | 44/44 | 4 |
| go | 0.0000 | 0/40 | 4 |
| javascript | 0.0000 | 0/25 | 2 |
| python | 0.0000 | 0/11 | 2 |

CSV: `xcorr_block_prequential.csv`
