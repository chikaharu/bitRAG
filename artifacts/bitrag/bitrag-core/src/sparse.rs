/// スパース表現によるbitRAG高速化
///
/// ## 設計思想
///
/// 密 (DocBits): 18,499 gram → 290 u64 words/文書
///   - AND: nw=290回の u64演算
///   - メモリ: nw × 8 bytes × N文書 (Wikiスケールで87GB)
///
/// 疎 (SparseDocBits): 非ゼロgramインデックスのみ保持
///   - 平均88 gram/文書 → 88 × 4 bytes = 352 bytes/文書
///   - 1.4M文書: 352MB × 2 ≈ 700MB → RAMに乗る
///
/// ## 転置インデックス (InvertedIndex)
///
/// gram_idx → [doc0, doc5, doc42, ...]  (ソート済みu32)
///
/// クエリの全gramのポスティングリストを走査してスコアを集計する。
/// O(|Q| × avg_df) — docの総数Nに依存しない。

/// スパース文書表現: 非ゼロgramインデックスのみ (ソート済み)
#[derive(Debug, Clone)]
pub struct SparseDocBits {
    /// ソート済みgramインデックス (u32で最大42億gram対応)
    pub indices: Vec<u32>,
}

impl SparseDocBits {
    /// DocBitsから変換
    pub fn from_dense(words: &[u64]) -> Self {
        let mut indices = Vec::new();
        for (w, &word) in words.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                indices.push((w * 64 + pos) as u32);
                bits &= bits - 1;
            }
        }
        Self { indices }
    }

    /// gramインデックスのスライスから構築
    pub fn from_sorted(indices: Vec<u32>) -> Self {
        Self { indices }
    }

    /// popcount (gram数)
    pub fn count(&self) -> usize {
        self.indices.len()
    }

    /// メモリ使用量 (bytes)
    pub fn memory_bytes(&self) -> usize {
        self.indices.len() * 4
    }

    /// Intersection (AND) のgram数 — マージソート O(|A|+|B|)
    pub fn intersection_count(&self, other: &Self) -> u32 {
        let (mut i, mut j, mut cnt) = (0, 0, 0u32);
        while i < self.indices.len() && j < other.indices.len() {
            match self.indices[i].cmp(&other.indices[j]) {
                std::cmp::Ordering::Equal => { cnt += 1; i += 1; j += 1; }
                std::cmp::Ordering::Less  => { i += 1; }
                std::cmp::Ordering::Greater => { j += 1; }
            }
        }
        cnt
    }

    /// IDF² 加重 Intersection スコア
    pub fn intersection_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let (mut i, mut j, mut score) = (0, 0, 0.0f32);
        while i < self.indices.len() && j < other.indices.len() {
            match self.indices[i].cmp(&other.indices[j]) {
                std::cmp::Ordering::Equal => {
                    score += idf_sq[self.indices[i] as usize];
                    i += 1; j += 1;
                }
                std::cmp::Ordering::Less  => { i += 1; }
                std::cmp::Ordering::Greater => { j += 1; }
            }
        }
        score
    }

    /// IDF² 加重 Union スコア
    pub fn union_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let (mut i, mut j, mut score) = (0, 0, 0.0f32);
        while i < self.indices.len() || j < other.indices.len() {
            let a = self.indices.get(i).copied().unwrap_or(u32::MAX);
            let b = other.indices.get(j).copied().unwrap_or(u32::MAX);
            match a.cmp(&b) {
                std::cmp::Ordering::Equal   => {
                    score += idf_sq[a as usize]; i += 1; j += 1;
                }
                std::cmp::Ordering::Less    => { score += idf_sq[a as usize]; i += 1; }
                std::cmp::Ordering::Greater => { score += idf_sq[b as usize]; j += 1; }
            }
        }
        score
    }

    /// IDF² 加重 Jaccard = intersection_idf / union_idf
    pub fn jaccard_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let inter = self.intersection_idf(other, idf_sq);
        let union = self.union_idf(other, idf_sq);
        if union < 1e-9 { 0.0 } else { inter / union }
    }
}

/// 転置インデックス: gram_idx → ソート済みdoc_idリスト
///
/// クエリgramのポスティングリストを走査してスコアを集計する。
/// N文書に対しO(N)ではなくO(|Q|×avg_df)で動作する。
pub struct InvertedIndex {
    /// gram_idx → [doc_id, ...]  (ソート済みu32)
    postings: Vec<Vec<u32>>,
    pub vocab_size: usize,
    pub n_docs: usize,
}

impl InvertedIndex {
    /// コーパスから転置インデックスを構築
    pub fn build(docs: &[SparseDocBits], vocab_size: usize) -> Self {
        let mut postings = vec![Vec::new(); vocab_size];
        for (doc_id, doc) in docs.iter().enumerate() {
            for &gram_idx in &doc.indices {
                postings[gram_idx as usize].push(doc_id as u32);
            }
        }
        Self { postings, vocab_size, n_docs: docs.len() }
    }

    /// ポスティングリスト長 (= 文書頻度df)
    pub fn df(&self, gram_idx: usize) -> usize {
        self.postings.get(gram_idx).map(|p| p.len()).unwrap_or(0)
    }

    /// クエリgramセットでIDF²加重スコアを集計し上位k件を返す
    ///
    /// アルゴリズム:
    ///   scores: Vec<f32> (n_docs) をゼロ初期化
    ///   各クエリgramのポスティングリストを走査して idf_sq を加算
    ///   → O(|Q| × avg_df)  N文書全体のスキャン不要
    pub fn query_idf(
        &self,
        query: &SparseDocBits,
        idf_sq: &[f32],
        k: usize,
    ) -> Vec<(u32, f32)> {
        let mut scores = vec![0.0f32; self.n_docs];

        for &gram_idx in &query.indices {
            let idx = gram_idx as usize;
            if idx >= self.vocab_size { continue; }
            let w = idf_sq[idx];
            for &doc_id in &self.postings[idx] {
                scores[doc_id as usize] += w;
            }
        }

        // union 正規化 (クエリgramの idf_sq合計でスケーリング)
        let q_norm: f32 = query.indices.iter()
            .map(|&g| idf_sq[g as usize])
            .sum();
        if q_norm > 1e-9 {
            for s in &mut scores { *s /= q_norm; }
        }

        // top-k 選択 (部分ソート)
        let mut indexed: Vec<(u32, f32)> = scores.into_iter()
            .enumerate()
            .filter(|&(_, s)| s > 1e-9)
            .map(|(i, s)| (i as u32, s))
            .collect();
        indexed.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        indexed.truncate(k);
        indexed
    }

    /// インデックス統計
    pub fn stats(&self) -> IndexStats {
        let total_postings: usize = self.postings.iter().map(|p| p.len()).sum();
        let nonempty = self.postings.iter().filter(|p| !p.is_empty()).count();
        let avg_df = if nonempty > 0 { total_postings as f32 / nonempty as f32 } else { 0.0 };
        let mem_bytes = total_postings * 4 + self.postings.len() * 24; // 24 = Vec overhead
        IndexStats { vocab_size: self.vocab_size, n_docs: self.n_docs,
            nonempty_grams: nonempty, total_postings, avg_df, mem_bytes }
    }
}

#[derive(Debug)]
pub struct IndexStats {
    pub vocab_size: usize,
    pub n_docs: usize,
    pub nonempty_grams: usize,
    pub total_postings: usize,
    pub avg_df: f32,
    pub mem_bytes: usize,
}

/// Wikiスケールでのメモリ・速度を外挿するシミュレーター
pub struct ScaleSimulator;

impl ScaleSimulator {
    /// N文書・V語彙・avg_gramで密/疎のコストを推定する
    pub fn estimate(n_docs: usize, vocab: usize, avg_gram: usize) -> ScaleEstimate {
        // 密表現
        let nw = (vocab + 63) / 64;
        let dense_mem_bytes = n_docs * nw * 8;
        let dense_query_ops = n_docs as u64 * nw as u64; // AND+popcount ops

        // 疎表現
        let sparse_mem_bytes = n_docs * avg_gram * 4;
        let avg_df = (n_docs * avg_gram) as f64 / vocab as f64;
        let sparse_query_ops = (avg_gram as f64 * avg_df) as u64; // ポスティング走査

        // 密クエリ時間 (スカラー: 4億ops/s、SIMD: 32億ops/s)
        let dense_ms_scalar = dense_query_ops as f64 / 400_000_000.0 * 1000.0;
        let dense_ms_simd   = dense_query_ops as f64 / 3_200_000_000.0 * 1000.0;
        // メモリ帯域上限 (DDR5 50GB/s)
        let dense_ms_membw  = dense_mem_bytes as f64 / 50_000_000_000.0 * 1000.0;
        let dense_ms_actual = dense_ms_scalar.max(dense_ms_membw);
        let dense_ms_simd_actual = dense_ms_simd.max(dense_ms_membw);

        // 疎クエリ時間 (マージ走査: 10億ops/s)
        let sparse_ms = sparse_query_ops as f64 / 1_000_000_000.0 * 1000.0;

        ScaleEstimate {
            n_docs, vocab, avg_gram, nw,
            dense_mem_gb: dense_mem_bytes as f64 / 1e9,
            sparse_mem_mb: sparse_mem_bytes as f64 / 1e6,
            dense_ms_scalar: dense_ms_actual,
            dense_ms_simd: dense_ms_simd_actual,
            sparse_ms,
            speedup: dense_ms_actual / sparse_ms.max(0.001),
        }
    }
}

#[derive(Debug)]
pub struct ScaleEstimate {
    pub n_docs: usize,
    pub vocab: usize,
    pub avg_gram: usize,
    pub nw: usize,
    pub dense_mem_gb: f64,
    pub sparse_mem_mb: f64,
    pub dense_ms_scalar: f64,
    pub dense_ms_simd: f64,
    pub sparse_ms: f64,
    pub speedup: f64,
}
