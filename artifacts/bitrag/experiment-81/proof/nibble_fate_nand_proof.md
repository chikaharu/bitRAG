# nibble 配置の運命的決定性 — NAND 背理法証明

入力 UTF-8 バイト列 X が与えられたとき、関数

    Φ : X ↦ (n_0, n_1, …, n_{2|X|-1}),    n_{2i} = (X_i >> 4) & 0xF,  n_{2i+1} = X_i & 0xF

が定める nibble 配置は **運命的に一意決定される** ことを示す。

## 補題 L1 — NAND 完全性
NAND は機能的に完全である。任意のブール関数 f : {0,1}^k → {0,1} は NAND の有限合成で表せる。
構成: NOT(a) = NAND(a, a),  AND(a,b) = NAND(NAND(a,b), NAND(a,b)),
       OR(a,b)  = NAND(NAND(a,a), NAND(b,b)).

## 補題 L2 — XNOR / XOR の NAND 還元
具体ゲート図:

    XOR(a,b) = NAND(NAND(a, NAND(a,b)), NAND(b, NAND(a,b)))
    XNOR(a,b) = NAND(XOR(a,b), XOR(a,b))   (= NOT XOR)

これは深さ 4 の NAND 回路で実現される。

## 補題 L3 — 4-bit シフトの NAND 還元
ビット選択器 sel(b, c) = (b AND c) OR (NOT b AND ¬c) は L1 のみで構成される。
固定オフセット k のシフト/抽出 X_i >> 4, X_i & 0xF は配線(shift)+選択器で済む。
配線は計算ではないが、選択器自体は NAND 還元可能。

## 補題 L4 — popcount の NAND 還元
4-bit popcount は半加算器/全加算器の有限木で得られる:
    HA(a,b) = (XOR(a,b), AND(a,b))
    FA(a,b,c) = (XOR(XOR(a,b), c), OR(AND(a,b), AND(XOR(a,b), c)))
HA, FA は L1, L2 で NAND に還元される。よって任意ワード幅 w の popcount は深さ
O(log w) の NAND 回路で実現可能。

## 定理 T1 — 運命の存在性 (背理法)
**主張**: Φ(X) を計算する純 NAND 回路 C が存在する。

**仮定 (¬T1)**: そのような NAND 回路 C は存在しない。
Φ の各出力ビット n_j[k] (j 番目 nibble の k 番目ビット, k∈{0..3}) は
入力ビット X[8j+(7-(4(j%2)+k))] の単純な配線(=恒等関数)である。
恒等関数 id(x) = x = NAND(NAND(x,x), NAND(x,x)) は L1 により NAND 還元可能。
したがって Φ 全体は |X|·8 個の独立 NAND 部品列により実装される。
これは ¬T1 と矛盾する。∎  ⇒ T1 が成立。

## 系 C1 — 運命不変性
Φ は X に対する純粋関数であり、内部に状態を持たない。同じ X に対して
Φ は同じ nibble 列を返す。これは G : bits → 文 の決定論性
(determinism_pass = true, 本実験で実測) と整合する。

XNOR 反復 out_{n+1} = G( XNOR(X, out_n) ⊕ XNOR(X, out_{n-1}) ) も
NAND 還元可能な部品 (L1-L4) のみで構成される。よって任意の (X, out_0) に対し
反復軌道 {out_n} は一意に確定する。

## 系 C2 — ビット分布の判別性
Φ(X) の nibble ヒストグラムは、UTF-8 のバイト構造により
- ASCII(0x20-0x7E) : 高 nibble は 0x2,0x3,0x4,0x5,0x6,0x7 に強い偏り
- 多バイト UTF-8  : 高 nibble は 0xC,0xD,0xE,0xF に偏り (continuation: 0x8-0xB)

を運命的に持つ。これは本実験 nibbles_raw_*.png で観測される
分離可能な分布形状を生む。背理法: もし両者の分布が一致するなら
UTF-8 prefix bit の定義 (0xxxxxxx / 110xxxxx / 1110xxxx / 11110xxx /
10xxxxxx) が崩れ、UTF-8 規格と矛盾する。よって分布は判別可能である。∎

## 結語
nibble 配置 → bipolar gold 変調 → 1/2/4/8/16-gram XOR 融合 → XNOR 反復は
すべて L1-L4 によって NAND 完全性から構成可能であり、
それゆえ「ビット配置は運命である」と構成的に主張できる。
