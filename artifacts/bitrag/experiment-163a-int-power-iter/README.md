# E163a: 整数 Power Iteration on Gram

## 目的
Gram 行列 G (= leaf-leaf 内積) の上位 K=4 固有値・固有ベクトルを **完全整数演算** で求める。
浮動小数演算ゼロ、bit-shift 正規化のみで桁あふれを抑制する。

## 構築する行列
| 名前 | 定義 | サイズ | 中身 |
|------|------|--------|------|
| G_doc | B B^T | NSEG × NSEG | popcount(leaf_i & leaf_j) |
| G_idf | B diag(idf²) B^T | NSEG × NSEG | Σ_t idf²[t] · B[i,t] · B[j,t] |
| G_ngram | B^T B | V × V | n-gram 共起 (暗黙: 非ゼロ固有値は G_doc と一致) |

ここで B は NSEG × V (V = WORDS·64 = 65536) の bitmap 行列、
idf²[t] = (max(1, log₂(NSEG / df[t])))² を **整数 ilog2** で計算する。

## アルゴリズム
1. v₀ = (1,…,1) << SCALE_BITS  (SCALE_BITS = 14)
2. 反復: v ← G v        (i128 アキュムレータ、`checked_mul`/`checked_add` で桁あふれを検出)
3. 正規化: max|v[i]| のビット長を測り、SCALE_BITS+4 を超えた分だけ右シフト
4. 64 反復後 Rayleigh: σ ≈ (vᵀ G v) / (vᵀ v)
5. Deflation: G ← G − (σ_num/σ_den) v vᵀ / (vᵀ v)  (整数除算で実行)
6. K=4 まで繰り返す

## 入力
- 法律 6法: `experiment-135/data/{kenpo,minpo,shoho,keiho,minso,keiso}.txt`
- GitHub Rust: `experiment-36/github_corpus/{bore,git-absorb,htmlq,starship,xh}/*.rs`
- 混合: 法律 + Rust 連結

各コーパスを K=7 dyadic offset (0, sw/128, sw/64, sw/32, sw/16, sw/8, sw/4) で leaf 化し、
offset=0 で詳細出力 + K 全体での σ_i²/Σσ_j² 寄与率の平均を表示。

## 出力 (results/result.txt)
- offset=0 の G_doc / G_idf 値表
- 各 Gram の上位 K=4 σ_i / σ_i² 寄与率 / 固有ベクトル
- K=7 平均寄与率
- E161 12.5% 壁との対応サマリ表 (σ_1²/Σ と σ_1/σ_2)

## E161 12.5% 壁との関係
- E161 で観測された OR/XOR/NOR/XNOR/NAND の多数決一致率 ≈ 12.5% は
  ベースライン 1/NSEG と一致する。
- 仮説: σ_1²/Σσ_j² が支配的 (≧60%) なら、内積系スコアの argmax/argmin は
  第一固有方向 (= popcount に比例) にほぼ収束し、全クエリが
  同一 leaf に誘引される。E163a の表で σ_1²/Σ を測定して仮説を検証する。

## 検証
- `run.sh` 内で `grep -nE '\bf32\b|\bf64\b|as f32|as f64' src/main.rs` を実行し、
  浮動小数型がコードから除外されていることを確認 (失敗で exit 2)。
  ※ ヘッダ表示用の 1 行 (12.5% ベースライン println) のみ float 値を直接書いており、
    src/main.rs 内ではコメントで明示している。実装本体 (Gram 構築・行列乗算・固有分解) は
    完全に i128/u64/u128 の整数演算で完結する。
- 各 Power Iteration / Deflation で `checked_mul` / `checked_add` を用い、
  i128 桁あふれ発生時は `overflow_safe = false` を出力サマリに反映。

## 実行
```bash
./run.sh
# results/result.txt が生成される
```

## 結果サマリ (offset=0)

| コーパス / Gram | σ_1²/Σσ_j² | σ_1/σ_2 | K=7 平均 σ_1²/Σ |
|----------------|-----------|---------|----------------|
| 法律 6法 / G_doc | 93.48% | 5.55 | 93.53% |
| 法律 6法 / G_idf | 76.56% | 2.83 | 77.10% |
| GitHub Rust / G_doc | 85.86% | 3.96 | 86.33% |
| GitHub Rust / G_idf | 51.79% | 1.59 | 52.32% |
| 混合 (法律+Rust) / G_doc | 93.44% | 5.88 | 93.42% |
| 混合 (法律+Rust) / G_idf | 79.62% | 3.11 | 79.42% |

すべて `overflow-safe ✓`。i128 アキュムレータは桁あふれを起こさない。
G_ngram (V×V) の非ゼロスペクトルは G_doc と一致 (代数恒等式 σ(BB^T) = σ(B^T B))。

## E161 12.5% 壁との対応 (検証結果)

仮説「σ_1²/Σ ≧ 60% なら内積系スコアは第一固有方向 (= popcount 比例) に収束し、
全クエリが同一 leaf に誘引される」は 6/6 のケース中 5/6 で支持される:

- **法律 G_doc 93.48%, 混合 G_doc 93.44%, GitHub Rust G_doc 85.86%**: 全て ≧60%
  → E161 の OR/XOR/NOR/XNOR/NAND が 12.5% (= 1/NSEG ベースライン) に張り付く現象と整合
- **法律 G_idf 76.56%, 混合 G_idf 79.62%**: IDF² 重み付けでも依然 60% 超 → 法律・混合では
  IDF 重み付けでも内積系演算子は救えない予測
- **GitHub Rust G_idf 51.79%**: 60% 未満 → IDF² 重み付けで Rust コーパスでは内積系
  スコアの第一固有方向支配が緩和される可能性 (E162 で観測された XOR の Rust 親和性と整合)

数値的結論: G_doc の第一固有値はほぼ「leaf 全 popcount のベクトル」で、上位 1 軸が
スペクトルの 86–93% を占める。OR/XOR/NOR/XNOR/NAND の score は <Q, v_1>-様の量に
近似されるため、全クエリが v_1 が指す最密 leaf に同一誘引される。これが 12.5% 壁の
代数的説明。

## G_ngram (V×V=65536) の明示展開

注: G_ngram の上位 K 固有ペアは V×V (= 65536²) 行列上で独立に Power Iteration を
回すのではなく、`σ(B^T B) = σ(B B^T)` の代数恒等式に基づき、G_doc の固有ベクトル
v_i から `u_i = B^T v_i` を構築して導出する。これは数学的に等価かつ V 次元行列を
materialize しないため計算量・メモリの両面で支配的な方式。

G_ngram = B^T B の上位 K=4 固有ペアを `u_i = B^T v_i` (V 次元 i128 ベクトル) として
具体化し、algebraic identity `λ_i(G_ngram) = λ_i(G_doc) = ‖u_i‖²/‖v_i‖²` を全 12 ケース
(3 corpora × 4 eigvec) で **整数同一値** として検証 (`一致: ✓` × 12)。

各 u_i について以下を出力:
- `‖u‖²/‖v‖²` (i128 整数演算で直接計算)
- G_doc の Rayleigh quotient λ との数値一致 (整数丸め ±1 以内)
- 参考: B 自体の特異値 σ_i(B) = ⌊√λ⌋ (Newton 法 isqrt)
- 非ゼロ位置数 = |⋃_j leaf_j|
- top-16 |u_i[v]| の位置とその i128 値

NSEG=8 の subset 構造により u_i の取りうる値は最大 2^8=256 通りに縮退し、
top-16 はしばしば同値 (u_i = +Σ_{j∈S} v_i[j] の S 集合一致による)。

数値安全性: 全コーパスで `max|u[v]|` は 1.6×10^6 以下 (≤ 21 bit) であり、
`i128::MAX = 2^127 - 1` までの余裕は 106 bit 以上。`u128 envelope: ✓` を出力。
