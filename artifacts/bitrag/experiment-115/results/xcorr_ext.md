# E115-XCORR-EXT — 完全展開行列で IDF² / XCORR 拡張

- データ: 787 件 (train=629, test=158)
- 学習 (4 変種重み構築): 1 ms

## 4 変種比較

| 変種 | テスト精度 | 予測時間 |
|------|-----------|---------|
| A. baseline (global IDF² × col-sum) | **0.2848** (45/158) | 581 μs |
| B. per-class IDF²_c × col-sum_c | **0.1456** (23/158) | 528 μs |
| C. discriminative w_c × col-sum_c | **0.2785** (44/158) | 521 μs |
| D. NN-XCORR (top-5 popcount) | **0.2405** (38/158) | 1646 μs |

## A. baseline (global IDF² × col-sum) 混同行列

| true \ pred | rust | c | go | javascript | python |
|---|---|---|---|---|---|
| **rust** | 1★ | 37 | 0 | 0 | 0 |
| **c** | 0 | 44★ | 0 | 0 | 0 |
| **go** | 0 | 40 | 0★ | 0 | 0 |
| **javascript** | 1 | 24 | 0 | 0★ | 0 |
| **python** | 0 | 11 | 0 | 0 | 0★ |

## B. per-class IDF²_c × col-sum_c 混同行列

| true \ pred | rust | c | go | javascript | python |
|---|---|---|---|---|---|
| **rust** | 0★ | 0 | 0 | 38 | 0 |
| **c** | 0 | 0★ | 0 | 44 | 0 |
| **go** | 0 | 0 | 0★ | 40 | 0 |
| **javascript** | 0 | 0 | 2 | 23★ | 0 |
| **python** | 0 | 0 | 0 | 11 | 0★ |

## C. discriminative w_c × col-sum_c 混同行列

| true \ pred | rust | c | go | javascript | python |
|---|---|---|---|---|---|
| **rust** | 0★ | 38 | 0 | 0 | 0 |
| **c** | 0 | 44★ | 0 | 0 | 0 |
| **go** | 0 | 40 | 0★ | 0 | 0 |
| **javascript** | 0 | 25 | 0 | 0★ | 0 |
| **python** | 0 | 11 | 0 | 0 | 0★ |

## D. NN-XCORR (top-5 popcount) 混同行列

| true \ pred | rust | c | go | javascript | python |
|---|---|---|---|---|---|
| **rust** | 38★ | 0 | 0 | 0 | 0 |
| **c** | 44 | 0★ | 0 | 0 | 0 |
| **go** | 40 | 0 | 0★ | 0 | 0 |
| **javascript** | 25 | 0 | 0 | 0★ | 0 |
| **python** | 11 | 0 | 0 | 0 | 0★ |
