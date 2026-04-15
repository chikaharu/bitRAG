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
- **Preview path**: `/`
- **Port**: 19795
- **Purpose**: Interactive educational app demonstrating bitRAG text retrieval using bit/set operations on Akutagawa Ryunosuke corpus (210 fragments)
- **Theme**: aged-paper/deep-night, Noto Serif JP + JetBrains Mono

### API Server (`artifacts/api-server`)
- Express 5 + TypeScript backend

---

## bitRAG Rust実験トラック

### Shared Library: `artifacts/bitrag/bitrag-core/`
```
src/
  ngram.rs    — ngrams(), gram_set()
  corpus.rs   — load_corpus()
  bitset.rs   — DocBits (shift+pop/binary/bins Jaccard, xcorr/xcorr_idf)
  idf.rs      — Vocab (df, idf_sq, bins量子化)
  matrix.rs   — build_mdoc_*, row_normalize, ppr, hop
  eval.rs     — gini, top_k, shorten, reach_count, row_sum_stats
```
依存: `bitrag-core = { path = "../../bitrag-core" }`

### コーパス
`artifacts/bitrag/experiment-20/corpus.txt` (共有、210文)

### 実験一覧
| 実験 | テーマ | 主要結果 |
|------|--------|----------|
| 11-12 | 虚構挿入 | α*=0.66〜0.75、326×拡張 |
| 13 | 仮想トークン空間 | 25,446対、97.8%仮想 |
| 14 | VT冪乗 | VT²でアンカー両側識別 |
| 15 | アンカー自動構築 | k=2が最適 |
| 16-17 | M² OOV救済 | 1文→190文(90.5%)、250万倍 |
| 18 | mask+L1 | Gini=0.82(最高)、ハブ54%減 |
| 19-20 | 条件付きエントロピー | H(D\|g)=log(df) ≡ IDF最大化 |
| 21 | Shift+popcount高速化 | BTreeSet→Bitset 11x高速 |
| 22 | 語彙空間シフト畳み込み | K=1,d=0.3が最良 |
| 23 | 相互相関関数 | xcorr peak集中度で類似度測定 |
| 34 | LLM応答精度評価 | Plain vs Fiction RAG、LLM-as-Judge採点 |

### 数学的核心
```
xcorr[k] = popcount(A & (B << k))   ← bit空間の離散相互相関
score = Σ_k decay^|k| · xcorr_idf[k] / union_idf
H(D|g) = log(df(g)) ≡ IDF最大化 (等価)
PPR: v_k = (1-λ)·M_row·v_{k-1} + λ·v₀  (行正規化で収束保証)
M²[q][j] = Σ_i M¹[q][i] × M_doc[i][j]  (OOV2ホップ伝播)
```

### 推奨設定
```
最高精度: mask df>N/10 + L1 + k=2 ホップ → Gini=0.82
高速精度: IDF² shift+pop + PPR λ=0.50   → Gini=0.81
近似OOV: xcorr K=1, decay=0.3            → 語彙隣接補完
```

### E34: 虚構挿入LLM評価システム
- **Rust binary**: `artifacts/bitrag/experiment-34/rust/` — Plain RAG & Fiction-inserted RAG (α=0.70) コンテキスト生成
- **API endpoint**: `POST /api/e34/evaluate` — Rust→Claude応答×2→LLM-as-Judge採点
- **UI page**: `artifacts/bitrag/src/pages/E34Page.tsx` — 左右比較・集計チャート付き
- **Integration**: `lib/integrations-anthropic-ai/` (Replit AI proxy, claude-haiku-4-5)

### 次の問い
1. α* の解析式 (普遍性)
2. M^k 収束先 = 主題ベクトル検証
3. SIMD 256bit xcorr 高速化
4. 位置シフト vs 語彙シフト比較
5. 最適 decay の語彙統計導出
