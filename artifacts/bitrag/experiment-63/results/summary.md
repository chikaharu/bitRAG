# E63 サマリー: 虚構挿入理論の検証

## 虚構 gold fingerprint の精度

| ファイル | 戦略 | buggy距離 | fiction距離 | gap closure | パス単調率 | 非単調数 |
|---------|------|---------|-----------|------------|----------|--------|
| type-ascription | comment-out×1行 | 69.1 | 70.1 | -0.014 | 0.00 | 1 |
| type-check-defaults | suggestion×1 | 15.0 | 20.7 | -0.384 | 0.00 | 1 |
| type-unsatisfiable | 変化なし | 72.0 | 72.0 | +0.000 | 1.00 | 0 |
| typeid-consistency | 変化なし | 204.6 | 204.6 | +0.000 | 1.00 | 0 |
| verbose | comment-out×1行 | 26.3 | 29.2 | -0.110 | 0.00 | 1 |

## 解釈

- **gap closure > 0**: 虚構 gold が真の gold 方向に移動している（有効な虚構挿入）
- **gap closure < 0**: 虚構 gold が逆方向（虚構挿入が失敗）
- **パス単調率 = 1.00**: 虚構 gold を目標に super-hunk 探索しても真の gold に向かう
