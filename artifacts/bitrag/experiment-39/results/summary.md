# experiment-39: H=0 アンサンブル — LLM fallback モデル比較

## 定義
**H(fix|x) = 0  ⟺  rustc exit 0 (コンパイルエラーなし)**

## パイプライン: 停止条件付き順次試行
```
stage 0: original (VALID チェック)
stage 1: autofix  (rustc suggested_replacement 決定論的)
stage 2: gpt-oss-120b (Cerebras + nibble Jaccard RAG)
stage 3: qwen-3-235b  (保存済み結果でカバー)
stage 4: llama3.1-8b  (残余のみ新規 LLM 呼び出し)
         ↓ H=0 到達 → 確定・次ファイルへ
```

## 累積エントロピー減衰曲線

| stage | モデル           | +H=0 | 累積  | H 残余  |
|-------|-----------------|------|-------|---------|
| 0     | original VALID  |  +8  |  8/56 | 85.7%   |
| 1     | autofix         | +11  | 19/56 | 66.1%   |
| 2     | gpt-oss-120b    | +30  | 49/56 | 12.5%   |
| 3     | qwen-3-235b     |  +2  | 51/56 |  8.9%   |
| 4     | llama3.1-8b     |  +1  | 52/56 |  7.1%   |

**最終 H=0: 52 / 56 = 92.9%**

## モデル単体 vs アンサンブル

| 方式 | H=0数 | 率 |
|------|-------|-----|
| autofix のみ | 11/56 | 19.6% |
| llama3.1-8b (LLM単独) | 22/56 | 39.3% |
| qwen-3-235b (LLM単独) | 33/56 | 58.9% |
| gpt-oss-120b (LLM単独) | 41/56 | 73.2% |
| **H=0 アンサンブル** | **52/56** | **92.9%** |

## 残余 H>0 = 真の既約エントロピー (4件)

| ファイル | エラー | 根拠 |
|---------|--------|------|
| type-ascription.rs | E0554 | nightly-only feature → stable 不可能 |
| type-check-defaults.rs | E0107,E0220,E0277 | generic default 複合 trait bound |
| type-mismatch-same-crate-name.rs | E0463 | 外部 crate 依存 → 環境エントロピー |
| type-unsatisfiable.rs | E0277,E0746 | trait 制約の設計的矛盾 |

→ これらは「単一ファイルの情報量だけでは H を消せない」限界領域
