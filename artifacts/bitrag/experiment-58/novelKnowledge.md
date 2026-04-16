# E58 新規知識

## K1: zero_shot と ICL は相補的に働く

- `type-check-defaults` は zero_shot が8iter全滅し ICL のみ解決
- `typeid-consistency` は ICL が8iter全滅し zero_shot のみ解決
- **原則**: 一方が失敗してももう一方で解けることがある → 2パターン並走は必須

## K2: 大規模編集エラーは LLM でも収束しにくい

- `typeid-consistency` の zero_shot スコア = 3408.2（他の3〜12倍）
- iter=5 まで要した → 大量の変更を必要とするエラーは反復が必要
- ICL 例が「小さな修正例」だと typeid-consistency のような大規模再構成に誤誘導する可能性

## K3: verbose は trivial（score ≈ 270）

- LLM-less が解けなかった理由は nibble gram の分解能不足（E55 既知）
- LLM は iter=0 即解決 → 意味的に単純な不要コード削除
- nibble gram が trivial な変更を見落とすことの証拠

## K4: llama-3.1-8b が最多解決、qwen が最小スコア

- llama は適度な保守性でコンパイル成功率が高い
- qwen は変更量を小さく抑える傾向（保守的修正）→ スコア最良
- gpt-oss-120b は iter=0 で高スコアの修正（大胆な書き換え傾向）

## K5: qwait 300ms ポーリングによる並列完了検知が確立

- `qsub --after <id>...` による依存チェーン
- `qwait <id>...` による300ms精度の完了待機
- 今後の長時間実験はこのパターンで管理する
