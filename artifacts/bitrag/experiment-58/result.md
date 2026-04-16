# E58 結果

## 最終スコア表

| ファイル | zero_shot | icl | 解決パターン |
|---------|-----------|-----|------------|
| type-ascription | ✓ iter=1 qwen 1093.3 | ✓ iter=0 llama 1089.9 | **両方** |
| type-check-defaults | ✗ 全8iter失敗 | ✓ iter=3 llama 703.5 | **ICLのみ** |
| type-unsatisfiable | ✓ iter=0 gpt_oss 1775.6 | ✓ iter=0 qwen 1565.6 | **両方** |
| typeid-consistency | ✓ iter=5 llama 3408.2 | ✗ 全8iter失敗 | **zero_shotのみ** |
| verbose | ✓ iter=0 llama 286.5 | ✓ iter=0 qwen 270.7 | **両方** |

## 総合: LLM が 5/5 解決（zero_shot OR icl の和集合）

## 注目点

- **type-check-defaults**: zero_shot 全滅 → ICL の例示効果で解決（llama iter=3）
- **typeid-consistency**: ICL が全滅 → zero_shot でのみ解決（llama iter=5、大規模編集）
- **verbose**: iter=0 で両パターン即解決（最小スコア=270.7、変更量が最も小さい）
- **モデル別傾向**: llama が最多解決、qwen がスコア最小（変更量最小）

## 実行時間

- スケジューラ並列実行（MAX_PARALLEL=5）により typeid-consistency + verbose を同時実行
- 合計実行時間: ≈30秒（並列なし推定 ≈60秒）

## 評価関数

`score = √(Σ M[i][j]²)`, M[i][j] = Levenshtein(orig_lines[i], fixed_lines[j])  
コンパイル成功時のみ有効。スコア小 = 変更量少 = 保守的修正。
