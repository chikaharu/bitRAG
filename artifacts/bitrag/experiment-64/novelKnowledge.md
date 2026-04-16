# E64 新知識

## 「強制マージパラドックス」の発見

**命題**: 補集合 fingerprint (NOT buggy ∩ gold_vocab) は true gold の
fingerprint 近似として機能しない（precision ≈ 0、gap closure < 0）。

しかし、補集合を super-hunk の選択基準として用いると
**全5件で最終距離 = 0.0、単調率 = 1.00** という完全正解が得られる。

**解明**: diff(buggy, true_gold) から生成した hunk 列を
"遠すぎる目標" に向かって super-hunk マージすると:
→ 全 hunk が非単調と判定 → 強制マージ → 1ステップで true gold

これは「目標が悪すぎると探索が自明化する」という逆説。

## fingerprint 近似と経路選択の分離

E64 は fingerprint の「近似精度」と「経路選択有効性」が独立することを示した:

- bad fingerprint → good convergence（強制マージによる自明性）
- good fingerprint → bad convergence（E63: rustc suggestion で単調率 0）

これらは逆の失敗モードを持つ。

## 補集合の本質的限界

gold_vocab = 他ファイルの OR は「対象ファイル固有のバイト」を含まない。
complement = "別のバグに固有のバイト" = 雑音。
→ leave-one-out 補集合は「同種のバグ列」がなければ機能しない。

## 次の実験への示唆

本当の補集合実験 (E65) では:
- diff 候補を buggy→fictional_gold から生成（true gold の diff を使わない）
- fictional_gold を「補集合バイトを具体的なトークンで埋めた」コードとして構築
- 経路の質（monotone rate）と終端の質（final dist）を true gold 基準で独立評価
