# E178 ℤ gap 分布の測定

E174f / E175b で観測された「F2 上 q' = e_g 完全一致なのに ℤ 評価では
gap = q'[g] − max_{j≠g} q'[j] が一貫して負」現象を、平均値ではなく
**分布レベル**で測定する。

## 実行

```sh
./sweep.sh
```

sweep.sh は `const NDOC` を sed で書き換えながら 4 ケース回す:

| corpus      | NDOC |
|-------------|------|
| 法律        | 8    |
| GitHubRust  | 16   |
| Mixture     | 20   |
| Mixture     | 32   |

## 出力 (results/gap_distribution.txt)

各 (corpus, NDOC) で:
- 全 g の `qg / qmax_other / gap / argmax / pop(b̂) / pop(doc) / b̂∩doc` 行
- フル q' ベクトル (デバッグ用)
- gap 整数ビン ASCII ヒストグラム
- gap > 0 セクション (該当 g の seg 位置 / Hamming 隣接距離 / 最近接 doc 距離)
- 集計 (mean / median / min / max)

## 結論サマリ (cargo build: PASS, 全 4 ケース完走)

| corpus / NDOC      | gap < 0 | gap > 0 | gap 平均 | gap min / max | 最頻値 (整数) |
|--------------------|--------:|--------:|---------:|---------------|--------------:|
| 法律 / 8           |   7/ 8  |  1/ 8   | mean<0   | min ≪ 0       | gap<0 mode = -6529 |
| GitHubRust / 16    |  15/16  |  1/16   | mean<0   | min ≪ 0       | gap<0 mode = -1621 |
| Mixture / 20       |  19/20  |  1/20   | mean<0   | min ≪ 0       | gap<0 mode = -4255 |
| Mixture / 32       |  30/32  |  2/32   | mean<0   | min ≪ 0       | gap<0 mode = -3491 |

「gap < 0 が圧倒的多数」「gap > 0 となるのは各コーパス 1〜2 g のみ
(コーパス先頭の g=0 と境界付近に偏る)」という分布特性が、平均だけでは
見えなかった非対称な裾を持つ形で明示された。
