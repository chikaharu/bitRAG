# E67 gate1=AND — novelKnowledge

## 確立された知識

### K1: u4 nibble 空間の AND は常に全飽和する（ソースコードでは）
**事実**: 全5ファイル全てで gate1=AND の中間フィンガープリントは 16/16 presence となった。

**理由**: 一般的なRustソースコードはASCII文字を使用し、0x00〜0x7F の範囲の文字を含む。これらの上位nibble（0x0〜0x7）と下位nibble（0x0〜0xF）は多種多様な文字の組み合わせにより全16ニブルが必ず網羅される。したがって buggy と gold_vocab の両方が 16/16 presence を持ち、ANDも 16/16 になる。

**含意**: ソースコードの u4 fingerprint への AND 演算は情報フィルタとして機能しない。presence-based AND はソースコードドメインでは恒等変換に近い。

### K2: 二段パイプラインの gate2 多様性は gate1=AND 飽和時に消失する
**事実**: 中間フィンガープリントが 16/16 presence かつ gold_vocab も 16/16 presence の場合：
- gate2 ∈ {AND, OR, XNOR} → 16/16 presence（同一結果）
- gate2 ∈ {XOR, NOR, NAND, AND_NOT, NOT_AND} → 0/16 presence（同一結果）

**数学的根拠**: A=全1, B=全1 の場合の真理値表：
- AND(1,1)=1, OR(1,1)=1, XNOR(1,1)=1 → 全エントリ 1
- XOR(1,1)=0, NOR(1,1)=0, NAND(1,1)=0, AND_NOT(1,1)=0, NOT_AND(1,1)=0 → 全エントリ 0

**含意**: gate1=AND による飽和が gate2 の全多様性を2クラスに縮退させる。二段パイプラインは gate1 が選択的でないと無意味になる。

### K3: E67 (u4 二段) vs E66 (u8 単段) — XOR系のみ軽微改善
**数値結果**（平均 gap closure）:

| gate2 | E66(u8単段) | E67 u4/gate1=AND | 差 |
|-------|------------|-----------------|-----|
| AND   | -21.420    | -26.549         | ▼ 悪化 |
| OR    | -21.644    | -26.549         | ▼ 悪化 |
| XOR   | -4.241     | -3.560          | ▲ +0.681 改善 |
| NOR   | -2.522     | -3.560          | ▼ 悪化 |
| NAND  | -2.527     | -3.560          | ▼ 悪化 |
| AND_NOT | -2.485  | -3.560          | ▼ 悪化 |
| NOT_AND | -4.243  | -3.560          | ▲ +0.683 改善 |
| XNOR  | -21.420    | -26.549         | ▼ 悪化 |

**結論**: u4粒度の二段 AND→gate2 パイプラインは全体として E66 より悪化。XOR と NOT_AND のみ 0.68 程度の軽微な改善が見られたが、それでも gap closure は大きく負（-3.56）。

### K4: 空ターゲットの gap closure はファイル依存性がある
**事実**: gate2=XOR（空ターゲット 0/16）の gc 値：
- type-ascription: -0.9544
- type-check-defaults: -9.4589
- type-unsatisfiable: -2.0412
- typeid-consistency: -5.2485
- verbose: -0.0972

**解釈**: 空ターゲット（ゼロベクトル）への gap closure は `1 - dist(zero, gold) / dist(buggy, gold)` に等しい。dist(zero, gold) = ||gold_u4|| = gold の u4 ノルム。この値がファイル毎に異なるため gc もファイル依存となる。

### K5: super_hunk の単調率パターン
- gate1=AND 飽和（16/16 target）→ typeid 以外は単調（mono=1.00）、平均 0.80
- 空 target（0/16）→ typeid 以外は単調（mono=1.00）、平均 0.87
- どちらの場合も gap closure は大きく負であり、単調率が高くても改善にはつながらない

**含意**: mono=1.00 は super_hunk が正常動作（hunk 統合不要）を示すが、target の質が悪ければ高単調率でも正解方向には向かわない。

## 総合結論

E67 gate1=AND（u4 二段パイプライン）は **E66（u8 単段）と同様、全ゲートで負の gap closure** を記録し、改善仮説は棄却された。主因は u4 nibble 空間での AND 演算の情報飽和である。二段パイプラインが有効に機能するには gate1 が情報選択的（非飽和）でなければならない。今後は gate1=XOR（差集合生成）や u8 二段パイプラインの検証が必要。
