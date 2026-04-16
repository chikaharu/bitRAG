# E67 gate1=XOR: 新知見

## 確認された知見

### K1: u4 ニブル空間は presence ベース演算に対して飽和する

**事実**: 全ファイルで gate1=XOR の中間フィンガープリントが 0/16 nibble。

**メカニズム**:
- Rust ソースファイルは ASCII 印字文字・空白・改行を含む
- これらのバイト値は十分多様で、upper nibble と lower nibble の全16値（0x0〜0xF）を網羅する
- 結果として presence ベクトルは常に [1,1,1,...,1]（全16エントリ = 1）
- XOR(全1, 全1) = 全0 → 空の中間フィンガープリント

**数値**:
```
intermediate nibbles: 全5ファイルで 0/16
```

### K2: gate2 の挙動は中間が空のとき完全に決定的

中間フィンガープリントが空（0/16）のとき：

| gate2 | 最終ターゲット | gc 平均 |
|------|-------------|--------|
| OR, XOR, AND_NOT | buggy のコピー | ≈ 0.000 |
| AND, NOR, NOT_AND, XNOR | 空集合 | 大きな負 |
| NAND | 全16エントリ ON | 大きな負 |

buggy のコピーとなる gate2（OR/XOR/AND_NOT）は gc≈0 で、
「手を加えない」操作と等価。劣化しないが改善もしない。

### K3: u4 粒度は gap_closure 観点で u8 より改善しない

E66（u8 単段）と比較:

| 指標 | E66 u8 XOR | E67 u4 gate1=XOR+gate2=XOR |
|-----|-----------|--------------------------|
| gc 平均 | -4.241 | **+0.000** |
| mono_ratio | 全ファイル ✓ | 全ファイル ✓ |

u4+XOR/OR/AND_NOT の gc=0 は「改善」ではなく「無効化」（buggy コピー）。
真の正の gap_closure は達成されていない。

### K4: super-hunk 単調率は全パターンで ≥ 0.33 を維持

u4 ヒストグラムを用いた super_hunk_algo は単調率を悪化させない。
typeid-consistency のみ mono=0.33（NM=2）が残るが、これは u8 版と同じ。

### K5: u4 presence ベース fingerprint の根本的限界

**結論**: u4 粒度の presence ベース fingerprint は Rust ソースコードには不適切。
- 全ニブル値が常に飽和 → 差異情報がゼロ
- 有効な粒度は presence が疎になる空間（u8 以上、またはトークン空間）

## 実験系列への影響

| 系列 | 示唆 |
|-----|------|
| E67 gate1=AND | AND(全1,全1)=全1 → 常に全16エントリ ON → 同様に退化 |
| E67 gate1=OR  | OR(全1,全1)=全1 → 同上 |
| E67 gate1=NOR | NOR(全1,全1)=全0 → 空 → E67-XOR と同じ問題 |
| 全 E67 サブタスク | u4 presence 飽和問題により同様の結果が予想される |

## 推奨次ステップ

1. **u4 freq ベース演算**: presence(0/1) の代わりに frequency 差分を使う
   - `|a[i] - b[i]|` または `max(a[i], b[i]) - min(a[i], b[i])`
2. **u8 二段ゲート**: u8 空間（256エントリ）での presence XOR + gate2 パイプライン
3. **トークン空間 fingerprint**: バイト値でなく Rust トークン種別を使う（非飽和が期待できる）
