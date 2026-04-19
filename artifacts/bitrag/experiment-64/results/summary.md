# E64 サマリー: 補集合虚構挿入理論

## gap closure 比較 (E63 vs E64)

| ファイル | E63 (rustc suggestion) | E64 (補集合) | 改善 | 単調率 | 最終d |
|---------|----------------------|------------|------|------|------|
| type-ascription | -0.014 | -0.382 | ✗ | 1.00 | 0.0 |
| type-check-defaults | -0.384 | -7.233 | ✗ | 1.00 | 0.0 |
| type-unsatisfiable | +0.000 | -0.618 | ✗ | 1.00 | 0.0 |
| typeid-consistency | +0.000 | -0.002 | ✗ | 1.00 | 0.0 |
| verbose | -0.110 | -4.393 | ✗ | 1.00 | 0.0 |

## complement バイト精度

| ファイル | complement数 | 正解一致数 | precision | gold∩buggy |
|---------|------------|---------|----------|----------|
| type-ascription | 27 | 0 | 0.00 | 51 |
| type-check-defaults | 33 | 1 | 0.03 | 49 |
| type-unsatisfiable | 28 | 0 | 0.00 | 56 |
| typeid-consistency | 18 | 2 | 0.11 | 63 |
| verbose | 35 | 0 | 0.00 | 40 |
