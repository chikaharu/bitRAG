# E66 新知識

## 2変数ブール演算空間の完全探索: 全演算で gap closure ≤ 0

leave-one-out gold_vocab を使った 8 種のビット演算（AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR）を全探索。
すべての演算で全 5 ファイル × gap closure ≤ 0。

**命題: 他ファイルの gold 語彙からは、任意のビット演算を経由しても
対象ファイルの true gold fingerprint 方向への移動は実現できない。**

## AND = XNOR の縮退

XNOR の (0,0)→1 ケースは max(0,0)=0 のため fingerprint に寄与せず。
→ XNOR が AND に縮退。真の XNOR 実装は (0,0) に non-zero 頻度の外部割り当てが必要。

## 頻度割り当てが gap closure を支配する

同じ presence set (A∧B) でも:
- E65a: buggy_freq を使用 → gc ≈ -0.015
- E66 AND: max(buggy, gold_vocab)_freq → gc ≈ -21.4

頻度の誤割り当て（gold_vocab が大きい）が fingerprint を遠ざける。
「どのバイトか」< 「どの頻度か」の重要性。

## 語彙ベースアプローチの理論的限界確定

E63(rustc) + E64(complement) + E65(NOT) + E66(全8演算) の系列実験で:
leave-one-out gold_vocab からは true gold 方向への信号を得られないことが確定。

次のフロンティア: 語彙ではなく「確率的トークン変換サンプリング」による探索。
