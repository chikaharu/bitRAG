=== E126-CHANNELS-OUT-START ===
# E126: 4 方向統合 (2 channel + 種別 channel + rolling NHM + 修復)

コーパス: 200 files, brace span: 1135

## Part A: 自己マッチ (前半 → 後半 top-1)

| 方式 | top-1 | top-5 | n |
|------|------:|------:|--:|
| M1: scale 1 単独 (E125 best) | 0.249 | 0.386 | 197 |
| M2: Merkle scale 4 単独 | 0.122 | 0.223 | 197 |
| M3: scale1 + Merkle4 (XOR 1ch) | 0.107 | 0.162 | 197 |
| ★M4: scale1 + Merkle4 (2ch 独立) | 0.198 | 0.310 | 197 |
| M5: rolling NHM scale 1 | 0.010 | 0.066 | 197 |
| ★M6: 種別 4 channel (kind 別) | 0.228 | 0.289 | 197 |
| ★M7: 全部入り 2ch+rolling+種別 | 0.203 | 0.279 | 197 |

## Part B: rolling NHM 単独効果 (scale 1 直接 vs rolling)

(file 0 で長さ確認: scale1=150, rolling=150)

| 方式 | 総 hash | distinct | distinct率 |
|------|--------:|---------:|----------:|
| scale 1 直接 | 24946 | 5096 | 0.2043 |
| rolling NHM  | 24946 | 20245 | 0.8116 |

## Part C: 種別 4 channel の個別寄与

| kind | top-1 (単独) | 平均 token/file | distinct rate |
|------|------:|----:|------:|
| ident | 0.143 | 44.5 | 0.103 |
| number | 0.111 | 4.1 | 0.092 |
| punct | 0.180 | 75.3 | 0.002 |
| string | 0.214 | 1.8 | 0.596 |

## Part D: 修復タスク (brace span damage → 最近傍 file の同 path span で復元)

E118-E124 と公平比較するため rustc verify 込み。
方式: file 全体の fp で最近傍 file を求め、その file の同 path brace span を借用

| 方式 | n | orig | broken | **repaired** |
|------|---|------|--------|--------------|
| M1: scale1 単独 | 19 | 0.947 | 0.000 | **0.053** |
| ★M4: scale1 + Merkle4 (2ch) | 19 | 0.947 | 0.000 | **0.053** |
| ★M7: 全部入り (7 ch) | 19 | 0.947 | 0.000 | **0.053** |

## 参考: 系譜の修復精度 (n=6-30)

| Exp | 方式 | repaired |
|-----|------|---------:|
| E118 | leaf-bracket 整合 | 0.625 |
| E122 | RecHash + u4×4 | 0.667 |
| E123 | NHM bloom + u4×4 (best) | 0.667 |
| E124 | bottom-up Merkle | 0.500 |

=== E126-CHANNELS-OUT-END ===
