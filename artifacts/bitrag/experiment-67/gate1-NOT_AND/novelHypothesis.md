# E67 novelHypothesis: gate1=NOT_AND × u4粒度

## 実験仮説（事前）

u4（ニブル）粒度の二段ゲートパイプライン
`gate1=NOT_AND → 中間FP → gate2（全8種）`
が u8単一ゲートよりも改善された gap_closure を示すか検証する。

特に gate1=NOT_AND (¬A ∧ B) は E64 の補完方向（gold には存在するが buggy には存在しない）を選択するため、u4粒度でより細かな区別情報を中間FPに注入できる可能性があった。

## 中心仮説

> u4ニブル粒度では全ての nibble 値（0-15）が Rust ソースに遍在するため、
> NOT_AND（¬A ∧ B）の "buggy には無いが gold_vocab にはある nibble" が
> 空集合となり、中間FPが全ゼロに退化する。

この飽和仮説が成立する場合：
- gate2 の結果は gate1=NOT_AND の情報を引き継げず、gate2 のみの挙動に依存する
- 中間FPが全ゼロ → gate2(A, 0) の振る舞い：
  - OR / XOR / AND_NOT → buggy そのもの（gc ≈ 0）
  - AND / NOR / NOT_AND / XNOR → 空集合またはNOT(0)の全集合

## 後続実験への示唆

- gate1=NOT_AND が機能するには u4 より細かい粒度（u8以上）が必要
- u4粒度で有効な gate1 は存在するか？ → gate1 を変えた他の E67 サブタスクで検証
- 中間FP飽和問題を回避するには presence ではなく frequency 差分を使う設計が必要
