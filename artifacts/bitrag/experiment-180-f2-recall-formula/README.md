# E180 — F2 単独 recall の予測式

E174d で観測された「同じ F2 inversion なのに recall が法律 NDOC=8 で 100% / Mixture
NDOC=20 で 54% と乖離する」現象を、3 コーパス × 複数 NDOC の sweep で測定し、
recall@10 を説明する単純な予測式を立てる。

## 実行
```bash
bash sweep.sh
# 出力:
#   results/sweep.txt    全ビルド/実行ログ
#   results/summary.tsv  17 行 TSV (corpus, NDOC, chars, seg_w, pop_avg, H1_mb, H4_mb, r1, r5, r10, gt10)
#   results/report.txt   単指標 R² 表 + ASCII 散布図
```

## 結果サマリ
- **best single-metric predictor**: NDOC, R² = 0.867
  - `recall@10 [%] ≈ -3.887 · NDOC + 126.22`
- 詳細は `result.md`。
