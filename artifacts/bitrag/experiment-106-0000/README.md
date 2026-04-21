# jarus — JApanese RUst Synthesizer

実験日: 2026-04-21

## 概要

日本語の説明文から Rust コードを生成するハイブリッドパイプライン。

```
① Cerebras（LLM, llama3.1-8b）
   日本語 → Rust 英語キーワード展開
   "ハッシュマップで文字列を数える" → "HashMap std collections fn count struct enum"

② bitRAG 検索（whitened cos_D, E103-0000 実装）
   IDF² 対角行列 D で空間を等方化:
     cos_D(q,s) = ⟨q,s⟩_D / √(G_qq · G_ss)   — $\cos_D$
   整数近似: cos_ppm = inner × PPM / isqrt(G_qq × G_ss)
   → コーパス (dataset-rustc-ui/pass) から上位スニペット取得

③ greedy 合成 + rustc --emit=metadata 検証
   use → type → fn の順に連結、失敗時は最低密度スニペットをドロップ
   最大 20 反復
```

## 実行方法

```sh
# ワークスペースルートから
cargo build --manifest-path artifacts/bitrag/experiment-106-0000/Cargo.toml --release
export CEREBRAS_API_KEY="csk-..."

# 単発クエリ（LLM あり）
./artifacts/bitrag/experiment-106-0000/target/release/jarus \
  --query "ハッシュマップで文字列の出現回数を数える" \
  --name hashmap

# LLM なし（--no-llm）でキーワードをそのまま検索
./artifacts/bitrag/experiment-106-0000/target/release/jarus \
  --query "HashMap std collections fn count" \
  --no-llm --name hashmap_kw

# バッチ実行（6サンプルクエリ）
./artifacts/bitrag/experiment-106-0000/target/release/jarus --batch
```

## オプション

| オプション | 説明 |
|-----------|------|
| `--query <日本語>` | 合成対象の日本語クエリ |
| `--name <slug>` | 出力ファイル名 (`synth_<slug>.rs`) |
| `--no-llm` | LLM キーワード展開をスキップ |
| `--top-k <N>` | 各 kind の上位 K 件（デフォルト: use=6, type=3, fn=3） |
| `--batch` | サンプルクエリ 6 件を一括実行 |
| `--help` | 使い方表示 |

## バッチ結果（2026-04-21）

| # | 日本語クエリ | rustc | iters | kept(u/t/f) | LLM キーワード |
|---|-------------|-------|-------|-------------|----------------|
| 1 | HashMapを使って文字列の出現回数を数える | ✓ | 1 | 6/3/3 | `HashMap std collections hash_map fn count struct enum Option Result` |
| 2 | Displayトレイトを実装した構造体を定義する | ✓ | 13 | 0/0/0 | `struct Display trait std fn enum` |
| 3 | イテレータでベクタをフィルタして合計を求める | ✓ | 13 | 0/0/0 | `Iterator Vec filter fold reduce Result Option` |
| 4 | エラー型としてenumを使いResult型で返す | ✓ | 13 | 0/0/0 | `enum Result std error` |
| 5 | ライフタイムを持つ構造体とメソッドを定義する | ✓ | 13 | 0/0/0 | `struct lifetime` |
| 6 | スレッドを生成してチャネルでメッセージを送る | ✓ | 13 | 0/0/0 | `std thread spawn channel send sync Mutex` |

**rustc 通過率: 6 / 6**

q1（HashMap）は 1 反復で use6/type3/fn3 の実合成に成功。q2〜q6 はスタブ退化（greedy drop でスニペットが全除去されたが rustc は通る）。

## 考察

- **LLM キーワード展開の効果**: q1 で `std collections` が有効に機能し、初回合成が rustc 通過した。コーパスに `use std::collections::HashMap` を含むスニペットが多く、IDF² ウエイトが適切に機能した。
- **スタブ退化の原因**: q2〜q6 のキーワード（`trait`, `lifetime`, `Iterator` 等）は概念レベルの語であり、3-gram FNV では英語構文レベルのマッチングが得られないため、取得スニペットが rustc を通らずすべてドロップされる。
- **改善方向**: キーワードをコーパス内の実際の識別子（`impl fmt::Display for`, `fn filter`）まで展開するか、E104（シンボル依存二段検索）との統合が有効。

## ファイル

- `Cargo.toml` — 依存ゼロ（curl を子プロセス経由で使用）、bin: `jarus`
- `src/main.rs` — LLM キーワード展開 + cos_D bitRAG 検索 + greedy 合成 + rustc oracle
- `results/synth_<name>.rs` — 合成された Rust ソース（自動生成）
- `results/batch_result.md` — バッチ実行サマリ（自動生成）
