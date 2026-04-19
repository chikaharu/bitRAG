# E115 prequential — オンライン追加再学習

- 初期 train: 787 件
- step 数 (= test pool): 158 件
- 各 step: 予測→正解確認→学習に追加→決定木再学習
- max_depth=12, min_samples=5

## 累計精度: **0.5380** (85/158)

- 総処理時間: 39928 ms (平均 252 ms/step)

## 言語別累計

| lang | acc | hits |
|------|-----|------|
| rust | 0.3684 | 14/38 |
| c | 0.6364 | 28/44 |
| go | 0.5000 | 20/40 |
| javascript | 0.6800 | 17/25 |
| python | 0.5455 | 6/11 |

## CSV: `prequential.csv`

列: step, train_size, true, pred, correct, cum_acc, window50_acc, retrain_ms
