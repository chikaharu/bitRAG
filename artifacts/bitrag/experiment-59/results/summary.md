# E59 サマリー: fingerprint 粒度別 到達可能性

## 軌跡の単調減少率（1.0 = 完全単調、LLM-less 到達可能）

| ファイル | 変更数 | u4 mono | u8 mono | u16 mono | コンパイル通過数 |
|---------|--------|---------|---------|----------|------------------|
| type-ascription | 23 | 0.57 | 0.57 | 0.57 | 1/24 |
| type-check-defaults | 17 | 0.53 | 0.47 | 0.53 | 1/18 |
| type-unsatisfiable | 13 | 0.92 | 0.92 | 0.92 | 4/14 |
| typeid-consistency | 53 | 0.72 | 0.72 | 0.83 | 17/54 |
| verbose | 4 | 0.75 | 0.75 | 0.75 | 3/5 |

## 解釈

- **単調減少率 = 1.0**: その粒度なら gradient descent で正解に到達可能
- **< 1.0**: 局所最適点が存在し、LLM-less 探索は途中で止まる可能性あり
- **コンパイル通過数**: 正解経路上に存在するコンパイル可能な中間状態の数

## グラフ

![type-ascription](/type-ascription_trajectory.png)

![type-check-defaults](/type-check-defaults_trajectory.png)

![type-unsatisfiable](/type-unsatisfiable_trajectory.png)

![typeid-consistency](/typeid-consistency_trajectory.png)

![verbose](/verbose_trajectory.png)

