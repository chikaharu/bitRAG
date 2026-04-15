---
name: chat-context-compress
description: チャット履歴を bitRAG planner で圧縮し replit.md の専用セクションに書き込む。Planning Agent がコンテキスト肥大化を防ぐために使う。
---

# Chat Context Compress

## 発動条件

以下のような要求があったときにこのスキルを使う:

- 「チャット履歴を圧縮して」
- 「コンテキストを replit.md に埋め込んで」
- 「過去の会話を要約して replit.md に保存して」
- 「コンテキストウィンドウを節約したい」
- 「セッションの進捗を圧縮して記録して」

## 概要

`compress.mjs` を実行するだけで:

1. stdin またはファイルからチャット履歴テキストを受け取る
2. Rust バイナリ `bitrag-planner` を呼び出す (未ビルドなら自動ビルド)
3. Greedy Set Cover で指定比率以内に圧縮する
4. `replit.md` の `<!-- chat-context-start -->...<!-- chat-context-end -->` セクションを置換または末尾追加する
5. 入力/出力文字数・圧縮率・タイムスタンプをコンソールに表示する

**API サーバー不要。Rust バイナリを直接呼び出す。**

## 実行コマンド

```bash
# stdin からチャット履歴を渡す (最も一般的)
cat chat-history.txt | node .agents/skills/chat-context-compress/compress.mjs

# ファイル指定
node .agents/skills/chat-context-compress/compress.mjs --input chat-history.txt

# 圧縮率を指定 (デフォルト 0.10 = 10%)
node .agents/skills/chat-context-compress/compress.mjs --input chat-history.txt --ratio 0.15

# 書き込み先を指定 (デフォルト: ワークスペースルートの replit.md)
node .agents/skills/chat-context-compress/compress.mjs --input chat-history.txt --replit-md ./replit.md

# 圧縮クエリを指定 (デフォルト: "compress chat history for context window management")
node .agents/skills/chat-context-compress/compress.mjs --query "rust compile error correction experiments"
```

## オプション

| フラグ | デフォルト | 説明 |
|--------|-----------|------|
| `--ratio` | `0.10` | 圧縮率 (0.01〜1.0)。10% = 入力の10%以内に圧縮 |
| `--input` | (stdin) | 入力ファイルパス |
| `--replit-md` | `replit.md` | 書き込み先ファイルパス |
| `--query` | (デフォルト文字列) | 圧縮の方向性を示すクエリ文字列 |

## replit.md セクション形式

`replit.md` に以下のマーカーで囲まれたセクションを書き込む。
何度実行しても**冪等** — 同じマーカー区間を上書きする。

```markdown
<!-- chat-context-start -->
<!-- generated: 2026-04-15T12:00:00.000Z -->

## チャットコンテキスト圧縮

**クエリ**: compress chat history for context window management

### 統計

| 項目 | 値 |
|------|----|
| 入力 | 12,345 文字 (≈3,527 トークン) |
| 出力 | 1,234 文字 (≈353 トークン) |
| 圧縮率 | 10.0% |
| クエリカバレッジ | 85.3% |

### 圧縮コンテキスト

<!-- L1 -->
(選択されたチャット段落...)

---

<!-- L42 -->
(次の段落...)

<!-- chat-context-end -->
```

## 依存バイナリ

- **パス**: `artifacts/bitrag/experiment-34/rust/target/release/bitrag-planner`
- **未ビルドの場合**: `compress.mjs` が自動的に `cargo build --release` を実行する
- **ビルド所要時間**: 約30秒 (初回のみ)

## 使用例

Planning Agent がセッション開始時にコンテキストを圧縮して記録する:

```bash
# セッション内のチャット内容を圧縮して replit.md に埋め込む
echo "$(cat /tmp/session-log.txt)" | node .agents/skills/chat-context-compress/compress.mjs --ratio 0.10
```

## 注意事項

- `--ratio 0.10` は入力の10%以内に圧縮する (厳密な上限)
- 段落単位 (空行区切り) で選択されるため、行単位ではない
- 圧縮アルゴリズム: IDF²加重 Greedy Set Cover (n-gram カバレッジ最大化)
