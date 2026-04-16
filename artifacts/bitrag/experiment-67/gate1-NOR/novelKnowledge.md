# E67 gate1=NOR — Novel Knowledge

## 実験設定（再確認）

- **合成経路**: target = gate2( NOR(buggy_pres, gold_vocab_pres), gold_vocab_pres )
- **評価経路**: gap_closure = 1 − l2_u4(target, true_gold) / l2_u4(buggy, true_gold)
- true_gold はターゲット合成に一切使用しない（評価専用）

---

## 発見事項

### K1: u4粒度における NOR の飽和問題（構造的失敗）

**観察**: gate1=NOR において、全5ファイルで mid_pres=0/16 が確認された。

**原因**: Rustソースコードは ASCII 文字の組み合わせであり、
0x0〜0xF の全16ニブル値は実質的に全ファイルに出現する。
したがって u4 presenceベクトルは常に全1ビット（[1,1,...,1] × 16）となり、
NOR(1,1) = 0 が全ニブルに適用される → 中間フィンガープリントは空集合。

**含意**: u4粒度での NOR は **情報量ゼロのゲート** となり、
二段パイプラインの gate1 として機能しない。

---

### K2: gate2 OR/XOR/NOT_AND の退化挙動

**観察**: 空の中間 M に対して OR(0, gold_vocab_pres) = gold_vocab_pres となり、
ターゲット = gold_vocab フィンガープリントが採用される。

**結果**: gold_vocab は leave-one-out OR であるため true_gold とは異なり、
gc はさらに悪化する（例: type-check-defaults で gc=-81.814）。

---

### K3: gate2 AND/NOR/AND_NOT/XNOR の退化挙動

**観察**: 空の中間 M に対してこれらのゲートは空ターゲットを返す（pres=0/16）。

**結果**: 空ターゲット（全エントリ=0）は全ての u4 ニブルカウントがゼロであり、
l2_u4(target, true_gold) は true_gold のノルムに等しい大きな値になる。
結果として gap_closure = 1 − l2(target,gold) / l2(buggy,gold) は大幅に負となる（例: -9.459）。
つまりターゲットが空であっても gap_closure は 0 や 1 にはならず、
gold との距離が増大するため負値となる。

---

### K4: gate2 NAND の相対的な優位性

**観察**: NAND が全8 gate2 の中で最良の平均 gc を示した（最も負でない）。

**機構**: NAND(0, gold_vocab_pres) = NOT(0 AND gold_vocab_pres) = 全1 → 全16ニブル選択。
全ニブル均等ターゲットは gold_vocab より情報が少ないが、
空ターゲットよりは buggy との距離が小さい。

---

### K5: E66（u8,単段 NOR）との比較

| 指標 | E66 NOR (u8,単段) | E67 gate1=NOR,best_gate2=NAND (u4,二段) |
|------|------------------|----------------------------------------|
| avg gc | -2.523 | -3.521 |
| mono_ratio | ≥0.80 | ≥0.33 |

**解釈**: u4二段パイプライン（gate1=NOR）は u8 単段 NOR より悪化した。
ニブル飽和により gate1 が情報量ゼロとなり、gate2 も有効なターゲットを生成できない。

---

## 結論

1. **gate1=NOR は u4粒度で完全に失敗する**（mid_pres=0/16 ＝ ニブル飽和）
2. E66 u8 単段 NOR（avg gc=-2.523）より悪化した（best: avg gc=-3.521）
3. 有効な gate1 候補は **選択的ゲート（AND, XOR, AND_NOT 等）**
   これらは presenceが部分集合を返すため飽和を免れる可能性がある
4. u4 presence飽和を根本的に解決するには **頻度量子化（freq-binned histogram）** への移行が有効
5. E67 シリーズの他 gate1 バリアントでの検証が次の優先課題
