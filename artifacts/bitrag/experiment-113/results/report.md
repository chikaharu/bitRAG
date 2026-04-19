# E113 bitRAG CLI バッチ結果

- N = 1000, seed = 0x3FF
- bitset = 4096 bit, N_GRAM = 4
- 摂動 = ランダム位置 × 幅 [4..256] × 環シフト ±[1,2,3] bit

## 結果

- 命中 / 件数 = **800/1000 = 0.8000**
- 経過 0.01 s, スループット 87120 件/s

## 混同行列

| true \ pred | type-ascription | type-check-defaults | type-unsatisfiable | verbose | 件数 |
|---|---|---|---|---|---|
| type-ascription | 200★ | 0 | 0 | 0 | 200 |
| type-check-defaults | 0 | 200★ | 0 | 0 | 200 |
| type-unsatisfiable | 0 | 0 | 200★ | 0 | 200 |
| verbose | 0 | 0 | 0 | 200★ | 200 |
| typeid-consistency | 200 | 0 | 0 | 0 | 200 |
