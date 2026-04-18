# 実験No.103 次仮説

E103 で「LLM なしの bitRAG 検索 + 単純な drop-and-retry 合成」だけで rustc 通過は
達成できることが示された。次に検証したい方向は (a) 通過の質 (実合成率)、
(b) 出力の動作正しさ、(c) インクリメンタル合成、の 3 軸。

---

## 仮説H1 (優先度: 高)

**仮説**: スニペット間のシンボル参照グラフを bit 行列で表し、未解決識別子の
最小集合をカバーする use 行を「ビット OR 完備化」で追加すると、現状 stub に
退化している q3/q5 のようなクエリでも rustc 通過率と「実合成率」を同時に上げられる。

**根拠**: E103 の失敗ケースは fn 本体が `LinkedList` / `discriminant` 等を参照
しているのに対応 use が他のクエリで上位に出ない (use 側のクエリ密度が低い) のが
原因。fn の自由識別子集合を bit set 化し、それを満たす use スニペットを bit AND
で再検索すれば 1 ホップで補完できる。

**検証方法の案**: 識別子抽出器を E103 の split_items 出力に加え、
`required_idents = fn_body_idents − fn_body_decls` を計算。コーパス use 行を
`provided_idents` で索引化し、`required ⊆ ⋃ provided` を満たす最小 use 集合を
greedy AND で選択。q3/q5 が stub でなく実合成で rustc 通過するかを測る。

**想定実験番号**: E104

---

## 仮説H2 (優先度: 中)

**仮説**: rustc 通過した E103 出力に対し、`fn main` の中で I/O ペアの値を
`assert_eq!` で埋め込み、I/O 一致率 ≥ 30% を達成できる範囲のクエリ族 (例: 関数
シグネチャ + 1 件の入出力例) が存在する。

**根拠**: E103 は構文/型のみ。動作合致は別実験 (タスクの out-of-scope) だが、
実用化の最初の指標は「rustc 通過した上で 1 件でも動作合致」。検索ベースで
`fn add(x: i32) -> i32 { x + 1 }` のような自明関数を引き当てれば +1 等の I/O は
通せるはず。

**検証方法の案**: `(input, expected)` のペアと関数シグネチャからクエリを構築、
合成出力に `assert_eq!(f(input), expected)` を `fn main` 内に挿入し、
`rustc + 実行` で 0 終了率を測定。

**想定実験番号**: E105

---

## 仮説H3 (優先度: 中)

**仮説**: E103 の greedy drop-and-retry を、rustc stderr の E0XXX エラーコード →
ドロップ対象 (use 不足なら use 補完、未使用 import なら use 削除) のルール表で
置き換えれば、平均 iters が現在の 1〜13 から 1〜3 に短縮できる。

**根拠**: 現状は「lowest-density から線形にドロップ」のため最大 13 反復。
rustc エラーコードは少数で安定しており、bit 化したルール表で局所修正できる。

**検証方法の案**: stderr を行ごとに正規化して E0XXX を抽出、対応アクション
(drop fn / drop use / add use 候補再検索) を bit 演算で table-lookup。
平均 iters と rustc 通過率の同時改善を検証。

**想定実験番号**: E106
