# bitRAG

Bit-vector retrieval engine. F2 主成分・nibble ハッシュ・整数 IDF・
Sign2 多平面ハッシュ・ビット集合 PPR を統合した、float を一切使わない
**整数のみの retrieval kernel**。

## 関連リポジトリ

- [`chikaharu/bitrag-theorems`](https://github.com/chikaharu/bitrag-theorems) — bitRAG 主定理 MAIN-B (F2 retrieval scaling law)・Lemma T5・Corollary C を独立形で公開した citable companion paper repo。
- [`chikaharu/bitGradient`](https://github.com/chikaharu/bitGradient) —
  本リポジトリから派生した **Discrete Gradient Descent (DGD)** の
  形式化。bitRAG 主定理 MAIN-B の **Corollary 4** (整数勾配降下) を
  Rust trait として独立 crate 化。
- [`chikaharu/bitrag-int-diag`](https://github.com/chikaharu/bitrag-int-diag) —
  bitRAG の整数性質に関する **補題 A** (appendix 扱い)。
- [`chikaharu/bitAgent`](https://github.com/chikaharu/bitAgent) —
  bitRAG main の recall ゲートスコアを記録する append-only ログ。

## コミット規約

新規コミットは [`CONTRIBUTING.md`](CONTRIBUTING.md) のルールに従う:

- メタコミット (進捗保存・ロールバック・モード遷移など) は
  `chore(<kind>):` プレフィックス必須。
- 研究信号系 (機能追加・実験・修正) は Conventional Commits
  (`feat:` / `fix:` / `exp:` / `docs:` / …) を使用。
- PR は **squash merge** で main に取り込む (1 PR = 1 review =
  1 squash commit)。

詳細は [`CONTRIBUTING.md`](CONTRIBUTING.md) を参照。

## ライセンス

未指定 (個別作品単位で扱いを判断)。
