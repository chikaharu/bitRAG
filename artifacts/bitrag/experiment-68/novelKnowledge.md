# E68: 新発見 (novelKnowledge)

## NK-E68-01: C4.1は「物理的不可能」ではなく「アルゴリズム制限」

exhaustive 探索 (1537 変異, 重複除去済み) において:

- H_buggy=7 から H_min_SNV=1 への真の意味論的改善が SNV で達成
- H < H_buggy を達成する変異: 681 件
- 単一変異での H=0 (完全修正) は達成不可能

**C4.1 の正確な命題**:
> **実験的観察 E68-O1**: penMask 飽和状態の ensemble29 アルゴリズムは
> H=2 状態から H≤1 への脱出変異を発見できない。
> 変異 μ* は候補空間に存在するが、ペナルティスコアで阻害される。

## NK-E68-02: nibble gram の完全独立性確認

φ(i32) ∩ φ(String) = **0 bits** (1024 ビット空間で完全に独立)

penMask での i32 ブロックは String 由来のビット波及ではなく、
i32 自体が failed candidate として使われた履歴に起因する。

## NK-E68-03: 経路妨害メカニズムの同定

H 修正経路上のトークン (i32, Vec, String, Copy 等) が早期ステップで
失敗候補として試行されると penMask に蓄積され、後続ステップで
同じトークンがブロックされる「経路妨害 (path contamination)」が発生。

これが H=2 天井の主因であり、penMask のリセットや探索多様化が
次の実験 (E69以降) の方向性となる。

## NK-E68-04: 構文エラーアーティファクトの同定

INSERT/DEL/CNV 変異が文法的に無効な中間状態を生成すると、
rustc が意味解析前に中断し H=1 と計測される偽陽性が発生する。
rustc エラーカウントには "aborting due to N previous errors" の N を
使用することで構文エラーも正確に計上できる。

---

## NK-E68-05: oracle 誘導 nibble ウォークで H 削減可能 (E68-walker)

greedy hill climbing + nibble 変換 + rustc oracle の組み合わせで
H の削減が達成できることが実験的に確認された（固定シード: 0x00680000cafebabe）:

- type-check-defaults: **H=7 → H=1** (2 件の nibble 変換で 85.7% 削減, gc_H=+0.8571)
- typeid-consistency: H=2 → H=1 (1 件の nibble 変換で 50% 削減, gc_H=+0.5000)
- 受理率: 0-2% (100 試行中 0〜2 件受理)
- 平均 gc_H = **+0.2714**

nibble 変換（1 バイトの上位/下位 nibble 置換）は意味論的に盲目だが、
rustc oracle が「有効な変異」を正確に識別できるため greedy walk は機能する。

## NK-E68-06: u4 frequency vs presence — gc_u4 符号の逆転（固定シード確認）

固定シード (0x00680000cafebabe) による再現可能な実験結果:

| 手法 | 平均 gc_u4 | 符号 |
|------|-----------|------|
| E66 u8単段 XOR | -4.241 | 負 |
| E67 u4二段 XOR | -3.560 | 負 |
| E68-walker (oracle誘導) | **+0.0049** | **正** |

- presence ベース（E66/E67）では全ゲートで gc_u4 < 0
- frequency + oracle 誘導ウォークでは gc_u4 = **+0.0049**（正値）
- エラーを削減した nibble 変換は同時に u4 頻度を gold 方向に移動させており、
  「意味的に有効な nibble 変換は頻度空間でも gold 方向」という整合性を示す

## NK-E68-07: nibble 変換の確率的有効変異密度

nibble 変換の有効変異密度（エラーを減らす変換の割合）:
- type-check-defaults: 2% (2件受理/100試行, H_start=7)
- typeid-consistency: 1% (1件受理/100試行, H_start=2)
- H=1 のファイル: 0% (これ以上は改善不能)

H > 1 のファイルに対し nibble 変換が 1-2% の確率で有効であることが分かった。
1000 試行なら ≈10-20 件の改善ステップが期待でき、多段改善の可能性が示唆される。
