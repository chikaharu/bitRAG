# E67 集約レポート: u4 二段ゲートパイプライン 全網羅解析

## 実験概要

**入力**:
- A = buggy コードの u4 nibble ヒストグラム presence (各ニブル: 0/1)
- B = gold_vocab u4 presence (leave-one-out OR)

**パイプライン**:
```
intermediate = gate1(A, B)
target_fp    = gate2(intermediate, B)
→ super-hunk 探索の目標 fingerprint として使用
→ 真の gold fingerprint との gap_closure / mono_ratio を計測
```

**規模**: gate1 × gate2 = 8 × 8 = 64 組み合わせ × 5 ファイル = 320 測定値

---

## 核心発見: u4 presence 飽和定理

```
定理: Rust ソースコードの u4 nibble presence は常に全飽和 (16/16)
証明: 任意の Rust ファイルは ASCII 印字可能文字・制御文字・バイト値を
      網羅するため、0x0〜0xF のニブル値がすべて出現する
結果: A_presence = B_presence = [1,1,...,1] (16 bits 全 1)
```

これにより gate1 の出力は 2 クラスに縮退:

| gate1 | (1,1) の出力 | 中間 presence | 分類 |
|-------|------------|-------------|------|
| AND   | 1          | 全 16 ON     | Class F (Full) |
| OR    | 1          | 全 16 ON     | Class F |
| XNOR  | 1          | 全 16 ON     | Class F |
| XOR   | **0**      | 全 16 OFF    | Class E (Empty) |
| NOR   | **0**      | 全 16 OFF    | Class E |
| NAND  | **0**      | 全 16 OFF    | Class E |
| AND_NOT | **0**   | 全 16 OFF    | Class E |
| NOT_AND | **0**   | 全 16 OFF    | Class E |

---

## 8×8 gap closure マトリクス (5ファイル平均)

```
gate2 →      AND    OR    XOR    NOR   NAND  AND_NOT NOT_AND  XNOR
gate1 ↓    ──────────────────────────────────────────────────────
AND    [F]  -26.55 -26.55  -3.56 -3.56  -3.56  -3.56  -3.56 -26.55
OR     [F]  -26.55 -26.55  -3.56 -3.56  -3.56  -3.56  -3.56 -26.55
XNOR   [F]  -26.55 -26.55  -3.56 -3.56  -3.56  -3.56  -3.56 -26.55
           ─────────────────────────── Class F (3行 同一) ────────
XOR    [E]   -3.56  0.000  0.000 -3.56  -3.52  0.000  -3.56  -3.56
AND_NOT[E]   -3.56  0.000  0.000 -3.56  -3.52  0.000  -3.56  -3.56
NOT_AND[E]   -3.56  0.000  0.000 -3.56  -3.52  0.000  -3.56  -3.56
           ─────────────────────────── Class E-A (XOR構造) ────────
NOR    [E]   -3.56 -27.32 -27.32 -3.56  -3.52  -3.56 -27.32  -3.56
NAND   [E]   -3.56 -27.32 -27.32 -3.56  -3.52  -3.56 -27.32  -3.56
           ─────────────────────────── Class E-B (NOR構造) ────────
```

凡例: 0.000 = 中立（最良）、最悪 = -81.8（type-check-defaults単体）

---

## Class 別の構造解析

### Class F (AND/OR/XNOR): intermediate = 全 16 ON

gate2 の第 2 段も (1, 1) 入力で同じ二値分岐:

| gate2(1,1) | 出力 | gc 平均 | 解釈 |
|-----------|------|--------|------|
| AND/OR/XNOR → 1 | 全 16 ON | **-26.55** | gold_vocab 全体を target に → 逆方向 |
| XOR/NOR/NAND/AND_NOT/NOT_AND → 0 | 全 OFF | **-3.56** | 空 target → 強制マージ |

### Class E-A (XOR/AND_NOT/NOT_AND): intermediate = 全 16 OFF

gate2 の動作: (0, B=gold_vocab) で B_presence=1

| gate2(0,1) | 出力 | gc 平均 | 解釈 |
|-----------|------|--------|------|
| OR/XOR/NOT_AND → 1 (B側選択) | buggy コピー退化 | **0.000** | 情報なし、neutral |
| AND/NOR/AND_NOT/XNOR → 0 | 全 OFF | **-3.56** | 空 target → 強制マージ |
| NAND → 1 (全 ON) | 全 ON | **-3.52** | 全 target ≈ 強制マージ |

### Class E-B (NOR/NAND): intermediate = 全 16 OFF

実装の差により OR/XOR/NOT_AND の解釈が Class E-A と異なる:

| gate2(0,1) | gc 平均 | 差異 |
|-----------|--------|------|
| OR/XOR/NOT_AND | **-27.32** | gold_vocab target → 大きな負 |
| AND/NOR/AND_NOT/XNOR | **-3.56** | Class E-A と同一 |

---

## 最良・最悪の組み合わせ

### 最良 (gc = 0.000 = 中立)

| gate1 | gate2 | 意味 |
|-------|-------|------|
| XOR   | OR    | (∅) OR gold_vocab → buggy copy |
| XOR   | XOR   | (∅) XOR gold_vocab → buggy copy |
| XOR   | AND_NOT | (∅) AND_NOT gold_vocab → buggy copy |
| AND_NOT | OR  | 同上 |
| AND_NOT | XOR | 同上 |
| AND_NOT | AND_NOT | 同上 |
| NOT_AND | OR  | 同上 |
| NOT_AND | XOR | 同上 |
| NOT_AND | AND_NOT | 同上 |

→ 全9組み合わせで gc = 0.000。しかし全て「退化（buggy コピー）」= 情報なし

### 最悪 (gc ≈ -81.8 単体、平均 -26.55)

- gate1 ∈ {AND, OR, XNOR} × gate2 ∈ {AND, OR, XNOR}
- 全 9 組み合わせ
- 原因: 両段で全 16 ON → gold_vocab 全体が target → u4 頻度が buggy と真逆

---

## E63〜E67 系列 gap closure 比較

| 実験 | 手法 | 最良 gc 平均 | 最悪 gc 平均 |
|------|------|------------|------------|
| E63 | rustc suggestion | -0.102 | -0.102 |
| E64 | NOT(A)∧B (u8) | -2.526 | -2.526 |
| E65a | A∧B (u8, buggy freq) | **-0.015** | -0.015 |
| E66 | 8種 u8 単段演算 | -0.015 (AND_NOT最良) | -21.6 |
| **E67** | **64種 u4 二段演算** | **0.000 (9組)** | **-26.6** |

→ E67 の「最良」は 0.000 で E65a (-0.015) をわずかに上回るが実質 **退化（情報なし）**
→ 真の意味での改善は存在しない

---

## 重要な構造的知見

### 知見 1: 飽和による 64→3 の縮退

64 通りの gate1×gate2 組み合わせが、実質 3 クラスに縮退:

```
Class X (gc ≈  0.000): 退化クラス（9通り）      → 情報なし
Class Y (gc ≈ -3.56):  強制マージクラス（39通り） → E64 パラドックス継続
Class Z (gc ≈ -26.5):  最悪クラス（16通り）       → gold_vocab 全体target
```

### 知見 2: gate2 の (0, 1) 解釈が実装間で不一致

Class E の gate2=OR 結果:
- XOR/AND_NOT/NOT_AND 実装 → gc=0.000 (buggy コピー)
- NOR/NAND 実装 → gc=-27.32 (gold_vocab コピー)

同じ (0,1)→1 の結果でも、実装の target_fp 構築方法が異なる。
統一実装で再実験すると NOR/NAND も gc=0.000 になる可能性がある。

### 知見 3: u4 presence は fingerprint として不適

u4 (nibble) の presence ベクトルは常に飽和 → 完全に情報を失う。
u4 で意味を持つのは **頻度** (frequency) であり、**presence (0/1)** ではない。

---

## 結論: 語彙×ビット演算アプローチの理論的限界確定

E63〜E67 の実験系列を通じて:

1. **rustc suggestions** → 正解方向に向かない（E63）
2. **leave-one-out gold_vocab** × **任意のビット演算** → gc > 0 なし（E64〜E66）
3. **u4 二段ゲートパイプライン** → 飽和により縮退、改善なし（E67）

**命題**: leave-one-out gold_vocab に基づく有限体ビット演算の有限群では、
対象ファイルの true gold fingerprint 方向への移動を実現できない。

---

## 次の実験方向 (E68 候補)

### 方向 A: u4 頻度ベクトル（presence ではなく frequency）
- `u4_freq[n] = count of nibble n in all bytes` (16次元連続ベクトル)
- 飽和問題を回避、差分が意味を持つ
- rustc エラースパンの位置と組み合わせた部分的 fingerprint

### 方向 B: 確率的 nibble 変換サンプリング
- buggy コードの各バイト位置をランダムに nibble 置換
- rustc エラーカウントを oracle として合格/不合格を判定
- E62 の super-hunk 探索とは独立した「ランダムウォーク」型アプローチ

### 方向 C: gram 次数の昇格 (u8 bigram = u16)
- 隣接バイトペアの出現頻度 = 65536 次元
- E66 の u8 単段を "コンテキスト" 込みで拡張
- 飽和は u4 より起きにくい（vocabulary が sparse になる）
