# Workspace

## エージェントルール

- **Planning Agent**: タスク提案文は最大 500 文字以内で簡潔に記述すること。
- **Rust コード**: 1ファイルあたり500文字以内で記述すること。
- **言語**: 英文使用禁止（数学表記・コード内識別子は可）。
- **実験実装方針**: 実験は **Rust** で実装し、可視化は **Plotters クレート**で PNG/SVG グラフ出力のみ。インタラクティブなWebページ・Reactコンポーネントは不要。実験ディレクトリに `main.rs` + `Cargo.toml` + グラフ出力 PNG を配置する形式を標準とする。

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
- Routes: `/api/health`, `/api/auth/*`, `/api/chat/*` (auth required), `/api/e34/*`, `/api/planner/*`
- Auth: WebAuthn/FIDO2 パスキー (`@simplewebauthn/server` v13)、HTTPOnly Cookieセッション
- Chat: Cerebrasバックエンド (`llama3.1-8b` / `qwen-3-235b-a22b-instruct-2507` / `gpt-oss-120b` / `zai-glm-4.7`)、bitRAG 10%圧縮

### Cerebras Chat (`artifacts/cerebras-chat`)
- **Type**: React + Vite SPA
- **Preview path**: `/cerebras-chat/`
- **Purpose**: Cerebras LLMバックエンドを使った永続チャットアプリ。ChatGPT iOS風ダークテーマUI、セッション管理、WebAuthnパスキー認証
- **Auth**: `PasskeyLogin`コンポーネント → `@simplewebauthn/browser` → `/api/auth/*`
- **DB tables**: `chat_sessions`, `chat_messages`, `passkey_credentials`
- **bitRAG圧縮**: バックエンドで10%コンテキスト圧縮（Rustバイナリ使用可能時）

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
| 56 | Nibble Hash Matrix 2D表現・可逆圧縮 | 補完リスト付き再現率100%、2.24x圧縮、CV=12.1% |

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

---

## experiment-39: Rust コンパイルエラー自動修正パイプライン

### 設定
- **Dataset**: `experiment-38/rust_ui_dataset/` (56 .rs ファイル、全コンパイルエラー)
- **Corpus**: `experiment-36/github_corpus/` (nibble gram 索引)
- **実行ディレクトリ**: `artifacts/bitrag/experiment-39/`

### 達成状況 (ensemble10時点)
| 指標 | 値 |
|------|-----|
| H=0 達成 | 43/56 |
| H_M-OK (condH≤0.5) | 22/56 |
| ensemble10 新規解決 | 7/34対象 (H>0ファイルをbroken→fixで0ステップ解決) |

### 損失関数 (確定)
```
L = α·H(compile) + β·H(fix_types | broken_types)
H(fix|broken) = H_M(fix∪broken) − H_M(broken)   [条件付きエントロピー]
α=10, β=1, θ=0.5
```

### 勾配降下アルゴリズム変遷
| ensemble | 手法 | 結果 |
|----------|------|------|
| ensemble8 | LLM + ε-δ収束判定 | 10/10 H_M-collapse解決 |
| ensemble9 | bitRAG top-k + ±2^k スイープ | 1/5 |
| ensemble10 | popcount+shift GD, H(fix\|broken)損失 | 7/34 |

### XNOR+popcount チェーンルール (experiment-40 設計 → experiment-41 実装)
```
forward:  sim(tok, tgt) = popcount(~(tok_bits XOR tgt_bits)) / 1024
∂sim/∂tok[b] = tgt[b] − tok[b]   (連続緩和・チェーンルール)
delta(edit) = xnorCount(edit, tgt) − xnorCount(orig, tgt)  ← 純整数演算
condH_collapse: tgt = strBits(brokenSrc)  (元の型空間へ戻す)
H>0:           tgt = corpus top-K union   (valid codeの方向)
```

### Experiment 41: XNOR+popcount 勾配降下法 (Rust実装)
- **ファイル**: `artifacts/bitrag/experiment-41/src/main.rs` (Rustバイナリ)
- **実行**: `cd artifacts/bitrag/experiment-41 && cargo run`
- **nibble gram**: 1024-bit bitset ([u32; 32])、セグメント(i%4)×256 bits
- **Target B (H>0)**: corpus top-K=5 union → sim 0.855 → 1.000 (1ステップ収束)
- **Target A (condH_collapse)**: mutated broken src → original → sim 0.982 → 1.000
- **結果**: `experiment-41/results/gd_trace_h_gt0.json` / `gd_trace_condh_collapse.json`
- **現在の実験番号 = 44**

### ALL_RESULTS 優先順位
```
./fixed → ./fixed_llm → gpt-oss-120b → qwen-3-235b →
ensemble → ensemble2 → sequential → ensemble4..8 → ensemble9
```

### 実験結果サマリ (compile-OK 基準)

**フェーズ A: 純粋 GD (局所行列) のみ** — ensemble12–15 共通比較
| 実験 | アルゴリズム | ✓/56 |
|------|-------------|------|
| experiment-41 ensemble12 | 離散型置換 GD (condH 基準) | 45 |
| experiment-41 ensemble12 | 同上 (compile-OK 基準) | 50 |
| experiment-41 ensemble13 | GF(2) Gauss 1-flip/0-flip | 50 |
| experiment-41 ensemble14 | 理想トークン行列教師 (全体 gram) | 50 |
| experiment-42 ensemble15 | 局所誤りブロック類似度行列 (GD のみ) | 50 |

**フェーズ B: GD + lint 緩和補助ヒューリスティック** (LINT_FLIP=true)
| 実験 | アルゴリズム | ✓/56 |
|------|-------------|------|
| experiment-42 ensemble15 | 局所 GD + lint 緩和 | **51** |
| experiment-42 ensemble16 | マルチフレーム top-k (W=2/4/8/12) + lint 緩和 | **51** |
| experiment-43 ensemble17 | 隣接 Laplacian 最近傍 (Δ<0 ピーク選択) + lint 緩和 | **51** |
| experiment-44 ensemble18 | Q×C交差行列冪乗 (k=1/2/4/√) + 虚構ノード挿入 (λ=0.5) + git hash フィルタ + lint 緩和 | **51** |

### 残り 5 件の分析 (構造的修正不可)
| ファイル | 原因 |
|---------|------|
| type-ascription.rs | `#![feature(type_ascription)]` nightly 限定 → stable rustc で不可 |
| type-check-defaults.rs | 型制約違反 (`String: Copy` 等) → 参照 fix なし、意味論的エラー |
| typeid-consistency.rs | `//@ aux-build:` 外部クレート必要 → 単体 rustc では不可 |
| type-unsatisfiable.rs | `//@ revisions:` テスト用ファイル → dist=0 でも H=2 残留 |
| verbose.rs | `//@ revisions:verbose normal` テスト用ファイル → 通常 rustc では不可 |

### LLM-less 上限: **51/56**
- lint 緩和プリフィックス (`#![deny(X)]` → `#![allow(X)]`) が issue-100584.rs を解決
- 残り 5 件は nightly 機能・外部クレート・revision ディレクティブが原因 → 構造的に修正不可
