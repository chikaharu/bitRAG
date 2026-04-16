# E67 gate1=AND_NOT: 新知識

## 確定した事実

### K1: u4空間での gold_vocab 飽和現象

Rust ソースコードの u4ヒストグラム（nibble値 0-15）において、
4ファイル以上の leave-one-out gold_vocab は **常に全16エントリを網羅** する。

これは Rust コードが 0x00〜0xFF の広範なバイト範囲を使用するため、
必然的に全nibble値（0-15）が出現することによる。

**実測**: 全5ファイル × 全ケースで intermediate presence = 0/16

### K2: AND_NOT gate1 の u4 空間における無効化

AND_NOT(A, B) = A ∧ ¬B において B (gold_vocab) が全16nibbleを網羅する場合:
→ ¬B = 空集合 → A ∧ ¬B = 空集合

この条件下では AND_NOT gate1 は情報をゼロに削減する。
u8 (256エントリ) では空にならないが、u4 (16エントリ) では完全に飽和する。

### K3: 二段パイプラインの崩壊パターン

intermediate が空のとき gate2 の挙動:

| gate2    | 入力 (buggy, ∅)    | 出力         | gc効果      |
|----------|---------------------|-------------|------------|
| AND      | buggy ∧ ∅ = ∅       | 空           | 負 (worse) |
| OR       | buggy ∨ ∅ = buggy   | buggy コピー | 0.000      |
| XOR      | buggy ⊕ ∅ = buggy   | buggy コピー | 0.000      |
| NOR      | ¬(buggy ∨ ∅)        | ¬buggy      | 負 (worse) |
| NAND     | ¬(buggy ∧ ∅) = 全1  | 全体         | 負 (worse) |
| AND_NOT  | buggy ∧ ¬∅ = buggy  | buggy コピー | 0.000      |
| NOT_AND  | ¬buggy ∧ ∅ = ∅      | 空           | 負 (worse) |
| XNOR     | ¬(buggy ⊕ ∅) = ¬buggy | ¬buggy   | 負 (worse) |

### K4: u8 vs u4 の gate1=AND_NOT 比較

| 粒度 | 手法 | 平均 gap_closure |
|------|------|----------------|
| u8   | E66 AND_NOT (単段)    | -2.485 |
| u4   | E67 AND_NOT → OR  (二段) | +0.000 |
| u4   | E67 AND_NOT → AND (二段) | -3.560 |

u4 + gate2=OR/XOR/AND_NOT の場合は gc=0.000（buggy から動かない）。
これは「正解方向へは進まないが、負方向にも進まない」状態を示す。

### K5: super_hunk_algo の mono_ratio 改善

u4 空間での OR/XOR/AND_NOT (gate2) は全ファイルで mono_ratio=1.00 を達成。
typeid-consistency でも 0.33 から 1.00 へ改善。
ただし gc=0.000 なので実用的な誘導効果はない。

## 結論

u4粒度 + gate1=AND_NOT の二段パイプラインは、
gold_vocab 飽和により gate1 が情報を消失させるため **有効でない**。

u4 粒度で AND_NOT gate1 を使う場合:
- 非空の intermediate を得るには、対象コーパスが非常に限定的である必要がある
- 実用上 Rust ソースコードでは不可能

**推奨**: E67 の他タスク (gate1=OR, gate1=NAND, gate1=XNOR 等) で
u4 空間で非空の intermediate が生成されるか確認する。
