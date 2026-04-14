/// gram インデックスを bit 位置とする固定幅 bitset
///
/// 用途: 文書の gram 集合をビット列で表現し、
///       AND/OR + popcount または shift による set-bit 走査で
///       Jaccard 類似度を高速計算する
pub struct DocBits {
    pub words: Vec<u64>,
    pub nw: usize,
}

impl DocBits {
    pub fn new(nw: usize) -> Self {
        Self { words: vec![0u64; nw], nw }
    }

    /// gram インデックス i のビットをセットする
    pub fn set(&mut self, i: usize) {
        self.words[i / 64] |= 1u64 << (i % 64);
    }

    /// バイナリ Jaccard: popcount(A & B) / popcount(A | B)
    pub fn jaccard_binary(&self, other: &Self) -> f32 {
        let (mut inter, mut union) = (0u32, 0u32);
        for (a, b) in self.words.iter().zip(&other.words) {
            inter += (a & b).count_ones();
            union += (a | b).count_ones();
        }
        if union == 0 { 0.0 } else { inter as f32 / union as f32 }
    }

    /// IDF² 加重 Jaccard — shift+popcount 実装
    ///
    /// 各 u64 word の積集合・和集合を AND/OR で求め、
    /// trailing_zeros() (= shift 相当) で set bit の位置を特定し
    /// idf_sq[gram_idx] を直接積算する。
    ///
    /// ```
    /// while bits != 0 {
    ///     let pos = bits.trailing_zeros();  // shift で LSB 位置を取得
    ///     sum += idf_sq[base + pos];
    ///     bits &= bits - 1;                // LSB クリア
    /// }
    /// ```
    ///
    /// BTreeSet との違い:
    /// - heap 間接参照ゼロ
    /// - set bit のみ走査 ≈ O(avg_grams_per_doc) ≈ O(400)
    /// - キャッシュフレンドリーな線形アクセス
    pub fn jaccard_idf(&self, other: &Self, idf_sq: &[f32]) -> f32 {
        let (mut inter, mut union) = (0.0f32, 0.0f32);
        for w in 0..self.nw {
            let base = w * 64;
            let a = self.words[w];
            let b = other.words[w];
            let mut bits = a & b;
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                inter += idf_sq[base + pos];
                bits &= bits - 1;
            }
            let mut bits = a | b;
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                union += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        if union < 1e-9 { 0.0 } else { inter / union }
    }

    /// IDF bin 量子化版 Jaccard (K=8 近似)
    ///
    /// `bin_a[b]`, `bin_b[b]`: bin b に属する gram の bitset (長さ nw)
    /// AND + count_ones() × K 回のみ → float 積算不要
    pub fn jaccard_idf_bins(
        bin_a: &[Vec<u64>],
        bin_b: &[Vec<u64>],
        bin_weights: &[f32],
        nw: usize,
    ) -> f32 {
        let (mut inter, mut union) = (0.0f32, 0.0f32);
        for (b, &w) in bin_weights.iter().enumerate() {
            let mut r = 0u32;
            let mut u = 0u32;
            for i in 0..nw {
                r += (bin_a[b][i] & bin_b[b][i]).count_ones();
                u += (bin_a[b][i] | bin_b[b][i]).count_ones();
            }
            inter += w * r as f32;
            union += w * u as f32;
        }
        if union < 1e-9 { 0.0 } else { inter / union }
    }
}
