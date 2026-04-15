# Workspace

## Overview

pnpm workspace monorepo using TypeScript. Each package manages its own dependencies.

## Stack

- **Monorepo tool**: pnpm workspaces
- **Node.js version**: 24
- **Package manager**: pnpm
- **TypeScript version**: 5.9
- **API framework**: Express 5
- **Database**: PostgreSQL + Drizzle ORM
- **Validation**: Zod (`zod/v4`), `drizzle-zod`
- **API codegen**: Orval (from OpenAPI spec)
- **Build**: esbuild (CJS bundle)

## Key Commands

- `pnpm run typecheck` — full typecheck across all packages
- `pnpm run build` — typecheck + build all packages
- `pnpm --filter @workspace/api-spec run codegen` — regenerate API hooks and Zod schemas from OpenAPI spec
- `pnpm --filter @workspace/db run push` — push DB schema changes (dev only)
- `pnpm --filter @workspace/api-server run dev` — run API server locally

See the `pnpm-workspace` skill for workspace structure, TypeScript setup, and package details.

## Artifacts

### bitRAG (`artifacts/bitrag`)
- **Type**: React + Vite (frontend-only)
- **Preview path**: `/` · **Port**: 19795
- **Purpose**: Interactive educational app + Rust benchmarking research; bit/set operations × Akutagawa corpus (210文書)
- **3タブ**: ビットRAG / 仮説グラフ / 実験マップ
- **Key files**:
  - `src/pages/BitRagPage.tsx` — main demo (OR/XOR/AND/SUB, IDF scoring)
  - `src/pages/ExperimentMapPage.tsx` — 実験因果マップ (E11-E54 可視化)
  - `src/data/experiments.ts` — 40実験の静的データ
  - `bitrag-core/` — Rust共通ライブラリ (bloom, gram, PPR, eval)
  - `EXPERIMENTS_SUMMARY.md` — 全実験まとめ (1400行)
  - `experiment-*/` — E11〜E55 各Rust実験

## bitRAG 研究状態

### 現行最強 (E44 確定, E55で再確認)
```
bloom char 2+3g (4096bit) → PPR(M_idf, λ=0.85, 5steps) → top-50 exact rerank
→ Prec@1=1.000, NDCG@10=1.000 (= Exact Jaccard と同一性能)
```

### E55 RAG評価結果 (gold: exact Jacc ≥ 0.04, avg_rel=6.97)
```
A1 Exact Jaccard      NDCG=1.000  MRR=1.000  (upper bound)
A6 bloom PPR→top50    NDCG=1.000  MRR=1.000  ← 最強アルゴリズム確定
A3 bloom→top20        NDCG=0.993  MRR=1.000  ← 簡易版 (-0.7%)
A4 M² hop             NDCG=0.953  MRR=0.992
A5 M_idf PPR          NDCG=0.899  MRR=0.952
A2 bloom のみ         NDCG=0.882  MRR=0.949  ← rerank なしで -11.8%
```

### CPU命令実験 (E50-54)
| 命令 | 速度 | 採否 |
|------|------|------|
| ANDNOT | 0.63× (37%速い) | ✅ 説明生成軸に有効 |
| PEXT | 3.4×遅 (AMD) | ❌ |
| TZCNT密走査 | 10-79×速 | ✅ popcount優位 |
| SHIFT±1 | 8.7×遅 | △ Prec維持、多様性↑ |
| ANDNOT+アンカー | deficit 0.0-0.93 | ✅ 弁別力回復 |

### 実験番号ガイド
- **E11-E24**: 虚構挿入/PPR/shift+pop/xcorr 基盤
- **E25-E35**: 双方向伝播/α*普遍性/疎化検証
- **E37-E46**: bloom探索/最強パイプライン
- **E47-E54**: A行列/IDF符号化/CPU命令
- **E55**: RAG全評価ベンチ (完了)

### パターン (新実験)
```
mkdir -p artifacts/bitrag/experiment-NN/rust/src
cp artifacts/bitrag/experiment-54/rust/Cargo.toml artifacts/bitrag/experiment-NN/rust/
sed -i 's/bitrag_exp54/bitrag_expNN/' artifacts/bitrag/experiment-NN/rust/Cargo.toml
ln -s ../experiment-27/corpus.txt artifacts/bitrag/experiment-NN/corpus.txt
# main.rs を書いて:
cd artifacts/bitrag/experiment-NN/rust && RUSTFLAGS="-C target-cpu=native" cargo build --release && ./target/release/bitrag_expNN
```

### 重要メモ
- `ppr(v0, m, n, lambda, steps)` — v0が第1引数
- `gram_set(text)` — 引数1個
- `Vocab::build(&gsets, n_docs, n_bins)`
- `row_normalize(&mut m, n)` — in-place, returns ()
- Corpus: `artifacts/bitrag/experiment-27/corpus.txt` (210文書)
