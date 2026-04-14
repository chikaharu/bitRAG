/// スパース表現によるbitRAG高速化
///
/// ## 設計思想
///
/// 密 (DocBits): vocab_size gram → nw u64 words/文書
///   - Jaccard: nw回のAND+popcount → O(nw × N)
///   - メモリ: nw × 8 × N bytes (Wikiスケールで88GB)
///
/// 疎 (SparseDocBits): 非ゼロgramインデックスのみ保持
///   - 平均avg_gram/文書 → avg_gram × 4 bytes/文書
///   - Jaccard: postingリスト走査 → O(|Q| × avg_df) ← Nに依存しない
///
/// ## スコア統一 (E34の課題解決)
///
/// 密: score = Σ_{g∈Q∩D} idf²(g) / Σ_{g∈Q∪D} idf²(g)  (IDF² Jaccard)
/// 疎: inter[d] = ポスティングから集計
///     union[d] = q_norm + doc_norms[d] - inter[d]
///     score[d] = inter[d] / union[d]   ← 密と完全に一致
///
/// ## Shift スパース対応
///
/// 密: popcount(Q & (D << k)) → nw u64のシフト+AND
/// 疎: Q中のgramg → postings[g±k] を参照
///       decay^k × idf²(g) を該当文書に加算
///     → InvertedIndexのポスティングをずらしてアクセス
///     → O(|Q| × max_shift × avg_df)

/// スパース文書表現: 非ゼロgramインデックスのみ (ソート済みu32)
#[derive(Debug, Clone)]
pub struct SparseDocBits {
    pub indices: Vec<u32>,
}

impl SparseDocBits {
    /// DocBitsのwords配列から変換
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

    pub fn count(&self) -> usize { self.indices.len() }
    pub fn memory_bytes(&self) -> usize { self.indices.len() * 4 }

    /// IDF² 加重 Intersection スコア — マージソート O(|A|+|B|)
    pub fn intersection_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let (mut i, mut j, mut s) = (0, 0, 0.0f32);
        while i < self.indices.len() && j < other.indices.len() {
            match self.indices[i].cmp(&other.indices[j]) {
                std::cmp::Ordering::Equal   => { s += idf_sq[self.indices[i] as usize]; i += 1; j += 1; }
                std::cmp::Ordering::Less    => { i += 1; }
                std::cmp::Ordering::Greater => { j += 1; }
            }
        }
        s
    }

    /// IDF² 加重 Union スコア
    pub fn union_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let (mut i, mut j, mut s) = (0, 0, 0.0f32);
        while i < self.indices.len() || j < other.indices.len() {
            let a = self.indices.get(i).copied().unwrap_or(u32::MAX);
            let b = other.indices.get(j).copied().unwrap_or(u32::MAX);
            match a.cmp(&b) {
                std::cmp::Ordering::Equal   => { s += idf_sq[a as usize]; i += 1; j += 1; }
                std::cmp::Ordering::Less    => { s += idf_sq[a as usize]; i += 1; }
                std::cmp::Ordering::Greater => { s += idf_sq[b as usize]; j += 1; }
            }
        }
        s
    }

    /// IDF² 加重 Jaccard — 密DocBitsと完全に一致するスコア
    pub fn jaccard_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let inter = self.intersection_idf(other, idf_sq);
        let union = self.union_idf(other, idf_sq);
        if union < 1e-9 { 0.0 } else { inter / union }
    }
}

/// 転置インデックス: gram_idx → ソート済みdoc_idリスト
///
/// doc_norms[d] = Σ_{g∈D} idf²(g) を事前計算し
/// Jaccard union を O(1) で求められる。
pub struct InvertedIndex {
    postings: Vec<Vec<u32>>,
    /// 文書ごとの IDF² 総和 (union計算用)
    pub doc_norms: Vec<f32>,
    pub vocab_size: usize,
    pub n_docs: usize,
}

impl InvertedIndex {
    /// コーパスとidf_sqからインデックスを構築
    pub fn build(docs: &[SparseDocBits], vocab_size: usize, idf_sq: &[f32]) -> Self {
        let mut postings = vec![Vec::new(); vocab_size];
        let mut doc_norms = vec![0.0f32; docs.len()];

        for (doc_id, doc) in docs.iter().enumerate() {
            for &gram_idx in &doc.indices {
                let g = gram_idx as usize;
                if g < vocab_size {
                    postings[g].push(doc_id as u32);
                    doc_norms[doc_id] += idf_sq[g];
                }
            }
        }

        Self { postings, doc_norms, vocab_size, n_docs: docs.len() }
    }

    pub fn df(&self, gram_idx: usize) -> usize {
        self.postings.get(gram_idx).map(|p| p.len()).unwrap_or(0)
    }

    /// ── IDF² Jaccard クエリ (密と完全一致) ─────────────────────
    ///
    /// inter[d] = Σ_{g∈Q∩D} idf²(g)  ← ポスティングから集計
    /// union[d] = q_norm + doc_norms[d] - inter[d]
    /// score[d] = inter[d] / union[d]
    pub fn query_jaccard_idf(
        &self,
        query: &SparseDocBits,
        idf_sq: &[f32],
        k: usize,
    ) -> Vec<(u32, f32)> {
        let q_norm: f32 = query.indices.iter()
            .map(|&g| idf_sq.get(g as usize).copied().unwrap_or(0.0))
            .sum();

        let mut inter = vec![0.0f32; self.n_docs];
        for &gram_idx in &query.indices {
            let g = gram_idx as usize;
            if g >= self.vocab_size { continue; }
            let w = idf_sq[g];
            for &doc_id in &self.postings[g] {
                inter[doc_id as usize] += w;
            }
        }

        let mut results: Vec<(u32, f32)> = inter.iter().enumerate()
            .filter_map(|(d, &i)| {
                if i < 1e-9 { return None; }
                let u = q_norm + self.doc_norms[d] - i;
                if u < 1e-9 { return None; }
                Some((d as u32, i / u))
            })
            .collect();

        results.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        results.truncate(k);
        results
    }

    /// ── Shift + IDF² クエリ (疎xcorr) ──────────────────────────
    ///
    /// k=0: 通常Jaccard inter
    /// k≥1: クエリgramgに対してpostings[g-k]とpostings[g+k]を参照
    ///       decay^k × idf²(g) を該当文書に加算
    ///
    /// → 密のpopcount(Q & (D<<k))と等価
    ///   (語彙インデックス±kずれたgramの一致を捕捉)
    ///
    /// union近似: q_norm + doc_norms[d] (k=0と同じ分母で正規化)
    pub fn query_shift_idf(
        &self,
        query: &SparseDocBits,
        idf_sq: &[f32],
        max_shift: usize,
        decay: f32,
        k: usize,
    ) -> Vec<(u32, f32)> {
        let q_norm: f32 = query.indices.iter()
            .map(|&g| idf_sq.get(g as usize).copied().unwrap_or(0.0))
            .sum();

        let mut scores = vec![0.0f32; self.n_docs];

        // k=0: 通常intersection
        for &gram_idx in &query.indices {
            let g = gram_idx as usize;
            if g >= self.vocab_size { continue; }
            let w = idf_sq[g];
            for &doc_id in &self.postings[g] {
                scores[doc_id as usize] += w;
            }
        }

        // k=1..max_shift: ポスティングをg±shiftで参照
        for shift in 1..=max_shift {
            let wt = decay.powi(shift as i32);
            for &gram_idx in &query.indices {
                let g = gram_idx as usize;
                let w = idf_sq.get(g).copied().unwrap_or(0.0) * wt;
                if w < 1e-12 { continue; }

                // 右シフト: D中のgram(g-shift)がQのgramgと"近傍一致"
                if g >= shift {
                    for &doc_id in &self.postings[g - shift] {
                        scores[doc_id as usize] += w;
                    }
                }
                // 左シフト: D中のgram(g+shift)がQのgramgと"近傍一致"
                let gl = g + shift;
                if gl < self.vocab_size {
                    for &doc_id in &self.postings[gl] {
                        scores[doc_id as usize] += w;
                    }
                }
            }
        }

        // union正規化: q_norm + doc_norms[d]
        let mut results: Vec<(u32, f32)> = scores.iter().enumerate()
            .filter_map(|(d, &s)| {
                if s < 1e-9 { return None; }
                let u = (q_norm + self.doc_norms[d]).max(s);
                Some((d as u32, s / u))
            })
            .collect();

        results.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        results.truncate(k);
        results
    }

    pub fn stats(&self) -> IndexStats {
        let total_postings: usize = self.postings.iter().map(|p| p.len()).sum();
        let nonempty = self.postings.iter().filter(|p| !p.is_empty()).count();
        let avg_df = if nonempty > 0 { total_postings as f32 / nonempty as f32 } else { 0.0 };
        let mem_bytes = total_postings * 4 + self.postings.len() * 24;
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

/// Wikiスケール外挿シミュレーター
pub struct ScaleSimulator;

impl ScaleSimulator {
    pub fn estimate(n_docs: usize, vocab: usize, avg_gram: usize) -> ScaleEstimate {
        let nw = (vocab + 63) / 64;
        let dense_mem_bytes = n_docs * nw * 8;
        let dense_query_ops = n_docs as u64 * nw as u64;

        let sparse_mem_bytes = n_docs * avg_gram * 4;
        let avg_df = (n_docs * avg_gram) as f64 / vocab as f64;
        let sparse_query_ops = (avg_gram as f64 * avg_df) as u64;

        let dense_ms_scalar = dense_query_ops as f64 / 400_000_000.0 * 1000.0;
        let dense_ms_membw  = dense_mem_bytes as f64 / 50_000_000_000.0 * 1000.0;
        let dense_ms_actual = dense_ms_scalar.max(dense_ms_membw);

        let sparse_ms = sparse_query_ops as f64 / 1_000_000_000.0 * 1000.0;

        ScaleEstimate {
            n_docs, vocab, avg_gram, nw,
            dense_mem_gb: dense_mem_bytes as f64 / 1e9,
            sparse_mem_mb: sparse_mem_bytes as f64 / 1e6,
            dense_ms_actual,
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
    pub dense_ms_actual: f64,
    pub sparse_ms: f64,
    pub speedup: f64,
}
