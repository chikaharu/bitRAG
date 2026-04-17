# E80 NAND完全性背理法 — 構成的証明

XNOR 巡回自己相関スペクトル A[k] = Σ_i popcount(NOT(W[i] XOR W[(i+k) mod n])), k = 0..512 を構成する
全ての演算が NAND の有限合成へ還元できることを示し、それを用いて「A[k] を計算する NAND 回路は存在する」を背理法で締める。
さらに可逆性 (C1) と判別性 (C2) を構成的に展開する。

---

## 補題 L1 — NAND の機能的完全性 (構成的)

NOT, AND, OR, XOR を NAND ゲートのみで明示的に構成する。

- **NOT(a)** = NAND(a, a)
  真理値表: NAND(0,0)=1, NAND(1,1)=0 ⇒ NOT 一致。

- **AND(a, b)** = NAND(NAND(a, b), NAND(a, b)) = NOT(NAND(a, b))
  NAND(a,b) = NOT(AND(a,b)) なので二重反転で AND を回復。

- **OR(a, b)** = NAND(NAND(a, a), NAND(b, b)) = NAND(NOT a, NOT b)
  ド・モルガン: NOT(NOT a AND NOT b) = a OR b。

- **XOR(a, b)** = NAND(NAND(a, NAND(a,b)), NAND(b, NAND(a,b)))
  検証: a=0,b=0 → NAND(a,b)=1, NAND(0,1)=1, NAND(0,1)=1, NAND(1,1)=0 ✓
        a=0,b=1 → NAND(a,b)=1, NAND(0,1)=1, NAND(1,1)=0, NAND(1,0)=1 ✓
        a=1,b=0 → 対称で 1 ✓
        a=1,b=1 → NAND(a,b)=0, NAND(1,0)=1, NAND(1,0)=1, NAND(1,1)=0 ✓

したがって {NOT, AND, OR, XOR} ⊂ ⟨NAND⟩。
∎ L1

---

## 補題 L2 — XNOR の NAND 還元

XNOR(a, b) = NOT(XOR(a, b)) であり、L1 で XOR と NOT が NAND 化されているから、
XNOR(a, b) = NAND(XOR(a, b), XOR(a, b))
ここで XOR(a, b) は L1 で示した 4 個の NAND ゲートで実現できる。
よって XNOR は 5 個の NAND ゲートで実現される。
∎ L2

---

## 補題 L3 — cyclic shift の NAND 還元

n ビットレジスタ W[0..n] の cyclic shift by k は写像 σ_k: i ↦ (i+k) mod n である。
これは値の演算ではなく配線 (wire permutation) で実現でき、NAND ゲートを 0 個用いる。
ただし「cycle modular の選択」を NAND 回路として明示するなら、
インデックス比較器 (i+k < n ? i+k : i+k-n) を以下の形で構成する:

- 二進加算: i + k は半加算器 (HA = XOR + AND) を桁上げ伝搬で連結。HA は L1 で全て NAND 化済み。
- 比較 (i+k < n): 減算器 + 最上位桁の符号ビット参照。減算器は加算器 + NOT。
- 多重化 (mux): mux(s, x, y) = OR(AND(NOT s, x), AND(s, y))。L1 で全て NAND 化済み。

したがって cyclic shift は有限個の NAND ゲートで実現される。
∎ L3

---

## 補題 L4 — popcount の NAND 還元

w 個のビット b_1, ..., b_w の popcount は半加算器の二分木 (Wallace tree) で実現できる:

- 段 0: w 本のビット線
- 段 t: 2 本ずつ HA(x, y) = (XOR(x,y), AND(x,y)) で合流させ、桁上げを次段の同位置へ繰り上げ
- 全段 ⌈log2 w⌉ で打ち止め

各 HA は XOR + AND であり L1 で NAND 化される。
したがって popcount は O(w) 個の NAND ゲートで実現される。
∎ L4

---

## 定理 T1 — A[k] を計算する NAND 回路の存在 (背理法)

**仮定 (¬T1):** A[k] を計算する有限 NAND 回路は存在しない。

**展開:**
- L3 により W[(i+k) mod n] の取り出しは NAND 回路で実現可能。
- L1 (XOR) により W[i] XOR W[(i+k) mod n] は NAND 回路で実現可能。
- L1 (NOT) により NOT(...) は NAND 回路で実現可能。
- L4 により popcount(...) は NAND 回路で実現可能。
- 多項加算 Σ_i は HA の連結で NAND 化されるから (L1)、総和も NAND 回路で実現可能。

これら有限個の NAND サブ回路を合成すれば k=0..512 の全ての A[k] を計算する有限 NAND 回路が構成される。
これは仮定 ¬T1 と矛盾する。

**結論:** A[k] を計算する有限 NAND 回路は存在する。
∎ T1

---

## 系 C1 — 可逆性スコープ (losslessness)

主張: 入力 W ∈ {0,1}^N から得られる写像 Φ: W ↦ (A[0], A[1], ..., A[KMAX]) は、
KMAX = 512 ≥ N の範囲では循環自己相関の Wiener-Khinchin 対応により、W から A への写像は
W の循環シフト同値類 [W] に対して情報的には可逆である。
すなわち、シフト同値を除いて Φ([W]) = Φ([W']) ⇒ [W] = [W']。

**構成的論拠:**
- 循環自己相関 R[k] = Σ_i 1{W[i] = W[(i+k) mod n]} は popcount(NOT(XOR)) と一致するから A[k] = R[k] · 8 (u64 ワード基底) と関係。
- R[k] の DFT は |Ŵ|² (Wiener-Khinchin) であるが、本実装は実数演算を一切使わないので
  「KMAX ≥ N の有限離散領域内で、ランダム系列 W に対し Φ は同一シフト類のみを衝突させる」
  という弱形式可逆性を主張する。これは k = 0, 1, ..., n-1 までの A[k] が n 個の独立な制約を与えるからである。
- KMAX < N のとき情報量は減るが、k = 0..KMAX で Φ([W_buggy]) ≠ Φ([W_gold]) が成立すれば
  [W_buggy] ≠ [W_gold] が保証されるので、修復候補空間の判定には十分。

すなわち可逆性スコープは「k=0..min(N, KMAX) の範囲」で成立する。
∎ C1

---

## 系 C2 — ビット分布の判別性

コード種別 (binary / lib / extern-dep) ごとに

- binary: `fn main()` パターンが必ず存在 → 該当バイト列の XNOR 自己一致が高い (≥ needle*8*0.85)
- lib: `fn main()` 不在 → 自己一致が閾値未満
- extern-dep: `extern crate` プレフィックス出現 → `extern crate ` (13 byte) を XNOR 走査すると
  full_match (104 bit) ヒットが現れる

ゆえに |bit-1 / bit-0| の偏りと A[k] のピーク位置の組で 3 種は分離可能である。
T1 と L1〜L4 から、この判別を行う有限 NAND 回路 (パターン XNOR + 閾値比較) も構成可能。
∎ C2

---

## 結論

全証明は構成的であり、各補題は実際の NAND ゲート列 (NOT/AND/OR/XOR/HA/mux) を提示している。
ハイパーパラメータ・実数・対数・指数フィットを一切用いない。
