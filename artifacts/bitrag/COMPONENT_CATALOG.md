# bitRAG コンポーネントカタログ

bitRAG Coreの独立コンポーネント一覧と依存グラフ。

---

## コンポーネント一覧

### C01 — ngram_extractor
**ファイル**: `bitrag-core/src/ngram.rs`
**API**: `ngrams(text: &str, n: usize) -> Vec<String>`, `gram_set(text: &str) -> BTreeSet<String>`
**役割**: テキストからn-gram集合(n=2,3,4)を生成する基盤コンポーネント。
**依存**: なし

---

### C02 — vocab_builder
**ファイル**: `bitrag-core/src/idf.rs` (`Vocab` 構造体)
**API**: `Vocab::build(gram_lists, n_docs, n_bins) -> Vocab`
**役割**: コーパス全体のdf・IDF²・bin量子化を一括構築する語彙管理コンポーネント。
**依存**: C01

---

### C03 — docbits
**ファイル**: `bitrag-core/src/bitset.rs` (`DocBits` 構造体)
**API**: `DocBits::new(nw)`, `set(i)`, `jaccard_binary`, `jaccard_idf`, `sim_shift`, `xcorr`, `xcorr_idf`
**役割**: gram インデックスを bit 位置とする固定幅 bitset。シフト+popcountによる
畳み込み類似度・相互相関関数を提供する中核コンポーネント。
**依存**: C01, C02

---

### C04 — idf_planes
**ファイル**: `bitrag-core/src/idf.rs` (`IdfPlanes` 構造体)
**API**: `IdfPlanes::build(idf_sq, nw, b_bits) -> IdfPlanes`, `sum_bits`, `sum_inter`, `pair_jaccard`
**役割**: IDF値をB-bitに量子化したビット平面表現。bit積で Σ idf(g) を近似計算。
**依存**: C02

---

### C05 — corpus_loader
**ファイル**: `bitrag-core/src/corpus.rs`
**API**: `load_corpus(path: &str) -> Vec<String>`
**役割**: テキストコーパスファイルを行単位で読み込む。
**依存**: なし

---

### C06 — similarity_matrix
**ファイル**: `bitrag-core/src/matrix.rs`
**API**: `build_mdoc_binary`, `build_mdoc_idf`, `build_mdoc_idf_masked`, `build_mdoc_shift`, `build_mdoc_shift_idf`
**役割**: 文書間類似度行列を各種手法で構築する行列ビルダー群。
**依存**: C02, C03

---

### C07 — ppr_propagator
**ファイル**: `bitrag-core/src/matrix.rs`
**API**: `row_normalize(m, n)`, `ppr(m, v0, lambda, steps) -> Vec<f32>`, `hop(m, v, n) -> Vec<f32>`
**役割**: Personalized PageRank (PPR) と多段ホップ伝播。OOV gram の2ホップ救済に使用。
**依存**: C06

---

### C08 — evaluator
**ファイル**: `bitrag-core/src/eval.rs`
**API**: `gini`, `top_k`, `top_k_idx`, `shorten`, `reach_count`, `row_sum_stats`, `long_query_score`, `greedy_cover`, `greedy_cover_idf`
**役割**: スコア評価・ランキング・Greedy Set Cover による文書選択。
**依存**: C03

---

### C09 — idf_bins
**ファイル**: `bitrag-core/src/idf.rs` (`Vocab::to_bins`)
**API**: `Vocab::to_bins(grams) -> Vec<Vec<u64>>`
**役割**: 文書 gram_set から IDF 量子化 bin 分解 (K=8) を生成。
`DocBits::jaccard_idf_bins` と組み合わせて高速近似類似度を計算。
**依存**: C02, C03

---

### C10 — xcorr_scorer
**ファイル**: `bitrag-core/src/bitset.rs`
**API**: `DocBits::xcorr`, `DocBits::xcorr_idf`, `DocBits::xcorr_to_score`
**役割**: bit 積の相互相関関数 (binary / IDF 加重)。
語彙空間シフトによる OOV 近傍補完を提供する。
**依存**: C03

---

### C11 — nibble_hash_matrix (NEW: Experiment 56)
**ファイル**: `bitrag-core/src/nibble_hash.rs`
**API**: `nibble_hash_matrix(data: &[u8]) -> (hash_hi: u8, hash_lo: u8)`
**役割**: hash1 (ADD+ROL+XOR) の 2×4行列ハッシュ。任意バイト列を (hash_hi, hash_lo) の
2バイトに圧縮する。16×16グリッド座標への変換 (`hash_to_grid`) と
P17 nibble_id パッキング (`pack_nibble_id`) を含む。
**設計**: 2行×4列 nibble state + 2段ファイナライザ (列間クロスミキシング)
**均一性**: 65536 2バイト入力で hi/lo 全256値カバー、Pearson corr ≈ -0.006
**依存**: なし (独立コンポーネント)

---

## パッキング仕様

### P17 — nibble_id_spec (NEW: Experiment 56)
**ファイル**: `bitrag-core/src/nibble_hash.rs` (`pack_nibble_id`)
**API**: `pack_nibble_id(hash_hi: u8, hash_lo: u8, c_class: u8, p_class: u8) -> u16`
**役割**: u16 = 4×u4 パッキング規則。C11 の出力を 16×16 グリッド座標として
u16 単一フィールドにエンコードする。

```
u16 nibble_id の構造:
bits 15-12 (nibble3): P系 (位置・頻度分類)
bits 11- 8 (nibble2): hash_hi の上位4bit (16×16 グリッド行座標)
bits  7- 4 (nibble1): hash_lo の上位4bit (16×16 グリッド列座標)
bits  3- 0 (nibble0): C系 (カテゴリ・語彙分類)
```

**依存**: C11

---

## 依存グラフ

```
C05 ─────────────────────────────────────────┐
C01 ──────────────────────────────────┐       │
     C02 ──────────────────────┐      │       │
          C03 ────────┬──┬─────┼──────┤       │
               C04    │  │     │      │       │
               C09    │  │     │      │       │
               C10    │  C08   C06────C07     │
                           ↑        ↑         ↓
                       [evaluation] [ppr]  [corpus]

C11 (独立) ──→ P17
C11 ──(16×16行列実験)──→ experiment-56
```

---

## 実験別コンポーネント使用状況

| 実験 | 使用コンポーネント |
|------|----------------|
| 21-23 | C01, C02, C03, C10 |
| 16-17 | C01, C02, C03, C06, C07 |
| 18 | C01, C02, C03, C04, C06, C08 |
| 34 | C01, C02, C03, C08 |
| 56 | C01, C11, P17 (新規) |
