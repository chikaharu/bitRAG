# E65 サマリー: NOT(補集合) 虚構挿入理論

## gap closure 比較 (4方式)

| ファイル | E63(rustc) | E64(compl) | E65a(NOT) | E65b(vocab) |
|---------|-----------|-----------|---------|------------|
| type-ascription | -0.014 | -0.382 | -0.000 | -0.382 |
| type-check-defaults | -0.384 | -7.233 | -0.067 | -7.233 |
| type-unsatisfiable | +0.000 | -0.618 | -0.001 | -0.618 |
| typeid-consistency | +0.000 | -0.002 | -0.007 | -0.002 |
| verbose | -0.110 | -4.393 | +0.000 | -4.393 |

## super-hunk 単調率 (E65a/E65b)

| ファイル | E65a mono | E65b mono | byte correct/wrong |
|---------|---------|---------|-------------------|
| type-ascription | 1.00 | 1.00 | +0/1 |
| type-check-defaults | 1.00 | 1.00 | +0/5 |
| type-unsatisfiable | 1.00 | 1.00 | +1/4 |
| typeid-consistency | 1.00 | 1.00 | +0/6 |
| verbose | 1.00 | 1.00 | +1/1 |
