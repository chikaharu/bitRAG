# E155 対蹠除外 dyadic — GitHub Rust コーパス

E154 (K=8) で観測されたノイズメンバー (sw/2) を除外した K=7 dyadic ensemble で再評価する。

## 実験設定

| 項目 | 値 |
|------|-----|
| コーパス | GitHub Rust 5 リポ (bore / git-absorb / htmlq / starship / xh) |
| NSEG | 8 |
| K_OFFSETS | 7 (dyadic: {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2}) |
| 多数決閾値 | ⌈K/2⌉+1 = 4 |
| クエリ抽出 | extract\_queries(chars, NSEG=8, min\_seg=2, max\_len=40) |

## 過去実験との比較 (GitHub Rust コーパス・実測値)

| 実験 | 手法 | OR 一致率 | AND 一致率 |
|------|------|-----------|------------|
| E152 | 線形多数決 (オフセットアンサンブル, K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E153 | dyadic 多数決 (K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E154 | 環状 dyadic 多数決 (K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E155 | 対蹠除外 dyadic (K=7, sw/2 を除外) | 16/16 = **100.0%** | 16/16 = **100.0%** |

> 全値は各実験の `results/result.txt` から抽出した実測値。

## 実行方法

```sh
bash run.sh
```


  ---

  ## 2026-04-24 再実行結果 (qsub JOB 11, DONE(0))

  `run.sh` を統一テンプレに修正し再実行。

  - 平均 OR=100.0%, AND=100.0% (per-offset, 対蹠除外, K=7, 16 クエリ全件 hit)
  - GitHub Rust 5 リポは法律より遥かに recall が高く、対蹠ノイズが構造的にほぼ無い
  - 詳細: `results/result.txt` (87 行)
  - 公理 A0: 整数演算のみで完結
  