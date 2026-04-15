# experiment-39: LLM fallback モデル比較

## パイプライン構成
- **フェーズ1**: autofix (rustc `suggested_replacement` 決定論的適用) — 全モデル共通
- **フェーズ2**: LLM fallback (Cerebras API + nibble Jaccard RAG, topK=3)

## autofix 共通
- 修正成功: **11 / 56**
- 対象: rustc が `suggested_replacement` を出力した件数

## モデル別 LLM fallback 結果

| モデル | LLM成功 / 37 | 合計 / 56 | 合計率 | 備考 |
|--------|-------------|-----------|--------|------|
| llama3.1-8b | 11 | 22 | 39.3% | Cerebras 最速 |
| qwen-3-235b-a22b-instruct-2507 | 22 | 33 | 58.9% | 235B |
| **gpt-oss-120b** | **30** | **41** | **73.2%** | **最優秀** |

## gpt-oss-120b 残失敗 7件
| ファイル | エラー | 原因 |
|---------|--------|------|
| clarify-error-for-generics-with-default-issue-120785 | bare error | nightly generic default |
| issue-91268 | bare error | 複雑な型推論 |
| type-ascription | bare error | nightly 構文削除済み |
| type-check-defaults | E0277 | trait bound 複雑 |
| type-mismatch-same-crate-name | bare error | crate version conflict |
| type-mismatch | bare error | 多数エラーで文脈不足 |
| type-unsatisfiable | bare error | 設計上解決不能 |

## qwen-3-235b 残失敗 15件
gpt-oss-120b に比べ type-ascription 系・trait bound 系で劣る

## 結論
- H(fix|rustc_suggest) = 0 → autofix で 11/56 完全修正
- H(fix|LLM+RAG) < H_max → gpt-oss-120b で追加 30/37 修正
- **合計 73.2% のエラーを自動修正**
- 残り 26.8% (15件) は外部 crate / nightly / 設計的エントロピーが残存
