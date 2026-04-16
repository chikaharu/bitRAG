# E67 gate1=AND — novelHypothesis

## 観察から生まれた仮説

### H1: u4 nibble 空間の「全飽和」問題
**観察**: gate1=AND の中間フィンガープリントは全ファイルで 16/16 presence（全ニブルが存在）となった。

**仮説**: u4（16エントリ）は粒度が粗すぎる。一般的なソースコードは0x0〜0xFの全ニブルを必ず含むため、任意の2文書のANDは常に全エントリが存在する。これは「nibble-space saturation」と呼べる現象であり、u4ではANDが有意な情報フィルタとして機能しない。

**検証方法**: u4 AND の中間フィンガープリントが各ドキュメントペアで常に 16/16 になるかを統計的に確認する（E67の他gate1パターンでも同様に発生するはずだが、OR/XOR等では挙動が変わる）。

### H2: 二段パイプラインの自明化（AND飽和時）
**観察**: gate1=AND が全飽和すると、gate2=AND と gate2=OR と gate2=XNOR が同一の結果（16/16 presence）になり、gate2=XOR/NOR/NAND/AND_NOT/NOT_AND が全て 0/16 presence となった。

**仮説**: gate1=AND が飽和する（中間=全存在）場合、gate2の演算は binary collapse を起こす：
- 「中間(全)∧何か」系（AND/OR/XNOR） → 全存在
- 「中間(全)⊕何か」系（XOR/AND_NOT/NOT_AND/NOR/NAND） → 全不在

つまり gate1=AND は gate2の多様性を消去する。二段パイプラインの意義が失われる。

**検証方法**: gate1=OR を使えば中間が全飽和になり得るが（やはり全存在）、gate1=XOR なら差集合が生まれる。E67の他gate1タスクで確認可能。

### H3: 空 target (0/16 presence) の gap closure
**観察**: gate2={XOR, NOR, NAND, AND_NOT, NOT_AND} は全て 0/16 presence で、gc は -0.95〜-9.46 の範囲（E66のXOR -4.24 と比較して XOR は ▲+0.68 改善）。

**仮説**: 空のターゲット（全エントリゼロ）に向かう super_hunk は「ゼロベクトルに近い文書」を目指してhunkを適用しようとする。これはある意味「コードを消去する」方向への誘導であり、gap closure は常に負になる。ただし u4 粒度では u8 よりも個別文書間の差異が小さく（16 vs 256エントリ）、相対的に損失が小さい可能性がある。

**検証方法**: 空ターゲット時の gap closure の理論下限を分析する（buggy と gold の u4 距離比較）。

---

## 次実験への提言

1. **gate1=XOR**: 中間フィンガープリントが飽和しない唯一の可能性（差集合）→ E67 gate1-XOR タスクで検証
2. **u8 二段パイプライン**: u4飽和問題を避けるために u8 空間で二段ゲートを試す
3. **freq差分アプローチ**: presence ではなく freq の差（A_freq - B_freq）を使った連続値ゲート
