# E67 gate1=AND_NOT: 新仮説

## 観察された現象

gate1=AND_NOT(buggy_u4, gold_vocab_u4) → intermediate presence = **0/16** (全ファイル共通)

### なぜ intermediate が空になるのか

u4ヒストグラムはニブル値 0〜15 の16種類のみを扱う。
ソースコード（Rust）はほぼすべてのASCII文字を使用するため、
gold_vocab（leave-one-out の4ファイル合算）は16すべてのニブル値を網羅する。

結果として AND_NOT(A, B) = A ∧ ¬B = A ∧ ¬(全1) = **常に 0** となる。

## 仮説

**仮説 H1: u4粒度では AND_NOT gate1 は情報を持たない**

u4ヒストグラムは粒度が粗すぎて、gold_vocab の "飽和" が発生する。
すなわち 16エントリ全てが gold_vocab に存在するため、
AND_NOT(buggy, gold_vocab) は空集合となり、
どのような gate2 を適用しても意味ある誘導が不可能になる。

**仮説 H2: u4空間では OR/XOR/AND_NOT gate2 はノーオペレーション**

intermediate=空のとき:
- gate2=OR(buggy, ∅) = buggy → gc=0.000 (buggy から動かない)
- gate2=XOR(buggy, ∅) = buggy → gc=0.000
- gate2=AND_NOT(buggy, ∅) = buggy → gc=0.000

これらは実質的に「何もしない」ゲートになる。

**仮説 H3: u4における AND_NOT gate1 の代替として gate1=XOR が有望**

XOR(buggy_u4, gold_vocab_u4) は gold_vocab が飽和していても
対称差として "差分" を表現できる可能性がある。
他の E67 タスク (gate1=XOR 等) で検証すべき。

**仮説 H4: u8→u4 への解像度低下は AND_NOT 単段より悪化させる**

E66 (u8 AND_NOT 単段) での平均 gc = -2.485 であったが、
E67 gate1=AND_NOT での OR/XOR/AND_NOT gate2 (実質 buggy コピー) は gc=0.000 に留まる。
「改善しない = 基準値に留まる」であり、-2.485 より悪くはないが正の改善もない。

## 次の検証方向

1. gate1=OR / XOR / NAND 等で intermediate が非空になるか検証 (他 E67 タスク)
2. u4 でも情報を持てる gate1 を探す
3. intermediate が空でない場合に二段パイプラインが有効か確認
