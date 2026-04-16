# 実験No.58 実験条件

## 実験対象アルゴリズム

クロスフィードバック反復LLM修正（main.mjs）

---

## 入力

| パラメータ | 値 | 説明 |
|-----------|-----|------|
| 対象ファイル | 5件 | type-ascription / type-check-defaults / type-unsatisfiable / typeid-consistency / verbose |
| ソースディレクトリ | experiment-38/rust_ui_dataset/ | 元の .rs ファイル |
| モデル | llama-3.3-70b, qwen-3-32b, gpt-oss-120b | Cerebras APIで提供 |
| MAX_ITERS | 8 | 最大イテレーション数 |
| temperature | 0 | 再現性確保 |
| max_tokens | 3000 | 十分なコード長を確保 |
| パターン | zero_shot / icl | 2種のプロンプト戦略 |
| ICL例数 | 3件 | E39/fixedから選択した成功例 |

---

## 環境

- Node.js ESM (main.mjs)
- Cerebras API: `https://api.cerebras.ai/v1`
- 認証: `CEREBRAS_API_KEY` 環境変数
- Rustコンパイラ: stable (rustc --edition 2021 --cap-lints allow)
- 依存: openai npm パッケージ（E39と同じ設定）

---

## 実行コマンド

```sh
cd artifacts/bitrag/experiment-58
node main.mjs 2>&1 | tee stdout.md
```

---

## 測定対象

1. **コンパイル成否** (ok: boolean): rustc でエラーなしにコンパイルできるか
2. **編集距離行列L2ノルム** (score: float):
   - M[i][j] = Levenshtein(orig_lines[i], fixed_lines[j])
   - score = √(Σ M[i][j]²)（Frobenius norm）
   - コンパイル成功時のみ有効スコアとして記録
3. **イテレーション別推移**: iter=0〜7 の score・compile結果の時系列

---

## 評価指標定義

```
編集距離行列 M ∈ ℝ^{n×m}  (n=orig行数, m=fixed行数)
M[i][j] = Levenshtein距離(orig_lines[i], fixed_lines[j])
L2ノルム = sqrt(Σ_{i,j} M[i][j]²)

優れた修正: compile_ok=true AND L2ノルム最小
最良解: 各イテレーション内で compile_ok=true の中で L2ノルム最小のモデル
```

---

## 成功条件

| 指標 | 閾値 |
|------|------|
| コンパイル成功数（全パターン合計） | ≥ 3/5ファイル |
| ICLのスコアがzero_shotより小さい割合 | ≥ 60% |
| E39より新規解決ファイル数 | ≥ 1件 |
