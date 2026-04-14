/// gram インデックスを bit 位置とする固定幅 bitset
///
/// ## Shift+popcount の数学的意味
///
/// gram インデックスはアルファベット順に割り当てられており、
/// 文字的に近い gram は語彙空間で近傍に位置する傾向がある。
///
/// ```text
/// k=0: popcount(A & B)          完全一致
/// k=1: popcount(A & (B >> 1))   B を 1 位置右シフト → 語彙隣接 gram の一致
/// k=2: popcount(A & (B >> 2))   2 位置ずれ許容
/// ```
///
/// 合計スコア:
///   sim_shift = Σ_{k=0}^{K} decay^k · [popcount(A & (B>>k)) + popcount(A & (B<<k))]
///
/// これは 1D 畳み込み:
///   conv(A, B)[k] = popcount(A & (B >> k))
///   sim = Σ_k w(k) · conv(A, B)[k]   ← 「論理回路で畳み込み」
///
/// 効果:
///   - OOV gram の"語彙近傍"が hit → 近似OOV補完
///   - IDF との組み合わせで高IDF近傍に集中 → 意味的近似一致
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

    /// bitset 全体を右に k bit シフトした新しい words を返す
    ///
    /// word i の結果 = word[i + kw] >> kb | word[i + kw + 1] << (64-kb)
    /// (多倍長整数の右シフトと同等)
    pub fn shift_right(&self, k: usize) -> Vec<u64> {
        let kw = k / 64;
        let kb = k % 64;
        let mut out = vec![0u64; self.nw];
        for i in 0..self.nw {
            let lo = self.words.get(i + kw).copied().unwrap_or(0);
            out[i] = if kb == 0 {
                lo
            } else {
                let hi = self.words.get(i + kw + 1).copied().unwrap_or(0);
                (lo >> kb) | (hi << (64 - kb))
            };
        }
        out
    }

    /// bitset 全体を左に k bit シフトした新しい words を返す
    pub fn shift_left(&self, k: usize) -> Vec<u64> {
        let kw = k / 64;
        let kb = k % 64;
        let mut out = vec![0u64; self.nw];
        for i in kw..self.nw {
            let lo = self.words[i - kw];
            out[i] = if kb == 0 {
                lo
            } else {
                let hi = if i > kw { self.words[i - kw - 1] } else { 0 };
                (lo << kb) | (hi >> (64 - kb))
            };
        }
        out
    }

    // ── 既存メソッド (変更なし) ──────────────────────────────────

    /// バイナリ Jaccard: popcount(A & B) / popcount(A | B)
    pub fn jaccard_binary(&self, other: &Self) -> f32 {
        let (mut inter, mut union) = (0u32, 0u32);
        for (a, b) in self.words.iter().zip(&other.words) {
            inter += (a & b).count_ones();
            union += (a | b).count_ones();
        }
        if union == 0 { 0.0 } else { inter as f32 / union as f32 }
    }

    /// IDF² 加重 Jaccard — trailing_zeros shift+popcount 実装
    ///
    /// ```text
    /// while bits != 0 {
    ///     let pos = bits.trailing_zeros();  // shift で LSB 位置を取得
    ///     sum += idf_sq[base + pos];
    ///     bits &= bits - 1;                // LSB クリア
    /// }
    /// ```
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

    // ── 新規: Shift+popcount 畳み込み類似度 ──────────────────────

    /// バイナリ Shift 類似度
    ///
    /// score = Σ_{k=0}^{max_shift} decay^k · [popcount(A & (B>>k)) + popcount(A & (B<<k))]
    ///
    /// 正規化分母: |A| + |B| (k=0 の和集合カウントの近似)
    /// decay=1.0 → 全シフト等重み / decay<1.0 → 遠いシフトを減衰
    pub fn sim_shift(&self, other: &Self, max_shift: usize, decay: f32) -> f32 {
        let sa: f32 = self.words.iter().map(|w| w.count_ones() as f32).sum();
        let sb: f32 = other.words.iter().map(|w| w.count_ones() as f32).sum();
        let denom = sa + sb;
        if denom < 1e-9 { return 0.0; }

        let mut score = 0.0f32;
        let mut w = 1.0f32;

        // k=0: 完全一致 (AND + count_ones)
        let exact: u32 = self.words.iter().zip(&other.words)
            .map(|(a, b)| (a & b).count_ones()).sum();
        score += w * exact as f32 * 2.0;  // ×2 で左右対称に相当

        // k=1..max_shift: 語彙空間シフト
        for k in 1..=max_shift {
            w *= decay;
            // B >> k (高インデックス gram を低インデックス方向へ)
            let shifted_r = other.shift_right(k);
            let inter_r: u32 = self.words.iter().zip(&shifted_r)
                .map(|(a, b)| (a & b).count_ones()).sum();
            // B << k (低インデックス gram を高インデックス方向へ)
            let shifted_l = other.shift_left(k);
            let inter_l: u32 = self.words.iter().zip(&shifted_l)
                .map(|(a, b)| (a & b).count_ones()).sum();
            score += w * (inter_r + inter_l) as f32;
        }

        score / denom
    }

    // ── 相互相関 (Cross-Correlation) ─────────────────────────────

    /// bit 積の相互相関関数 (binary)
    ///
    /// conv[k] = popcount(A & (B << k))  for k = -max_k .. +max_k
    ///
    /// 解釈:
    ///   k=0  → 完全一致 (標準 AND popcount)
    ///   k>0  → B を k bit 右に "ずらして" A と突き合わせる
    ///          ≡ 語彙インデックスが k だけ大きい gram のずれ許容一致
    ///   k<0  → 逆方向シフト
    ///
    /// 返り値: Vec<(k, count)>  k = -max_k..=max_k 順
    pub fn xcorr(&self, other: &Self, max_k: usize) -> Vec<(i32, u32)> {
        let mut result = Vec::with_capacity(2 * max_k + 1);
        for ki in -(max_k as i32)..=(max_k as i32) {
            let shifted = if ki >= 0 {
                other.shift_left(ki as usize)   // B << k → 右シフト方向で一致
            } else {
                other.shift_right((-ki) as usize)
            };
            let count: u32 = self.words.iter().zip(&shifted)
                .map(|(a, b)| (a & b).count_ones()).sum();
            result.push((ki, count));
        }
        result
    }

    /// IDF² 加重 相互相関関数
    ///
    /// conv_idf[k] = Σ_{g ∈ A ∩ shift_k(B)} idf(g)²
    ///
    /// k=0 の値が標準 IDF² 加重 intersection と一致する。
    /// k≠0 では語彙的に隣接する gram も部分スコアとして拾う。
    pub fn xcorr_idf(&self, other: &Self, idf_sq: &[f32], max_k: usize) -> Vec<(i32, f32)> {
        let mut result = Vec::with_capacity(2 * max_k + 1);
        for ki in -(max_k as i32)..=(max_k as i32) {
            let shifted = if ki >= 0 {
                other.shift_left(ki as usize)
            } else {
                other.shift_right((-ki) as usize)
            };
            let mut score = 0.0f32;
            for w in 0..self.nw {
                let base = w * 64;
                let mut bits = self.words[w] & shifted[w];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    score += idf_sq[base + pos];
                    bits &= bits - 1;
                }
            }
            result.push((ki, score));
        }
        result
    }

    // ── SIMD xcorr (AVX2) ───────────────────────────────────────

    /// AVX2 SIMD版 IDF² 加重 相互相関関数
    ///
    /// スカラー版 `xcorr_idf` と同一の結果を返すが、
    /// `_mm256_and_si256` で 4 u64 を一度にAND処理することで
    /// メモリバンド幅とAND演算を ~4× 削減する。
    ///
    /// feature = "avx2" が無効な環境ではスカラー版にフォールバックする。
    pub fn xcorr_idf_avx2(&self, other: &Self, idf_sq: &[f32], max_k: usize) -> Vec<(i32, f32)> {
        assert_eq!(
            self.nw, other.nw,
            "xcorr_idf_avx2: DocBits width mismatch ({} vs {})",
            self.nw, other.nw
        );
        #[cfg(all(target_arch = "x86_64", feature = "avx2"))]
        {
            if is_x86_feature_detected!("avx2") {
                return unsafe { xcorr_idf_avx2_inner(self, other, idf_sq, max_k) };
            }
        }
        self.xcorr_idf(other, idf_sq, max_k)
    }

    /// AVX2 SIMD版 バイナリ xcorr (popcount のみ、IDF なし)
    ///
    /// VPSHUFB ニブル・ルックアップで 4 u64 を同時に popcount し、
    /// 純粋な bit カウントを ~4× 高速化する。
    /// IDF 加重が不要な場合に使用する。
    pub fn xcorr_binary_avx2(&self, other: &Self, max_k: usize) -> Vec<(i32, u32)> {
        assert_eq!(
            self.nw, other.nw,
            "xcorr_binary_avx2: DocBits width mismatch ({} vs {})",
            self.nw, other.nw
        );
        #[cfg(all(target_arch = "x86_64", feature = "avx2"))]
        {
            if is_x86_feature_detected!("avx2") {
                return unsafe { xcorr_binary_avx2_inner(self, other, max_k) };
            }
        }
        self.xcorr(other, max_k)
    }

    /// 相互相関から畳み込みスコアを計算する
    ///
    /// score = Σ_k decay^|k| · conv[k]  / norm
    ///
    /// xcorr の結果をそのまま渡す (binary or IDF)
    pub fn xcorr_to_score(xcorr: &[(i32, f32)], decay: f32, norm: f32) -> f32 {
        if norm < 1e-9 { return 0.0; }
        let score: f32 = xcorr.iter()
            .map(|(k, v)| decay.powi(k.abs()) * v)
            .sum();
        score / norm
    }

    /// IDF² 加重 Shift 類似度
    ///
    /// 各シフト k で AND した bit 列を trailing_zeros で走査し
    /// idf_sq[pos] を積算する。高IDF gram 付近のシフト一致を重視。
    ///
    /// score = Σ_{k} decay^k · Σ_{g ∈ A ∩ shift_k(B)} idf(g)²
    /// / Σ_{g ∈ A ∪ B} idf(g)²   (k=0 union で正規化)
    pub fn sim_shift_idf(
        &self,
        other: &Self,
        idf_sq: &[f32],
        max_shift: usize,
        decay: f32,
    ) -> f32 {
        // 分母: k=0 の IDF² 和集合
        let mut union = 0.0f32;
        for w in 0..self.nw {
            let base = w * 64;
            let mut bits = self.words[w] | other.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                union += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        if union < 1e-9 { return 0.0; }

        let mut score = 0.0f32;
        let mut wt = 1.0f32;

        // k=0: 完全一致 (trailing_zeros で idf 積算)
        for w in 0..self.nw {
            let base = w * 64;
            let mut bits = self.words[w] & other.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                score += wt * idf_sq[base + pos];
                bits &= bits - 1;
            }
        }

        // k=1..max_shift
        for k in 1..=max_shift {
            wt *= decay;
            let shifted_r = other.shift_right(k);
            let shifted_l = other.shift_left(k);
            for w in 0..self.nw {
                let base = w * 64;
                // 右シフト
                let mut bits = self.words[w] & shifted_r[w];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    score += wt * idf_sq[base + pos];
                    bits &= bits - 1;
                }
                // 左シフト
                let mut bits = self.words[w] & shifted_l[w];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    score += wt * idf_sq[base + pos];
                    bits &= bits - 1;
                }
            }
        }

        score / union
    }
}

// ── AVX2 SIMD 実装 (x86_64 専用) ─────────────────────────────────────

/// AVX2 版 xcorr_idf の内部実装
///
/// 各シフト k について:
///   1. シフト済み words を事前計算 (スカラー)
///   2. `_mm256_and_si256` で 4 words ずつ AND (AVX2)
///   3. 結果の各 u64 に trailing_zeros で IDF を積算 (スカラー)
///
/// スカラー版比: AND 演算を ~4× 削減、メモリ効率も向上
#[cfg(all(target_arch = "x86_64", feature = "avx2"))]
#[target_feature(enable = "avx2")]
unsafe fn xcorr_idf_avx2_inner(
    a: &DocBits,
    b: &DocBits,
    idf_sq: &[f32],
    max_k: usize,
) -> Vec<(i32, f32)> {
    use std::arch::x86_64::*;
    let nw = a.nw;
    let mut result = Vec::with_capacity(2 * max_k + 1);

    for ki in -(max_k as i32)..=(max_k as i32) {
        let shifted = if ki >= 0 {
            b.shift_left(ki as usize)
        } else {
            b.shift_right((-ki) as usize)
        };

        let mut score = 0.0f32;
        let a_ptr = a.words.as_ptr();
        let s_ptr = shifted.as_ptr();

        let mut w = 0usize;
        // AVX2: 4 u64 ずつ処理
        while w + 4 <= nw {
            let va = _mm256_loadu_si256(a_ptr.add(w) as *const __m256i);
            let vs = _mm256_loadu_si256(s_ptr.add(w) as *const __m256i);
            let and_result = _mm256_and_si256(va, vs);
            // 結果を u64×4 として取り出し trailing_zeros で IDF 積算
            let mut buf = [0u64; 4];
            _mm256_storeu_si256(buf.as_mut_ptr() as *mut __m256i, and_result);
            for lane in 0..4 {
                let base = (w + lane) * 64;
                let mut bits = buf[lane];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    score += idf_sq[base + pos];
                    bits &= bits - 1;
                }
            }
            w += 4;
        }
        // 残余 (nw が 4 の倍数でない場合)
        while w < nw {
            let base = w * 64;
            let mut bits = a.words[w] & shifted[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                score += idf_sq[base + pos];
                bits &= bits - 1;
            }
            w += 1;
        }

        result.push((ki, score));
    }
    result
}

/// AVX2 版 バイナリ xcorr の内部実装
///
/// VPSHUFB ニブル・ルックアップで 4 u64 を同時 popcount し、
/// IDF 不要なバイナリ xcorr を ~4× 高速化する。
#[cfg(all(target_arch = "x86_64", feature = "avx2"))]
#[target_feature(enable = "avx2")]
unsafe fn xcorr_binary_avx2_inner(
    a: &DocBits,
    b: &DocBits,
    max_k: usize,
) -> Vec<(i32, u32)> {
    use std::arch::x86_64::*;
    let nw = a.nw;
    let mut result = Vec::with_capacity(2 * max_k + 1);

    #[rustfmt::skip]
    let lookup = _mm256_setr_epi8(
        0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4,
        0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4,
    );
    let low_mask = _mm256_set1_epi8(0x0fu8 as i8);

    for ki in -(max_k as i32)..=(max_k as i32) {
        let shifted = if ki >= 0 {
            b.shift_left(ki as usize)
        } else {
            b.shift_right((-ki) as usize)
        };

        let a_ptr = a.words.as_ptr();
        let s_ptr = shifted.as_ptr();

        // 各 256bit レーンの popcount を SAD で 64bit 単位に集計
        let mut acc = _mm256_setzero_si256();
        let mut w = 0usize;

        while w + 4 <= nw {
            let va = _mm256_loadu_si256(a_ptr.add(w) as *const __m256i);
            let vs = _mm256_loadu_si256(s_ptr.add(w) as *const __m256i);
            let and_v = _mm256_and_si256(va, vs);
            let lo = _mm256_and_si256(and_v, low_mask);
            let hi = _mm256_and_si256(_mm256_srli_epi16(and_v, 4), low_mask);
            let cnt = _mm256_add_epi8(
                _mm256_shuffle_epi8(lookup, lo),
                _mm256_shuffle_epi8(lookup, hi),
            );
            // _mm256_sad_epu8 は 8 バイトを合計し 16bit 値として 64bit レーンに格納
            acc = _mm256_add_epi64(acc, _mm256_sad_epu8(cnt, _mm256_setzero_si256()));
            w += 4;
        }

        // acc から合計を取り出す
        let mut buf = [0u64; 4];
        _mm256_storeu_si256(buf.as_mut_ptr() as *mut __m256i, acc);
        let mut count: u32 = (buf[0] + buf[1] + buf[2] + buf[3]) as u32;

        // 残余
        while w < nw {
            count += (a.words[w] & shifted[w]).count_ones();
            w += 1;
        }

        result.push((ki, count));
    }
    result
}
