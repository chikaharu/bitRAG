# Contributing to bitRAG

このリポジトリは Replit エージェントとの協働で日々ビルドされており、
これまで「進捗保存」「ロールバック」「Plan/Build モード遷移」「マージ前
コミット」など **作業セッションの状態を記録するためのメタコミット** が
履歴に多数混入してきた (直近 100 コミット中 13 件)。

このルールは **今後の運用** にのみ適用する。既存履歴の遡及書き換え
(force-push / squash) は行わない。

## 1. メタコミットは `chore(<kind>):` プレフィックスを必須とする

Replit エージェントが自動生成する作業セッション系コミットは、
以下の prefix のいずれかで始める。これにより `git log --grep` で
研究信号 (実装・実験・ドキュメント) と運用ノイズを 1 行で分離できる。

| 旧来パターン                              | 新ルール (forward-only)         |
| ----------------------------------------- | ------------------------------- |
| `Saved progress at the end of the loop`   | `chore(progress): <subject>`    |
| `Restored to <sha>`                       | `chore(restore): <to-sha>`      |
| `Transitioned from Plan to Build mode`    | `chore(plan): plan→build`       |
| `Transitioned from Build to Plan mode`    | `chore(plan): build→plan`       |
| `Git commit prior to merge`               | `chore(merge): pre-merge snapshot` |
| (汎用バックアップ)                        | `chore(backup): <subject>`      |

## 2. 研究信号系のコミットは Conventional Commits に寄せる

| 種別               | prefix     | 例                                                |
| ------------------ | ---------- | ------------------------------------------------- |
| 機能追加           | `feat:`    | `feat(matrix): add masked IDF builder`            |
| バグ修正           | `fix:`     | `fix(iso): clamp len before multiplication`       |
| リファクタ         | `refactor:`| `refactor(eval): extract greedy_cover_idf`        |
| 実験記録           | `exp:`     | `exp(E210): ablate sign2 plane count`             |
| ドキュメント       | `docs:`    | `docs(readme): add MAIN-B link`                   |
| テスト             | `test:`    | `test(idf): add empty-corpus regression`          |
| パフォーマンス     | `perf:`    | `perf(bitset): switch to u64 chunks`              |
| ビルド/CI          | `build:` / `ci:` | `ci: gate clippy on stable`                 |

## 3. 1 PR = 1 review = 1 squash commit (全リポジトリ共通)

[`chikaharu/tren-crc`](https://github.com/chikaharu/tren-crc) で先行
採用している運用を bitRAG にも適用する。

- PR は **squash merge** で main に取り込む (merge commit / rebase
  merge は使わない)。
- マージ後の commit subject は PR 本体の subject を採用し、
  Conventional Commits prefix を付ける。
- レビュー観点と同じ粒度でコミットを切る (1 PR = 1 論点)。

## 4. `tren-crc` 系リポジトリの追加ルール

[`chikaharu/tren-crc`](https://github.com/chikaharu/tren-crc) と
[`chikaharu/tren`](https://github.com/chikaharu/tren) では、
4 段ブランチ (`main → future → develop → experiment`) と
**`develop ⇄ experiment` 厳格交互 author** リレー運用を行う。
詳細は [`tren-crc/COMMIT_RULE.md`](https://github.com/chikaharu/tren-crc/blob/main/COMMIT_RULE.md)
を参照。bitRAG 自体は単一 `main` 運用で、このリレールールは適用しない。

## 5. 適用範囲

- このルールは **このコミット以後の新規コミット** にのみ適用する。
- 既存メタコミットは履歴の証跡として残し、`git log --grep '^chore'`
  で新ルール採用日以降のメタを抽出することで運用評価を行う。
- ルール違反コミットは PR レビュー時に rename を要求する
  (force-push 禁止のため、新規コミットを上に積んで打ち消すか、
  reviewer が squash merge 時に rename する)。

## 関連リポジトリのライフサイクル方針

| リポジトリ                                                                       | 状態     | 用途                                       |
| -------------------------------------------------------------------------------- | -------- | ------------------------------------------ |
| [`chikaharu/bitRAG`](https://github.com/chikaharu/bitRAG)                        | active   | 本リポジトリ。retrieval engine 本体        |
| [`chikaharu/bitGradient`](https://github.com/chikaharu/bitGradient)              | active   | Discrete Gradient Descent 形式化 (Cor 4)   |
| [`chikaharu/bitrag-int-diag`](https://github.com/chikaharu/bitrag-int-diag)      | active   | 補題 A bitrag-int-diag (appendix)          |
| [`chikaharu/bitAgent`](https://github.com/chikaharu/bitAgent)                    | active   | recall ゲートスコアの append-only ログ     |
| [`chikaharu/tren`](https://github.com/chikaharu/tren) / `tren-crc` / `bomb-ttl`  | active   | 別系列 (CRC / TTL ベンチ群)                |
| [`chikaharu/image`](https://github.com/chikaharu/image)                          | archived | 2016 のスクラッチ                          |
| [`chikaharu/agent`](https://github.com/chikaharu/agent)                          | archived | empty placeholder                          |
| [`chikaharu/test`](https://github.com/chikaharu/test)                            | archived | perl verifier 1 ファイルのスクラッチ       |
