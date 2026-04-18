# Experiment 103 — I/O bitRAG 検索のみで Rust コード合成

## 概要

LLM を使わず、純粋なビット演算ベース bitRAG (E93 IDF² + IncrementalTokenizer)
の検索結果からコード片を組み合わせて、**rustc を通る Rust ソース** を生成する。

```
dataset-rustc-ui/pass/*.rs
  ├─→ split_items() で top-level item に分割 (use / type / fn)
  ├─→ tokens_of() : 3-byte FNV-1a n-gram → u64 tokens
  └─→ IdfBuilder  : df → idf² (純整数, ilog2)

クエリ文字列
  ├─→ tokens_of()
  ├─→ score(snippet) = Σ_{t∈q∩s} idf²[t]
  ├─→ density-rank: score × 1000 / |snippet.tokens|
  └─→ topK per kind (Use=6, Type=3, Fn=3)

合成器 synthesize_greedy()
  1. 連結 (use → type → fn) + 重複排除 + main 1 件制約
  2. rustc --emit=metadata
  3. 失敗時は最低密度の Type / 非main Fn → Use → main の順にドロップ
  4. 最大 20 反復
```

## 結果 (smoke run)

```
corpus snippets: 817   vocab: 8,299 tokens
rustc 通過率: 6 / 6
- q1_main_empty   ✓ iters=6   kept(u/t/f) = 0/0/3
- q2_trait_self   ✓ iters=4   kept(u/t/f) = 0/0/3
- q3_use_std      ✓ iters=13  kept(u/t/f) = 0/0/0  (stub に退化)
- q4_struct_field ✓ iters=6   kept(u/t/f) = 0/0/3
- q5_enum_variant ✓ iters=12  kept(u/t/f) = 0/0/0  (stub に退化)
- q6_const_static ✓ iters=1   kept(u/t/f) = 6/3/3  ★実合成
```

q6 (`"const static fn main"`) は 1 反復で 6 use + 3 static + 1 async fn + main を
連結して rustc を通過しており、検索だけで実合成が成立した最初のケース。

## 実行

```sh
# ワークスペースルートから
cargo build --manifest-path artifacts/bitrag/experiment-103/Cargo.toml --release
./artifacts/bitrag/experiment-103/target/release/e103_synth

# smoke test
bash artifacts/bitrag/experiment-103/smoke_test.sh
```

## 出力

- `results/synth_<query>.rs` — 合成された Rust ソース (各クエリ 1 本)
- `results/synth_<query>.stderr.txt` — rustc 失敗時の stderr
- `results/synth_log.tsv` — 全クエリ × kept(u/t/f) × pass フラグ
- `results/result.md` — 表形式サマリ

## ファイル

- `Cargo.toml` — 依存ゼロ
- `src/main.rs` — トークナイザ + IDF² builder + 分割器 + 検索 + 合成器 + rustc oracle
- `smoke_test.sh` — ビルド/実行/出力検証
- `仮説.md` `novelHypothesis.md` — 事前仮説と次仮説
- [exception-analysis.md](./exception-analysis.md) — 入力 × 出力 × 例外マトリクス（事前例外分析、E103 実装の前提仕様）

## Out of scope

- I/O ペア動作合致 (rustc 通過のみ。動作合格は E105 で検証予定)
- LLM/Cerebras 合成
- 400 件全体での合格率ベンチ
- スケジューラ (`bitrag-sched`) 統合
- 計画: `.local/tasks/experiment-103-rust-io-bitrag.md`

