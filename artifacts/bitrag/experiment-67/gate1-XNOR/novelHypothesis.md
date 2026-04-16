# E67 gate1=XNOR: 新規仮説

## 観察された現象

### 現象1: u4空間でのニブル飽和
gate1=XNORで生成されたintermediateは、全5ファイルすべてで **16/16 nibble すべてがアクティブ**だった。
これは、テキストファイルのu4ヒストグラムでは buggy も gold_vocab も全16ニブル値が出現するため、
XNOR(all-present, all-present) = all-1s となるためである。

### 現象2: gate2の二極化崩壊
intermediate が全16ニブルアクティブであるため、gate2の8種は実質2種類の挙動に収束する:
- **グループA (AND/OR/XNOR)**: intermediate=all-1s ∧ gold_vocab=all-1s → target=all-1s (16/16 active)
  → 平均 gc = -26.549
- **グループB (XOR/NOR/NAND/AND_NOT/NOT_AND)**: intermediate=gold_vocab なので XOR=0 → target=all-0s (0/16 active)
  → 平均 gc = -3.560

### 現象3: u4粒度はu8より改善をもたらさない
- E66 (u8単段XNOR) の平均 gap closure = -21.420
- E67 (u4二段 XNOR→AND/OR/XNOR) の平均 = -26.549  ← 悪化
- E67 (u4二段 XNOR→XOR系) の平均 = -3.560  ← 改善に見えるが、これはtarget=0の縮退による見かけ上の改善

## 仮説

### H1: ニブル飽和仮説
**「ソースコードテキストはu4空間を飽和させるため、XNORをgate1に使うと情報損失が起きる」**

テキストには全種類の文字（ASCII 0x20〜0x7Eなど）が登場し、その上位・下位ニブルも全16値(0〜F)をカバーする。
したがって、buggy と gold_vocab の両者のu4ヒストグラムは全ニブルが非ゼロとなり、
XNOR(A>0, B>0) = XNOR(true, true) = true → intermediate が全飽和する。
XNOR gate1 は u4粒度では有意な情報を持たない中間表現しか生成できない。

### H2: gate1による情報フィルタリング必要性仮説
**「有効な二段パイプラインでは、gate1が情報を選別・圧縮する必要がある（全飽和では崩壊する）」**

gate1=XNORがu4空間で全飽和を引き起こすのとは対照的に、情報を非均等にフィルタリングするgateであれば（例: AND_NOT, XOR）、中間表現は部分的にアクティブとなり、gate2がより多様な挙動を示す可能性がある。
E67の他タスク（gate1=AND/OR/XOR/NOR等）がこの仮説を検証する鍵となる。

### H3: 粒度-情報トレードオフ仮説
**「粒度を粗くすると（u8→u4）、飽和リスクが高まり情報量が減少する」**

u8（256ビン）では全バイト値が出現するわけではないが、u4（16ビン）では全ニブル値が確実に出現する。
粗い粒度ほど fingerprint の弁別力が低下し、gate演算の情報量も失われる。
u4 < u8 という粒度ヒエラルキーにおいて、u4の方が gate演算に適した圧縮表現を提供できない可能性がある。
