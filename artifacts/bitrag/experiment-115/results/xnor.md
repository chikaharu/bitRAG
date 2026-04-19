# E115-XNOR — ビットプロトタイプ + XNOR·popcount 分類

**モデル**:
- 学習: 各クラス c のプロトタイプ P_c[b] = 1 iff (bit b の majority vote in class c)
- 予測: pred = argmax_c popcount(NOT(x XOR P_c))  (= 最近傍 Hamming)
- 純整数演算 (加算 / XOR / popcount のみ), float なし, hyperparam なし

## 静的 80/20

- 学習時間: 1461 μs
- テスト精度: **0.4367** (69/158)
- 学習精度: 0.4070 (256/629)

## 混同行列

| true \ pred | rust | c | go | javascript | python | total |
|---|---|---|---|---|---|---|
| **rust** | 3★ | 18 | 0 | 15 | 2 | 38 |
| **c** | 3 | 29★ | 0 | 12 | 0 | 44 |
| **go** | 2 | 15 | 16★ | 7 | 0 | 40 |
| **javascript** | 2 | 2 | 0 | 21★ | 0 | 25 |
| **python** | 0 | 4 | 1 | 6 | 0★ | 11 |

## prequential

- 累計精度: **0.4241** (67/158)
- 総処理: 513 ms (3246 μs/step)

| lang | acc | hits |
|------|-----|------|
| rust | 0.1316 | 5/38 |
| c | 0.6136 | 27/44 |
| go | 0.3500 | 14/40 |
| javascript | 0.8400 | 21/25 |
| python | 0.0000 | 0/11 |

CSV: `xnor_prequential.csv`
