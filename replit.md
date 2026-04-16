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

### Laplacian 最近傍の効果 (ensemble17)
- `Δ(i) = (sim_prev + sim_next)/2 − sim_self` ピーク選択で教師品質向上
- dist 値が約 50% 減少 (type-ascription: 147K→68K, typeid: 170K→100K)
- `typeid-consistency.rs`: H=3→2 (ensemble16 では H=3 で停止)
- corpus ノイズ (git ハッシュトークン) が候補に出現 → 要フィルタ (次実験候補)

### Q×C交差行列冪乗 + 虚構ノード挿入の効果 (ensemble18)
- **手法**: クエリトークン配列 × corpus ブロックトークン配列の m×n 交差行列 M を構築
  - s1 = Σ M[i][j] (k=1 線形和, w=1.0)
  - s2 = Σ M[i][j]² (k=2 Frobenius², w=0.5)
  - s4 = Σ_i (Σ_j M[i][j]²)² (k=4 M·Mᵀ対角二乗和, w=0.1)
  - ss = Σ √M[i][j] (√スケール, w=0.3)
- **虚構ノード**: virtual_ubits = ubits[prevIdx] OR ubits[nextIdx], score += 0.5 × andCount(Q_ubits, virtual_ubits)
- **プリフィルタ**: union-level andCount で上位100候補を高速選択後に精密計算
- **git hash フィルタ**: `/^[0-9a-f]{7,}$/` 正規表現でロード時にノイズ除去
- **結果**: ✓=51/56 (ensemble17 と同等、dist 値は qc=274K〜866K と多スケール化)
- 残り5件は引き続き構造的修正不可 (nightly機能・外部クレート・revision ディレクティブ)

---

## nibble 型推論実験トラック (GitHub corpus × Rust)

### ワークフロールール
- **実験番号は細かく切る**: 各変更に x.y 形式 (例: 37.1, 37.2)
- **mainのRustを更新するたびに実験番号をインクリメント**
- 実験ディレクトリ: `artifacts/bitrag/experiment-{x.y}/`

### コーパス
`artifacts/bitrag/experiment-36/github_corpus/` — bore/htmlq/git-absorb/xh/starship の35 .rs ファイル

### 実験一覧
| 実験 | 追加手法 | alien率 |
|------|----------|---------|
| 36 base | nibble u4 gram + TYPE×VAL 仕訳 | 18.94% |
| 36 | 虚構挿入 (fictivalInsertion θ=0.25) | 17.72% |
| 36 | Shift+popcount bitset Jaccard (1024-bit) | 11.61% |
| 36 | fwd/bwd 虚構分離 (realKs snapshot) | 10.79% |
| 36 | 並列AND虚構 top-5×top-5 | 3.46% |
| 36 | 論理softmax (P(bit)≥0.5 consensus) | 2.44% |
| 36 | 4-hop path_bridge (Ti→Vi←Ti'→Vi') | **0.20%** |
| 37.1 | 2-bit カテゴリ × クエリーインターフェース | — |

### 数学的核心
```
nibble gram: 1024-bit bitset (32×Uint32), セグメント0-3各256 bits
Jaccard: AND/OR popcount32
虚構挿入: sim(Ti,Tj)≥0.25 → VAL 相互転写
2-bit provenance: 00=original, 01=fwd_fictive, 10=bwd_fictive, 11→00=path_bridge
Klein 4群: M^k = ((2^k-2)/4)·J + M, 固有値λ=[2,1,1,0]
4-hop: TYPE_test~→Ti→Vi←Ti'→Vi'~→VAL_test (共有VAL橋渡し)
```

### 次の問い
1. α* の解析式 (普遍性)
2. M^k 収束先 = 主題ベクトル検証
3. SIMD 256bit xcorr 高速化
4. 位置シフト vs 語彙シフト比較
5. 最適 decay の語彙統計導出

---

## Experiment 56: Nibble Hash Matrix — 2D表現と可逆圧縮 (2026-04-15)

### C11 nibble_hash_matrix コンポーネント
```
nibble_hash_matrix(data: &[u8]) -> (hash_hi: u8, hash_lo: u8)
演算: 2×4行列 (2 rows × 4 cols nibble state) + 2段ファイナライザ
  行0 (lo): ADD → ROL → XOR
  行1 (hi): XOR → ADD → ROL
  ファイナライザ: 列間クロスミキシング × 2 rounds
```

### P17 nibble_id_spec コンポーネント
```
u16 nibble_id = [nibble3 | nibble2 | nibble1 | nibble0]
  nibble0 (bits 3- 0): C系 (カテゴリ、語彙分類)
  nibble1 (bits 7- 4): hash_lo の上位4bit  (16×16グリッド列座標)
  nibble2 (bits11- 8): hash_hi の上位4bit  (16×16グリッド行座標)
  nibble3 (bits15-12): P系 (位置、頻度分類)
依存: C11 nibble_hash_matrix
```

### Rust実装 (`bitrag-core/src/nibble_hash.rs`)
- `nibble_hash_matrix(data: &[u8]) -> (u8, u8)` ← C11実装
- `hash_to_grid(hi, lo) -> (row, col)` ← 16×16グリッド変換
- `pack_nibble_id(hi, lo, c_class, p_class) -> u16` ← P17実装
- `#[cfg(test)]`: 256入力・65536入力の均一性/独立性テスト (全4件パス)

### 実験結果 (芥川コーパス 210フラグメント、V=18,499語)

#### [A] 1D DocBits vs 2D 16×16行列の類似度精度比較
**評価手法**: 最初の 2000 ペア (doc0..doc44 の全組み合わせ) をサンプリング。
IDF²加重 Jaccard を ground truth として精度測定。

| 指標 | 1D binary DocBits | 2D 16×16行列 |
|------|-------------------|--------------|
| Spearman (IDF基準) | **0.927** | 0.159 |
| Precision@10 (IDF基準) | **97.5%** | 93.5% |

**発見**: 2D行列はスコアの分解能が低く(256段階のみ)Spearmanは大幅に低下するが、
Top-10精度は93.5%を維持。hash衝突によるスコアの平坦化が主因。

#### [B] (hash_hi, hash_lo) ペアを使った可逆圧縮
| 指標 | 値 |
|------|----|
| 使用座標数 | 16,113 / 65,536 (24.6%) |
| 衝突あり座標 | 2,177 (13.5%) |
| 最大衝突数 | 4 gram/座標 |
| 平均衝突数 | 1.15 gram/座標 |
| **再現率 (recall)** | **100.00%** |
| 圧縮率 (圧縮後/元バイト数) | **0.447 (2.24x圧縮)** |

**方式**: 座標(2 bytes)列 + 衝突補完リスト(gram文字列のみ)
→ 全gram集合を完全復元可能。衝突13.5%は補完リストで解決。

#### [C] 16×16グリッド分布
| 指標 | 値 |
|------|----|
| グリッドセル数 | 256 (全セル非空) |
| 最小/最大 grams/セル | 49 / 103 |
| 平均 | 72.3 |
| 変動係数 (CV) | **12.1%** (均一分布) |

### 発見した性質
1. **hash1均一性**: 65536の2バイト入力でhi/loが全256値をカバー (独立性確認)
2. **2D行列の限界**: 256bitへの圧縮でSpearmanが0.927→0.159に低下 (Top-10は93.5%維持)
3. **可逆圧縮の可行性**: 衝突補完リスト付きで100%再現率 + 2.24x圧縮を同時達成
4. **グリッド均一性**: CV=12.1%で全256セルが均等配置 (hash1の品質確認)

### 次の仮説
1. 高IDF gramのみでhash圧縮 → 衝突率低下 + 精度維持の両立
2. コンテキスト(前後gram)で衝突解決 → 補完リスト不要の完全可逆圧縮
3. 256bit nibble-hash bitset (16×16グリッドの1bit/セル表現) を新しい文書ベクトルとして実験

---

## bitRAG ジョブスケジューラ (Rust デーモン)

`artifacts/bitrag/scheduler/` に実装された軽量グリッドエンジン。

### 構成
| ファイル | 役割 |
|---|---|
| `src/bin/daemon.rs` | `bitrag-sched` デーモン本体 |
| `src/bin/qsub.rs` | ジョブ投入クライアント |
| `src/bin/qstat.rs` | キュー状態確認 |
| `src/bin/qlog.rs` | ジョブログ表示 |

### Workflow
`bitrag-sched: Job Scheduler` として常時起動中。  
ソケット: `artifacts/bitrag/scheduler/scheduler.sock`  
ログ: `artifacts/bitrag/scheduler/logs/job-NNNN.log`

### 使い方
```bash
BIN=artifacts/bitrag/scheduler/target/release

# ジョブ投入 (ensemble23.mjs の例)
$BIN/qsub "node artifacts/bitrag/experiment-49/ensemble23.mjs"

# 状態確認
$BIN/qstat

# ログ確認
$BIN/qlog 1
```

### プロトコル (Unix domain socket, テキスト行)
```
SUBMIT <cmd>  → OK <id>
STATUS        → <id> <state> <cmd> ... .
LOG <id>      → <log> ... .
KILL <id>     → OK | ERR
QUIT          → OK (デーモン停止)
```

<!-- chat-context-start -->
<!-- generated: 2026-04-16T08:21:00.620Z -->

## チャットコンテキスト圧縮

**クエリ**: nibble u4 gram ビット演算 Rustコンパイルエラー自動修正 oracle探索 実験結果

### 統計

| 項目 | 値 |
|------|----|
| 入力 | 3,462 文字 (≈990 トークン) |
| 出力 | 510 文字 (≈146 トークン) |
| 圧縮率 | 14.7% |
| クエリカバレッジ | 93.9% |

### 圧縮コンテキスト

<!-- L3 -->
LLM-lessビットRAG実験: nibble(u4) gram ビット演算のみによるRustコンパイルエラー自動修正の探索。コンパイラをoracleとした探索。実装はRust + Plotters (PNG/SVGグラフ) のみ。UIなし。対象: 5ファイル (type-ascription, type-check-defaults, type-unsatisfiable, typeid-consistency, verbose)。データセット: experiment-38/rust_ui_dataset/

---

<!-- L15 -->
## タスク#48: E68 exhaustive探索 — COMPLETED
- 1537件変異 (SNV=単一nibble変換) を網羅探索
- C4.1予想: penMask飽和状態では H=2→H=0 の脱出変異が見つからない
- H < H_buggy 達成変異: 681件 (44%)
- 単一変異での H=0 は不可能
- 結果ファイル: experiment-68/results/result.md

---

<!-- L43 -->
## 補題L7.2 修正 (E57, 2026-04-16)

---

<!-- L73 -->
# 実験パラメータ (重要)

<!-- chat-context-end -->
