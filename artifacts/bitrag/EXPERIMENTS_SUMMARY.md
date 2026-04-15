# bitRAG 実験まとめ（実験11〜23）

コーパス: 芥川龍之介 210文  |  n-gram (n=2,3,4)  |  語彙: 18,499 gram  |  bitset: 290 u64/文書

---

## 第1章: 虚構挿入（実験11〜12）

### 定義
```
Gv(α) = { g ∈ Gi∪Gj | score(g,α) > threshold }
score(g,α) = α·idf_w(g) + (1-α)·idf_e(g)
```

### 結果

| 相      | α範囲       | 変化                             |
|---------|-------------|----------------------------------|
| 停滞期  | 0.00〜0.64  | 103文のまま                      |
| 点火期  | 0.66〜0.82  | +1〜+7/0.02刻み                  |
| 爆発期  | 0.84〜1.00  | α=0.98 で +22文（最大爆発）      |

```
α* ≈ 0.66〜0.75 が虚構挿入の閾値
α=1.00: 到達 207/210 (98.6%)  Gv 拡張倍率: 326×
```

---

## 第2章: 仮想トークン空間（実験13）

```
VT_candidates = Gi_only × Gj_only = 143 × 182 = 26,026 対
うち仮想対（実共起なし）: 25,446 (97.8%)
```

**二層構造**: 語彙拡張(連続型) × 文書到達(ジャンプ型)

---

## 第3章: VT × クエリ冪乗（実験14）

```
VT¹_score = W_score × E_score   (片側ゼロ→全体ゼロ)
VT²_score = VT¹_score²          (アンカー両側 gram 識別)
```
bitset vs HashSet: ∞高速化（計測限界以下）

---

## 第4章: アンカー自動構築（実験15）

```
build_anchor(query, k=2) = top-2 文書 → gram 合併
k=2: |Gi|=270  (k=3 で変化なし → k=2 が実用最適)
k=2 で停滞期消滅: α=0.1 から文書が動き始める
```

---

## 第5章: M² OOV 救済（実験16〜17）

### 定義
```
M¹[q][i]   = jaccard(G_q, G_i)
M_doc[i][j] = jaccard(G_i, G_j)  事前計算 9ms
M²[q][j]   = Σ_i M¹[q][i] × M_doc[i][j]  2ホップ伝播
```

### Wave Front（完全OOV）
```
M¹: 1文書 → M²: 190文書(+189, 90.5%) → M³: 210文書
bitset vs HashSet: 250万倍高速
```

### ハブ問題
```
k≥4: 「ながら」ハブが PageRank 的に収束 → k=2 が実用最適
M_doc 行和: avg=3.376, max=5.564
```

---

## 第6章: 正規化 + マスク（実験18）

### マスク効果
```
mask df>N/10 (語彙の 0.2% = 45 gram):
  avg: 3.376 → 1.840  (ハブ度 54%減)
  上位ハブ: 「ながら」文 → 「涙を一ぱいためながら」(内容 gram 付き)
```

### norm + mask(df>21) の各ホップ
```
M²: 寂滅[0.570] top  到達80文書  (精度重視)
M⁴: 「別れ」文書群が浮上  (OOV「失恋」→「別れ」補完)
```

**Gini=0.820** (最高値、基準点)

---

## 第7章: 条件付きエントロピー最小化（実験19〜20）

### 等価性の証明
```
H(D|g) = log(df(g))          条件付きエントロピー
IDF(g) = log(N/df(g)) = log(N) - H(D|g)
→ H(D|g) 最小化 ≡ IDF 最大化  (数学的等価)
```

### IDF² 加重 M_doc
```
ハブ抑制比率:
  ハードマスク df>21: avg 1.840  (0.543×)
  IDF² 加重:          avg 1.834  (0.543×)  ← 同等の抑制をソフトに達成
```

### 行正規化 PPR
```
v_k = (1-λ)·M_row·v_{k-1} + λ·v₀
行正規化後: 固有値 ≤ 1 → 収束保証 (実験19の273億発散を解決)
```

### Gini 比較
```
mask+L1 k=2:              Gini=0.82  到達 80文書  (最高精度)
IDF² PPR λ=0.50:          Gini=0.81  到達210文書  (競合)
IDF² PPR λ=0.20:          Gini=0.49  到達210文書
```

---

## 第8章: Shift+Popcount 高速化（実験21）

### モジュール化 (bitrag-core)
```
artifacts/bitrag/bitrag-core/src/
  ngram.rs    — ngrams(), gram_set()
  corpus.rs   — load_corpus()
  bitset.rs   — DocBits (shift+pop/binary/bins Jaccard, xcorr)
  idf.rs      — Vocab (df, idf_sq, bins量子化)
  matrix.rs   — build_mdoc_*, row_normalize, ppr, hop
  eval.rs     — gini, top_k, shorten, reach_count, row_sum_stats
```

### BTreeSet vs Bitset shift+popcount
```
コア実装:
  while bits != 0 {
      pos = bits.trailing_zeros()   // shift で LSB 特定
      score += idf_sq[base + pos]   // 重み積算
      bits &= bits - 1              // LSB クリア
  }

速度 (全ペア M_doc):
  BTreeSet IDF:       254ms  1.0x (baseline)
  Bitset shift+pop:    23ms  11x 高速
  スコア誤差: 1.01e-9 (浮動小数のみ)
```

---

## 第9章: 語彙空間シフト畳み込み（実験22〜23）

### 数式
```
x & y                → bit 積 (gram 集合の ∩)
popcount(x & y)      → |A ∩ B| の近似カウント
x << k, x >> k       → n-gram ずれ (語彙インデックス k シフト)

xcorr[k] = popcount(A & (B << k))
         → 離散相互相関 (bit 空間の畳み込み)

score = Σ_k decay^|k| · xcorr_idf[k]  /  union_idf
```

### 相互相関の形状
```
自己相関 (A==B):        peak集中度 0.363  (鋭い)
類似ペア (西遊記×西遊記): peak集中度 0.099  (肩広: 語彙近傍も共有)
非類似ペア:             k=0 のみスパース
```

### decay × Gini グリッド (IDF+shift, PPR λ=0.20)
```
K\decay   d=1.0  d=0.7  d=0.5  d=0.3
K=0       0.489  0.489  0.489  0.489  (= 実験20 IDF² PPR)
K=1       0.453  0.456  0.460  0.467
K=2       0.409  0.423  0.436  0.453
K=5       0.326  0.366  0.404  0.442
→ K=1, decay=0.3 がバランス最良
```

### OOV への効果
```
「失恋 西遊記」(部分OOV):
  K=0: top-1 score 0.0090
  K=3: top-1 score 0.0188  (2.1x)  — 語彙隣接 gram が追加ヒット
  
「後悔」→「後悔し」: shift=1 で語彙隣接 gram がマッチ (実証済み)
```

---

## 総合: 累積高速化

| 対象操作              | 方式                | 速度            |
|-----------------------|---------------------|-----------------|
| 文書スコアリング      | Python 素朴実装     | 1×（基準）      |
| 文書スコアリング      | HashSet (Rust)      | 30,000×         |
| 文書スコアリング      | Bitset popcount     | ∞（<1µs）       |
| M_doc 全ペア事前計算  | BTreeSet IDF        | 254ms           |
| M_doc 全ペア事前計算  | Bitset shift+pop    | **23ms (11×)**  |
| M_doc 全ペア事前計算  | Binary bitset       | 9ms (28×)       |

---

## 推奨設定（実用）

```
最高精度:   mask df>N/10 + L1 正規化 + k=2 ホップ  → Gini=0.82
高速+精度:  IDF² shift+pop + 行正規化 + PPR λ=0.50  → Gini=0.81
再現重視:   IDF² PPR λ=0.20                          → Gini=0.49
近似OOV:    xcorr K=1, decay=0.3                      → 語彙隣接補完

アンカー構築: build_anchor(query, k=2)
仮想空間:    α=0.75〜1.00  (α* ≈ 0.66〜0.75 が閾値)
```

---

## ライブラリ (bitrag-core)

```toml
# 各実験の Cargo.toml
[dependencies]
bitrag-core = { path = "../../bitrag-core" }
```

```rust
use bitrag_core::{
    load_corpus, gram_set, DocBits, Vocab,
    build_mdoc_binary, build_mdoc_idf, build_mdoc_idf_masked,
    build_mdoc_shift, build_mdoc_shift_idf,
    row_normalize, ppr, hop,
    gini, top_k, shorten, reach_count, row_sum_stats,
};
// DocBits メソッド: jaccard_binary, jaccard_idf, sim_shift, sim_shift_idf
//                  xcorr, xcorr_idf, xcorr_to_score
```

---

## 未解決・次の問い

1. **α* の解析式**: α* ≈ 0.66〜0.75 の普遍性と導出  
2. **M^k 収束先**: PageRank 的固有ベクトルがコーパスの「主題ベクトル」か  
3. **SIMD 256bit xcorr**: AVX2 で 4× 256bit 並列処理 → さらなる高速化  
4. **位置シフト vs 語彙シフト**: 文書内 n-gram 位置ベース bitset との比較  
5. **最適 decay の語彙統計導出**: decay の理論的最適値は語彙密度の関数か  
