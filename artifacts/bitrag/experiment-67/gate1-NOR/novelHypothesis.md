# E67 gate1=NOR — Novel Hypothesis

## 中心仮説

u4（ニブル）粒度では、全16ニブル値（0x0〜0xF）はソースコードのほぼ全ファイルに出現するため、
gate1=NOR(buggy_pres, gold_vocab_pres) は **構造的に空集合（mid_pres=0/16）** を返す。

この帰結として、二段パイプライン全体が以下の2パターンに退化する：

1. **gate2 ∈ {AND, NOR, AND_NOT, XNOR}**  
   空の中間 M に対して gate2(0, gold_vocab_pres) = 0/0/0/0 → 空ターゲット  
   空ターゲットと buggy の距離は buggy 自身のノルムに等しく、gc は大幅に負

2. **gate2 ∈ {OR, XOR, NOT_AND}**  
   gate2(0, gold_vocab_pres) = gold_vocab_pres → gold_vocab フィンガープリントをターゲットに採用  
   gold_vocab は true_gold とは異なるため gc はさらに悪化する

3. **gate2 = NAND**  
   NAND(0, gold_vocab_pres) = NOT(0 AND gold_vocab_pres) = 1 → 全16ニブルが選択  
   全ニブル存在ターゲットは gold_vocab に近いが、buggy に対しても遠い

## 追加仮説

- u4粒度でのニブル飽和（saturation）は gate1=NOR のみならず、多くの選択的ゲートに影響する。
- 有効な二段パイプラインには、空集合を返さない gate1
  （AND, XOR, AND_NOT: buggy∩gold_vocab の差集合など）が必要。
- u4 presence の代わりに **頻度量子化ビン**（例：freq=0/1/2/3+の4段階）を用いることで
  飽和を回避できる可能性がある。

## 検証すべき後続実験

- E67 の他 gate1 バリアント（AND, XOR, AND_NOT 等）での mid_pres を確認し、
  非空中間フィンガープリントを生成できる gate1 を特定する。
- u4 presence 飽和を超えるための粒度変更（頻度量子化・u4 freq bucket）を検討する。
