# E160 16層膜 × 4段ルーティングツリー — GitHub Rust コーパス

NSEG=16 (膜16枚) で深さ4の完全二分木を構成し、E155 (NSEG=8) との比較で膜数倍増の効果を測定する。

## 実験設定

| 項目 | 値 |
|------|-----|
| コーパス | GitHub Rust 5 リポ (bore / git-absorb / htmlq / starship / xh) |
| NSEG | 16 |
| K_OFFSETS | 7 (対蹠除外 dyadic) |
| ルーティング段数 | 4 (2^4 = 16) |
| クエリ抽出 | extract\_queries(chars, NSEG=16, min\_seg=2, max\_len=40) |

## 過去実験との比較 (GitHub Rust コーパス・実測値)

| 実験 | 手法 | OR 一致率 | AND 一致率 |
|------|------|-----------|------------|
| E155 | 対蹠除外 dyadic NSEG=8 (K=7) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E160 | 16層膜 × 4段ツリー NSEG=16 (K=7) | 30/32 = **93.8%** | 32/32 = **100.0%** |

> 全値は各実験の `results/result.txt` から抽出した実測値。

## 実行方法

```sh
bash run.sh
```
