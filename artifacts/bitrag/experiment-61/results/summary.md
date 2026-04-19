# E61 サマリー: 複式簿記的チャンキングの効果

## 単調率 before/after

| ファイル | 変更数 | hunk数 | 平均hunk | single単調率(E59) | hunk単調率(E61) | 改善 | 残存非単調数 |
|---------|--------|--------|---------|-----------------|----------------|------|------------|
| type-ascription | 23 | 8 | 2.9 | 0.57 | 1.00 | +0.43 | 0/8 |
| type-check-defaults | 17 | 6 | 2.8 | 0.47 | 1.00 | +0.53 | 0/6 |
| type-unsatisfiable | 13 | 2 | 6.5 | 0.92 | 0.50 | -0.42 | 1/2 |
| typeid-consistency | 53 | 13 | 4.1 | 0.72 | 0.85 | +0.13 | 2/13 |
| verbose | 4 | 1 | 4.0 | 0.75 | 1.00 | +0.25 | 0/1 |

## 解釈

- **単調率 1.0** = hunk-atomic 方式で完全単調 → LLM-less 勾配降下到達可能
- **hunk 数** = 実質的な「意思決定ステップ数」: 意味的な変更単位の数
- **残存非単調数 > 0** = hunk 単位でも局所最適が残る → さらなる評価関数改善が必要

## 各ファイルの hunk 構造

- **type-ascription**: 23 変更 → 8 hunk (平均 2.9 ops/hunk)
- **type-check-defaults**: 17 変更 → 6 hunk (平均 2.8 ops/hunk)
- **type-unsatisfiable**: 13 変更 → 2 hunk (平均 6.5 ops/hunk)
- **typeid-consistency**: 53 変更 → 13 hunk (平均 4.1 ops/hunk)
- **verbose**: 4 変更 → 1 hunk (平均 4.0 ops/hunk)
