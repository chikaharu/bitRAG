# E60 サマリー: 語彙探索分析

## 語彙ギャップ (closure rate = gold の何 % が buggy 語彙内か)

| ファイル | gold | buggy | shared | expansion | dropped | closure% |
|---------|------|-------|--------|-----------|---------|----------|
| type-ascription | 28 | 31 | 28 | 0 | 3 | 100% |
| type-check-defaults | 27 | 27 | 26 | 1 | 1 | 96% |
| type-unsatisfiable | 19 | 23 | 19 | 0 | 4 | 100% |
| typeid-consistency | 57 | 55 | 54 | 3 | 1 | 95% |
| verbose | 10 | 10 | 10 | 0 | 0 | 100% |

## 非単調遷移点の語彙分類

| ファイル | 変更数 | 非単調数 | expansion要 | 語彙組換のみ |
|---------|--------|---------|------------|-------------|
| type-ascription | 23 | 10 | 0 | 10 |
| type-check-defaults | 17 | 9 | 2 | 7 |
| type-unsatisfiable | 13 | 1 | 0 | 1 |
| typeid-consistency | 53 | 15 | 0 | 15 |
| verbose | 4 | 1 | 0 | 1 |

## 新語彙（expansion）詳細

### type-ascription
（なし — buggy 語彙で gold を完全構成可能）

### type-check-defaults
`Vec`

### type-unsatisfiable
（なし — buggy 語彙で gold を完全構成可能）

### typeid-consistency
`DefaultHasher`, `collections`, `hash_map`

### verbose
（なし — buggy 語彙で gold を完全構成可能）

## 解釈

- **expansion = 0** → 語彙組換・削除のみで正解到達可能（LLM-lessで原理的に可能）
- **expansion > 0** → 外部知識が必要（LLMまたはライブラリドキュメントが必要）
- **非単調遷移 w/ expansion** → その遷移では外部知識なしに局所最適を脱出できない
- **非単調遷移 shared-only** → 評価関数の改善または探索戦略（ランダム探索等）で脱出可能
