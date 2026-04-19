# E104: LLM-less Rust 修正 RAG コンテキスト量スイープ

コーパス全行: **4461**, n-gram=2/3/4, IDF=ln((N+1)/(df+1))+1

## コンテキスト量設定

| label | sample lines | vocab |
|---|---:|---:|
| 0.1pct | 5 | 343 |
| 1pct | 45 | 1980 |
| 10pct | 447 | 11141 |
| 100pct | 4461 | 35466 |

## 結果サマリ (ファイル × コンテキスト → 残留エラー数)

| file | init | 0.1pct | 1pct | 10pct | 100pct |
|---|---:|---:|---:|---:|---:|
| type-ascription | 1 | 0 ✓ | 0 ✓ | 0 ✓ | 1 |
| type-check-defaults | 7 | 2 | 1 | 0 ✓ | 0 ✓ |
| type-unsatisfiable | 1 | 1 | 1 | 1 | 1 |
| typeid-consistency | 2 | 2 | 2 | 2 | 2 |
| verbose | 1 | 0 ✓ | 0 ✓ | 0 ✓ | 0 ✓ |

## コンテキスト量別 PASS 件数

| context | pass / 5 |
|---|---:|
| 0.1pct | 2 |
| 1pct | 2 |
| 10pct | 3 |
| 100pct | 2 |

## 観察ポイント

- IDF² 順序はコンテキスト量に応じて変わるため、チャンク適用順は同一でない。
- 全チャンク適用後の残留エラーは同一になりうる (LCS による diff が完全 oracle のため)。
- 「順序の質」が中間段階に与える影響は本サマリには含まれない (将来拡張)。

## stdout マーカー

`5-context sweep`, `[FINAL]`
