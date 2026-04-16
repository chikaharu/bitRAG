# 実験No.59 実験クラス

> タグ定義は `../tag.md` を参照。

---

## 目標 (Goal)

E58で得た正解corpus（buggy→gold fix 5件）を使い、gold fixを1行ずつ適用した軌跡上で u4/u8/u16 gram fingerprint の距離がどう変化するかを計測・可視化することで、「LLM-less探索がどの粒度なら正解に到達できるか」を分析する。

---

## タグ

```
goal:    goal:leap  goal:prototype
status:  status:wip
method:  method:analysis  method:visualization
result:  （実験後に記入）
```

---

## 関連実験

| 実験番号 | 関係 |
|---------|------|
| E55 | nibble-gram(u4)の分解能不足が天井51/56の原因と特定 |
| E57 | Nibble Hash 雪崩効果実験 |
| E58 | 正解corpus(gold fix)の生成元 |

---

## 設計

### 入力
- 各ファイルの buggy code（experiment-38 dataset）
- 各ファイルの gold fix code（experiment-58 の最良解）

### 処理ステップ
1. buggy↔gold の行単位 diff を LCS で計算
2. diff を1ステップずつ適用した N個の中間状態を生成
3. 各中間状態について計測:
   - **u4 gram距離**: nibble bigram ヒストグラム(256bin) L2ノルム
   - **u8 gram距離**: byte unigram ヒストグラム(256bin) L2ノルム
   - **u16 gram距離**: byte bigram ヒストグラム(65536bin, sparse) L2ノルム
   - コンパイル可否（rustc）
4. Plotters で軌跡グラフ（x=ステップ、y=正規化距離）を描画
5. 単調減少率（monotonicity ratio）を計算してサマリー出力

### 出力
- `results/<filename>_trajectory.png` — 各ファイルの軌跡グラフ
- `results/summary.md` — 粒度別 monotonicity ratio 比較表

---

## チェックリスト（実験開始前）

- [x] 目標を1文で書いた
- [x] `goal:` タグを1つ以上つけた
- [x] 関連実験を確認した
- [x] 設計を書いた
