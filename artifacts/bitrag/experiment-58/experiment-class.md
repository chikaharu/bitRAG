# 実験No.58 実験クラス

> タグ定義は `../tag.md` を参照。

---

## 目標 (Goal)

LLM-less 離散勾配降下法が解けなかった残り5件を、Cerebras API（llama/qwen/gpt-oss）の チャットモードを用いてコンパイル通過させる。評価関数に編集距離行列のL2ノルムを用い、「コンパイル成功かつ元コードへの近さ」を最大化する。ゼロショットとICL（コンテキスト内学習）の2パターンを8イテレーション比較する。

---

## タグ

```
goal:    goal:struct-checker  goal:prototype  goal:leap
status:  status:done
method:  method:ensemble
result:  result:success  result:5/5-solved
```

---

## 関連実験

| 実験番号 | 関係 |
|---------|------|
| E39 | 先行: LLM修正（RAG + sequential/ensemble）gpt-oss-120b中心 |
| E55 | 残り5件の出所（LLM-less 51/56天井） |

---

## メモ・着想

E39はRAG文脈検索 + 1段階修正。E58の新要素:
- 3モデルが互いの前イテレーション出力（コード+コンパイル結果+スコア）を見てクロスフィードバック
- 評価関数を編集距離行列L2ノルムに統一（コンパイル成功 & 最小変更 = 優れた修正）
- ゼロショット vs ICL（コンテキスト内に成功例を自然文として埋め込む）の比較実験

---

## チェックリスト（実験開始前）

- [x] 目標を1文で書いた
- [x] `goal:` タグを1つ以上つけた
- [x] `仮説.md` を書いた
- [x] `conditions.md` を書いた
- [x] 関連実験を確認した
