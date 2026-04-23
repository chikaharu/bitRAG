// E176e: AND クラスタ ID をタグ bit 化した階層 retrieval
//
// 目的:
//   E175c の SIMD-merge AND 合成で各 doc g に対し g-discriminative な b_AND_g
//   が得られる。本実験では b_AND_g を Jaccard 類似度でクラスタリングし,
//   K (< NDOC) 個のクラスタ ID をタグ bit に昇格する。拡張行列
//
//       A'' = [ V (n-gram) | K (cluster tag) | NDOC (doc tag) ]
//
//   を構築し,「クラスタ top-1 → クラスタ内 doc top-k」の階層 retrieval の
//   recall を 3 corpora で測定する。E176b (1-of-N 直交タグ) との比較表を出力。
//
// 公理 A0: f32/f64 不使用。u64/i64/u32/u8/usize のみ。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit (n-gram 部分)
const NDOC: usize = 8;             // 行数 (検索対象ドキュメント数)

// 探索パラメタ (E175c より縮小: 単スレッド / R 縮小 / T 縮小)
const N_RESTARTS: usize = 4;
const T_MAX: usize = 500;

type Bitmap = [u64; WORDS];

#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn test_bit(b: &Bitmap, v: usize) -> bool { (b[v >> 6] >> (v & 63)) & 1 == 1 }
#[inline] fn pop(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM { set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM])); }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n { return build_bitmap(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC).map(|i| {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ─────────────────────────────────────────────────────
// 乱数 (xoshiro mix)
// ─────────────────────────────────────────────────────
struct Rng { s: u64 }
impl Rng {
    fn new(seed: u64) -> Self { Rng { s: seed.wrapping_add(0x9e3779b97f4a7c15) } }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn rand_range(&mut self, n: u64) -> u64 { self.next() % n }
}
fn random_b(rng: &mut Rng) -> Bitmap {
    let mut b = [0u64; WORDS];
    for w in 0..WORDS { b[w] = rng.next(); }
    b
}

// ─────────────────────────────────────────────────────
// E175c から借用: A^T パターン辞書 + SIMD steepest ascent
// ─────────────────────────────────────────────────────
fn build_a_transpose(docs: &[Bitmap]) -> Vec<u32> {
    let mut at = vec![0u32; V];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                at[w * 64 + bit] |= 1u32 << i;
                word &= word - 1;
            }
        }
    }
    at
}
struct PatternIndex {
    patterns: Vec<u32>,
    v_lists: Vec<Vec<u32>>,
}
fn build_pattern_index(at: &[u32]) -> PatternIndex {
    let mut map: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for v in 0..V { map.entry(at[v]).or_default().push(v as u32); }
    let mut patterns: Vec<u32> = Vec::with_capacity(map.len());
    let mut v_lists: Vec<Vec<u32>> = Vec::with_capacity(map.len());
    for (p, vs) in map.into_iter() { patterns.push(p); v_lists.push(vs); }
    PatternIndex { patterns, v_lists }
}
fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> [i64; NDOC] {
    let mut q = [0i64; NDOC];
    for i in 0..NDOC { q[i] = and_pop(&docs[i], b) as i64; }
    q
}
fn steepest_step_simd(b: &mut Bitmap, q: &mut [i64; NDOC],
                      at: &[u32], pidx: &PatternIndex, g: usize) -> bool {
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    let cur_gap = q[g] - max_other;
    let mut best_v: i32 = -1;
    let mut best_gap = cur_gap;
    for (pi, &p) in pidx.patterns.iter().enumerate() {
        let p_g_bit = ((p >> g) & 1) as i64;
        let new_qg_pos = q[g] + p_g_bit;
        let new_qg_neg = q[g] - p_g_bit;
        let mut new_max_pos = i64::MIN;
        let mut new_max_neg = i64::MIN;
        for j in 0..NDOC {
            if j == g { continue; }
            let bit = ((p >> j) & 1) as i64;
            let np = q[j] + bit;
            let nn = q[j] - bit;
            if np > new_max_pos { new_max_pos = np; }
            if nn > new_max_neg { new_max_neg = nn; }
        }
        let new_gap_pos = new_qg_pos - new_max_pos;
        let new_gap_neg = new_qg_neg - new_max_neg;
        if new_gap_pos > best_gap {
            for &v in &pidx.v_lists[pi] {
                if !test_bit(b, v as usize) { best_v = v as i32; best_gap = new_gap_pos; break; }
            }
        }
        if new_gap_neg > best_gap {
            for &v in &pidx.v_lists[pi] {
                if test_bit(b, v as usize) { best_v = v as i32; best_gap = new_gap_neg; break; }
            }
        }
    }
    if best_v >= 0 {
        let v = best_v as usize;
        let p = at[v];
        let sign: i64 = if test_bit(b, v) { -1 } else { 1 };
        for i in 0..NDOC { if (p >> i) & 1 == 1 { q[i] += sign; } }
        b[v >> 6] ^= 1u64 << (v & 63);
        true
    } else { false }
}

// ─────────────────────────────────────────────────────
// b_AND_g loader: E175c の dump (results/b_and_<corpus>_n<NDOC>.bin) を
//   canonical artifact として読み込む。フォーマットは little-endian u64 の
//   生バイト列 (NDOC * WORDS 個)。E175c のアスキー出力 (results/simd_merge.txt)
//   は集約統計のみで b_and 各 bit を含まないため, 並走ファイルとして dump 済み。
// 環境変数 BITRAG_RECOMPUTE_BAND=1 のときは fallback として再計算 (非 canonical)。
// ─────────────────────────────────────────────────────
const E175C_RESULTS_DIR: &str =
    "/home/runner/workspace/artifacts/bitrag/experiment-175c-simd-merge/results";

fn load_b_and(corpus: &str) -> Result<Vec<Bitmap>, String> {
    let path = format!("{}/b_and_{}_n{}.bin", E175C_RESULTS_DIR, corpus, NDOC);
    let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {}", path, e))?;
    let expected = NDOC * WORDS * 8;
    if bytes.len() != expected {
        return Err(format!(
            "size mismatch: {} bytes (expected {} = NDOC={} * WORDS={} * 8)",
            bytes.len(), expected, NDOC, WORDS
        ));
    }
    let mut out: Vec<Bitmap> = Vec::with_capacity(NDOC);
    for g in 0..NDOC {
        let mut bm: Bitmap = [0u64; WORDS];
        for w in 0..WORDS {
            let off = (g * WORDS + w) * 8;
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&bytes[off..off + 8]);
            bm[w] = u64::from_le_bytes(buf);
        }
        out.push(bm);
    }
    println!("  ── E175c dump 読込 OK: {} ({} bytes, NDOC={}, WORDS={}) ──",
             path, bytes.len(), NDOC, WORDS);
    Ok(out)
}

// ─────────────────────────────────────────────────────
// b_AND_g (fallback): 各 g について R 回再起動 → AND 合成
//   E175c が未走 / dump 未生成 / NDOC 不一致 のときの非 canonical fallback。
//   BITRAG_RECOMPUTE_BAND=1 で明示的に許可した時のみ呼ぶ。
// ─────────────────────────────────────────────────────
fn compute_b_and(docs: &[Bitmap], seed: u64) -> Vec<Bitmap> {
    let at = build_a_transpose(docs);
    let pidx = build_pattern_index(&at);
    let mut rng = Rng::new(seed);
    let mut b_and: Vec<Bitmap> = Vec::with_capacity(NDOC);
    for g in 0..NDOC {
        let mut acc: Bitmap = [u64::MAX; WORDS];
        for _r in 0..N_RESTARTS {
            let mut b = random_b(&mut rng);
            let mut q = score_a_dot_b(docs, &b);
            for _t in 0..T_MAX {
                if !steepest_step_simd(&mut b, &mut q, &at, &pidx, g) { break; }
            }
            for w in 0..WORDS { acc[w] &= b[w]; }
        }
        b_and.push(acc);
    }
    b_and
}

// ─────────────────────────────────────────────────────
// クラスタリング: farthest-first 初期化 + 最近重心割当
//   類似度 = Jaccard(b_AND_i, b_AND_j) = |∩| / |∪|
//   距離 = 1 - Jaccard (整数演算で順序のみ比較するため popcount を直接使う)
// ─────────────────────────────────────────────────────
fn jaccard_num_den(a: &Bitmap, b: &Bitmap) -> (u64, u64) {
    let mut inter = 0u64;
    let mut uni = 0u64;
    for w in 0..WORDS {
        inter += (a[w] & b[w]).count_ones() as u64;
        uni   += (a[w] | b[w]).count_ones() as u64;
    }
    (inter, uni.max(1))
}
// dist (a < b の比較のみ) を整数で: d(a,b) = 1 - inter/uni
// d(a1,b1) > d(a2,b2)  ⇔  inter1 * uni2 < inter2 * uni1
fn jaccard_dist_lt(d1: (u64, u64), d2: (u64, u64)) -> bool {
    // d1 > d2 を返したいので, "less" の意味を反転
    // d1 > d2  ⇔ 1 - i1/u1 > 1 - i2/u2 ⇔ i1*u2 < i2*u1
    d1.0 * d2.1 < d1.1 * d2.0
}

fn cluster_docs(b_and: &[Bitmap], k: usize) -> Vec<usize> {
    let n = b_and.len();
    let k = k.min(n).max(1);
    // farthest-first traversal: 最初は doc 0, その後 既存重心への最小距離が最大の doc を選ぶ
    let mut centers: Vec<usize> = vec![0];
    while centers.len() < k {
        let mut best_doc: usize = 0;
        let mut best_min: (u64, u64) = (1, 1); // 距離 0 (= Jaccard 1)
        let mut have_candidate = false;
        for d in 0..n {
            if centers.contains(&d) { continue; }
            // 既存 center への最小距離 (= 最大 Jaccard) を求める
            let mut max_jac: (u64, u64) = (0, 1); // Jaccard 0
            for &c in &centers {
                let j = jaccard_num_den(&b_and[d], &b_and[c]);
                // max Jaccard ⇔ inter/uni 最大 ⇔ inter*max_uni > max_inter*uni
                if j.0 * max_jac.1 > max_jac.0 * j.1 { max_jac = j; }
            }
            // 最小距離 = 1 - max_jac. これを最大化する d を選ぶ.
            // 「最小距離」を (inter, uni) で比べるのに jaccard_dist_lt を流用:
            // current candidate "best_min" との比較で best_min < (this) ⇔ 既存 best_min の距離が小さい
            // つまり (this) の方が距離が大きいなら更新.
            if !have_candidate || jaccard_dist_lt(best_min, max_jac) {
                best_min = max_jac;
                best_doc = d;
                have_candidate = true;
            }
        }
        if !have_candidate { break; }
        centers.push(best_doc);
    }
    // 各 doc を最近 (Jaccard 最大) center に割当
    let mut assign = vec![0usize; n];
    for d in 0..n {
        let mut best_c = 0usize;
        let mut best_j: (u64, u64) = (0, 1);
        for (ci, &c) in centers.iter().enumerate() {
            let j = jaccard_num_den(&b_and[d], &b_and[c]);
            if j.0 * best_j.1 > best_j.0 * j.1 { best_j = j; best_c = ci; }
        }
        assign[d] = best_c;
    }
    assign
}

// ─────────────────────────────────────────────────────
// 拡張ビットマップ A'' = [V | K | NDOC] (動的幅)
// ─────────────────────────────────────────────────────
fn ext_words(k_clusters: usize) -> usize { WORDS + (k_clusters + NDOC + 63) / 64 }
fn make_ext(k_clusters: usize) -> Vec<u64> { vec![0u64; ext_words(k_clusters)] }
fn ext_set(b: &mut [u64], pos: usize) { b[pos >> 6] |= 1u64 << (pos & 63); }
fn ext_test(b: &[u64], pos: usize) -> bool { (b[pos >> 6] >> (pos & 63)) & 1 == 1 }
fn ext_andpop(a: &[u64], b: &[u64]) -> u32 {
    let n = a.len().min(b.len());
    let mut s = 0u32;
    for w in 0..n { s += (a[w] & b[w]).count_ones(); }
    s
}
fn embed_ngram(d: &Bitmap, k_clusters: usize) -> Vec<u64> {
    let mut o = make_ext(k_clusters);
    o[..WORDS].copy_from_slice(d);
    o
}
// 拡張 doc: n-gram + cluster tag c(g) + doc tag g
fn build_docs_ext(docs: &[Bitmap], assign: &[usize], k_clusters: usize) -> Vec<Vec<u64>> {
    (0..NDOC).map(|i| {
        let mut e = embed_ngram(&docs[i], k_clusters);
        ext_set(&mut e, V + assign[i]);
        ext_set(&mut e, V + k_clusters + i);
        e
    }).collect()
}

// 入力: タグ bit 集合のみ (n-gram 0)
fn input_cluster_tag(c: usize, k_clusters: usize) -> Vec<u64> {
    let mut b = make_ext(k_clusters);
    ext_set(&mut b, V + c);
    b
}
fn input_doc_tag(g: usize, k_clusters: usize) -> Vec<u64> {
    let mut b = make_ext(k_clusters);
    ext_set(&mut b, V + k_clusters + g);
    b
}
// 入力: doc[g] の n-gram bit のみ (タグ bit を立てない realistic query)
fn input_ngram_only(d: &Bitmap, k_clusters: usize) -> Vec<u64> {
    embed_ngram(d, k_clusters)
}
// 入力: hybrid stage1 = cluster tag c(g) OR doc[g] の n-gram
fn input_hybrid_stage1(c: usize, d: &Bitmap, k_clusters: usize) -> Vec<u64> {
    let mut b = embed_ngram(d, k_clusters);
    ext_set(&mut b, V + c);
    b
}
// 入力: hybrid stage2 = doc tag g OR doc[g] の n-gram
fn input_hybrid_stage2(g: usize, d: &Bitmap, k_clusters: usize) -> Vec<u64> {
    let mut b = embed_ngram(d, k_clusters);
    ext_set(&mut b, V + k_clusters + g);
    b
}

// ─────────────────────────────────────────────────────
// クラスタ集約 doc: cluster c に属する全 doc の n-gram OR + cluster tag c
//   階層 retrieval Stage1 でスコア対象となる "クラスタ proxy".
// ─────────────────────────────────────────────────────
fn build_clusters_ext(docs: &[Bitmap], assign: &[usize], k_clusters: usize) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = (0..k_clusters).map(|_| make_ext(k_clusters)).collect();
    for i in 0..NDOC {
        let c = assign[i];
        for w in 0..WORDS { out[c][w] |= docs[i][w]; }
        ext_set(&mut out[c], V + c);
    }
    out
}

fn topk_idx(s: &[i64], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..s.len()).collect();
    idx.sort_by(|&a, &b| s[b].cmp(&s[a]).then(a.cmp(&b)));
    idx.truncate(k);
    idx
}

// ─────────────────────────────────────────────────────
// 評価
// ─────────────────────────────────────────────────────
struct EvalRow {
    name: &'static str,
    stage1_recall_at1: u64,        // /NDOC
    stage1_recall_at2: u64,        // /NDOC
    stage2_recall_at1: u64,        // /NDOC (stage1 が当たった分のみ分母)
    stage2_recall_at1_denom: u64,
    end_to_end_at1: u64,           // /NDOC
    end_to_end_at3: u64,           // /NDOC
    score_compares: u64,           // 平均 doc 比較数 (NDOC は flat 基準)
}

fn eval_hierarchical(label: &str, docs: &[Bitmap], assign: &[usize],
                     k_clusters: usize, mode: &str) -> EvalRow {
    let docs_ext = build_docs_ext(docs, assign, k_clusters);
    let clusters_ext = build_clusters_ext(docs, assign, k_clusters);
    let cluster_members: Vec<Vec<usize>> = (0..k_clusters)
        .map(|c| (0..NDOC).filter(|&i| assign[i] == c).collect())
        .collect();
    let mut row = EvalRow {
        name: match mode {
            "tag"    => "hier(tag-only)",
            "ngram"  => "hier(ngram-only)",
            "hybrid" => "hier(hybrid)",
            _ => "hier(?)"
        },
        stage1_recall_at1: 0,
        stage1_recall_at2: 0,
        stage2_recall_at1: 0,
        stage2_recall_at1_denom: 0,
        end_to_end_at1: 0,
        end_to_end_at3: 0,
        score_compares: 0,
    };
    let mut total_compares: u64 = 0;
    for g in 0..NDOC {
        let true_c = assign[g];
        // クエリ構築 (mode による)
        let q_stage1 = match mode {
            "tag"    => input_cluster_tag(true_c, k_clusters),
            "ngram"  => input_ngram_only(&docs[g], k_clusters),
            "hybrid" => input_hybrid_stage1(true_c, &docs[g], k_clusters),
            _ => unreachable!(),
        };
        // Stage 1: K 個のクラスタ proxy に対しスコア
        let s1: Vec<i64> = (0..k_clusters)
            .map(|c| ext_andpop(&clusters_ext[c], &q_stage1) as i64).collect();
        let tk1 = topk_idx(&s1, k_clusters.min(2));
        if tk1[0] == true_c { row.stage1_recall_at1 += 1; }
        if tk1.contains(&true_c) { row.stage1_recall_at2 += 1; }
        total_compares += k_clusters as u64;

        // Stage 2: 予測クラスタ内の doc に対しスコア
        let pred_c = tk1[0];
        let q_stage2 = match mode {
            "tag"    => input_doc_tag(g, k_clusters),
            "ngram"  => input_ngram_only(&docs[g], k_clusters),
            "hybrid" => input_hybrid_stage2(g, &docs[g], k_clusters),
            _ => unreachable!(),
        };
        let members = &cluster_members[pred_c];
        total_compares += members.len() as u64;
        let s2: Vec<i64> = members.iter()
            .map(|&i| ext_andpop(&docs_ext[i], &q_stage2) as i64).collect();
        let order = topk_idx(&s2, members.len().min(3));
        let predicted_top1_doc = if order.is_empty() { usize::MAX } else { members[order[0]] };
        let predicted_top3: Vec<usize> = order.iter().map(|&oi| members[oi]).collect();
        if pred_c == true_c {
            row.stage2_recall_at1_denom += 1;
            if predicted_top1_doc == g { row.stage2_recall_at1 += 1; }
        }
        if predicted_top1_doc == g { row.end_to_end_at1 += 1; }
        if predicted_top3.contains(&g) { row.end_to_end_at3 += 1; }
    }
    row.score_compares = total_compares / NDOC as u64;
    println!(
        "    {:<18} | s1@1 = {:>2}/{:<2} | s1@2 = {:>2}/{:<2} | s2@1 = {:>2}/{:<2} | e2e@1 = {:>2}/{:<2} | e2e@3 = {:>2}/{:<2} | avg cmp/q = {:>3}",
        row.name,
        row.stage1_recall_at1, NDOC,
        row.stage1_recall_at2, NDOC,
        row.stage2_recall_at1, row.stage2_recall_at1_denom.max(1),
        row.end_to_end_at1, NDOC,
        row.end_to_end_at3, NDOC,
        row.score_compares,
    );
    let _ = label;
    row
}

// ─────────────────────────────────────────────────────
// n-gram ノイズ耐性 sweep (E176b と同じ density セットで side-by-side)
//   noise model (E176b に揃える):
//     - 各クエリ b の V (n-gram) 部分の各 bit を独立に density_ppm/1e6 で 1 にする。
//     - V..V+K+NDOC のタグ bit には触れない (tag は意図のシグナルとして温存)。
//   評価:
//     - hier-tag-only / hier-ngram-only の stage1@1, stage2@1|s1hit, e2e@1, e2e@3
//     - flat-tag-only / flat-ngram-only (E176b 互換, 1-of-N 直交タグのみ)
//   各 density で n_trials 回 doc を一様サンプル。
// ─────────────────────────────────────────────────────
fn add_ngram_noise_ext(b: &mut [u64], density_per_million: u64, rng: &mut Rng) -> u32 {
    let mut added = 0u32;
    for w in 0..WORDS {
        for bit in 0..64 {
            if rng.rand_range(1_000_000) < density_per_million {
                let m = 1u64 << bit;
                if (b[w] & m) == 0 { added += 1; }
                b[w] |= m;
            }
        }
    }
    added
}

struct NoiseRow {
    density_ppm: u64,
    added_avg: u64,
    // hier-tag
    ht_s1_at1: u64,
    ht_s2_at1_num: u64,
    ht_s2_at1_den: u64,
    ht_e2e_at1: u64,
    ht_e2e_at3: u64,
    // hier-ngram
    hn_s1_at1: u64,
    hn_s2_at1_num: u64,
    hn_s2_at1_den: u64,
    hn_e2e_at1: u64,
    hn_e2e_at3: u64,
    // hier-hybrid (tag bit OR n-gram, both stages)
    hh_s1_at1: u64,
    hh_s2_at1_num: u64,
    hh_s2_at1_den: u64,
    hh_e2e_at1: u64,
    hh_e2e_at3: u64,
    // flat E176b 互換
    ft_at1: u64,
    fn_at1: u64,
    fn_at3: u64,
    n_trials: u64,
}

fn eval_noise_sweep(label: &str, docs: &[Bitmap], assign: &[usize], k_clusters: usize,
                    density_trials: &[(u64, usize)], seed: u64) -> Vec<NoiseRow> {
    let docs_ext = build_docs_ext(docs, assign, k_clusters);
    let clusters_ext = build_clusters_ext(docs, assign, k_clusters);
    let cluster_members: Vec<Vec<usize>> = (0..k_clusters)
        .map(|c| (0..NDOC).filter(|&i| assign[i] == c).collect())
        .collect();
    // E176b 互換 flat docs_ext (V+NDOC)
    let words_flat = WORDS + (NDOC + 63) / 64;
    let mut docs_flat: Vec<Vec<u64>> = Vec::with_capacity(NDOC);
    for i in 0..NDOC {
        let mut e = vec![0u64; words_flat];
        e[..WORDS].copy_from_slice(&docs[i]);
        let pos = V + i;
        e[pos >> 6] |= 1u64 << (pos & 63);
        docs_flat.push(e);
    }
    println!(
        "  E176e × n-gram noise sweep ({}, NDOC={}, K={}, density_trials={:?}):",
        label, NDOC, k_clusters, density_trials
    );
    println!("    density | trials | added | hier-tag (s1@1 s2@1|h e2e@1 e2e@3) | hier-ng (s1@1 s2@1|h e2e@1 e2e@3) | hier-hy (s1@1 s2@1|h e2e@1 e2e@3) | flat-E176b (tag@1 ng@1 ng@3)");
    let mut rows: Vec<NoiseRow> = Vec::with_capacity(density_trials.len());
    for &(dppm, n_trials) in density_trials {
        let mut row = NoiseRow {
            density_ppm: dppm, added_avg: 0,
            ht_s1_at1: 0, ht_s2_at1_num: 0, ht_s2_at1_den: 0, ht_e2e_at1: 0, ht_e2e_at3: 0,
            hn_s1_at1: 0, hn_s2_at1_num: 0, hn_s2_at1_den: 0, hn_e2e_at1: 0, hn_e2e_at3: 0,
            hh_s1_at1: 0, hh_s2_at1_num: 0, hh_s2_at1_den: 0, hh_e2e_at1: 0, hh_e2e_at3: 0,
            ft_at1: 0, fn_at1: 0, fn_at3: 0,
            n_trials: n_trials as u64,
        };
        let mut rng = Rng::new(seed.wrapping_add(dppm).wrapping_mul(0x9e37_79b9));
        let mut sum_added: u64 = 0;
        for _ in 0..n_trials {
            let g = (rng.rand_range(NDOC as u64)) as usize;
            let true_c = assign[g];

            // ── hier-tag ────────────────────────────
            let mut q1 = input_cluster_tag(true_c, k_clusters);
            let added1 = add_ngram_noise_ext(&mut q1, dppm, &mut rng);
            sum_added += added1 as u64;
            let s1: Vec<i64> = (0..k_clusters)
                .map(|c| ext_andpop(&clusters_ext[c], &q1) as i64).collect();
            let tk1 = topk_idx(&s1, k_clusters.min(2));
            if tk1[0] == true_c { row.ht_s1_at1 += 1; }
            let pred_c = tk1[0];
            let mut q2 = input_doc_tag(g, k_clusters);
            let added2 = add_ngram_noise_ext(&mut q2, dppm, &mut rng);
            sum_added += added2 as u64;
            let members = &cluster_members[pred_c];
            let s2: Vec<i64> = members.iter()
                .map(|&i| ext_andpop(&docs_ext[i], &q2) as i64).collect();
            let order = topk_idx(&s2, members.len().min(3));
            let pred_top1 = if order.is_empty() { usize::MAX } else { members[order[0]] };
            let pred_top3: Vec<usize> = order.iter().map(|&oi| members[oi]).collect();
            if pred_c == true_c {
                row.ht_s2_at1_den += 1;
                if pred_top1 == g { row.ht_s2_at1_num += 1; }
            }
            if pred_top1 == g { row.ht_e2e_at1 += 1; }
            if pred_top3.contains(&g) { row.ht_e2e_at3 += 1; }

            // ── hier-ngram ──────────────────────────
            let mut q1n = input_ngram_only(&docs[g], k_clusters);
            let added3 = add_ngram_noise_ext(&mut q1n, dppm, &mut rng);
            sum_added += added3 as u64;
            let s1n: Vec<i64> = (0..k_clusters)
                .map(|c| ext_andpop(&clusters_ext[c], &q1n) as i64).collect();
            let tk1n = topk_idx(&s1n, k_clusters.min(2));
            if tk1n[0] == true_c { row.hn_s1_at1 += 1; }
            let pred_cn = tk1n[0];
            let mut q2n = input_ngram_only(&docs[g], k_clusters);
            let added4 = add_ngram_noise_ext(&mut q2n, dppm, &mut rng);
            sum_added += added4 as u64;
            let members_n = &cluster_members[pred_cn];
            let s2n: Vec<i64> = members_n.iter()
                .map(|&i| ext_andpop(&docs_ext[i], &q2n) as i64).collect();
            let order_n = topk_idx(&s2n, members_n.len().min(3));
            let pred_top1_n = if order_n.is_empty() { usize::MAX } else { members_n[order_n[0]] };
            let pred_top3_n: Vec<usize> = order_n.iter().map(|&oi| members_n[oi]).collect();
            if pred_cn == true_c {
                row.hn_s2_at1_den += 1;
                if pred_top1_n == g { row.hn_s2_at1_num += 1; }
            }
            if pred_top1_n == g { row.hn_e2e_at1 += 1; }
            if pred_top3_n.contains(&g) { row.hn_e2e_at3 += 1; }

            // ── hier-hybrid (tag bit OR n-gram, both stages) ───
            let mut q1h = input_hybrid_stage1(true_c, &docs[g], k_clusters);
            let added_h1 = add_ngram_noise_ext(&mut q1h, dppm, &mut rng);
            sum_added += added_h1 as u64;
            let s1h: Vec<i64> = (0..k_clusters)
                .map(|c| ext_andpop(&clusters_ext[c], &q1h) as i64).collect();
            let tk1h = topk_idx(&s1h, k_clusters.min(2));
            if tk1h[0] == true_c { row.hh_s1_at1 += 1; }
            let pred_ch = tk1h[0];
            let mut q2h = input_hybrid_stage2(g, &docs[g], k_clusters);
            let added_h2 = add_ngram_noise_ext(&mut q2h, dppm, &mut rng);
            sum_added += added_h2 as u64;
            let members_h = &cluster_members[pred_ch];
            let s2h: Vec<i64> = members_h.iter()
                .map(|&i| ext_andpop(&docs_ext[i], &q2h) as i64).collect();
            let order_h = topk_idx(&s2h, members_h.len().min(3));
            let pred_top1_h = if order_h.is_empty() { usize::MAX } else { members_h[order_h[0]] };
            let pred_top3_h: Vec<usize> = order_h.iter().map(|&oi| members_h[oi]).collect();
            if pred_ch == true_c {
                row.hh_s2_at1_den += 1;
                if pred_top1_h == g { row.hh_s2_at1_num += 1; }
            }
            if pred_top1_h == g { row.hh_e2e_at1 += 1; }
            if pred_top3_h.contains(&g) { row.hh_e2e_at3 += 1; }

            // ── flat E176b: tag-only ────────────────
            let mut qf = vec![0u64; words_flat];
            let pos = V + g;
            qf[pos >> 6] |= 1u64 << (pos & 63);
            let added5 = add_ngram_noise_ext(&mut qf, dppm, &mut rng);
            sum_added += added5 as u64;
            let sf: Vec<i64> = (0..NDOC).map(|i| {
                let mut x = 0u32;
                for w in 0..words_flat { x += (docs_flat[i][w] & qf[w]).count_ones(); }
                x as i64
            }).collect();
            if topk_idx(&sf, 1)[0] == g { row.ft_at1 += 1; }

            // ── flat E176b: ngram-only ──────────────
            let mut qfn = vec![0u64; words_flat];
            qfn[..WORDS].copy_from_slice(&docs[g]);
            let added6 = add_ngram_noise_ext(&mut qfn, dppm, &mut rng);
            sum_added += added6 as u64;
            let sfn: Vec<i64> = (0..NDOC).map(|i| {
                let mut x = 0u32;
                for w in 0..words_flat { x += (docs_flat[i][w] & qfn[w]).count_ones(); }
                x as i64
            }).collect();
            let tkfn = topk_idx(&sfn, 3);
            if tkfn[0] == g { row.fn_at1 += 1; }
            if tkfn.contains(&g) { row.fn_at3 += 1; }
        }
        // 8 ノイズ injection / trial (hier-tag×2 + hier-ngram×2 + hier-hybrid×2 + flat-tag + flat-ngram)
        row.added_avg = sum_added / (n_trials as u64 * 8);
        let nt = row.n_trials;
        let den_t = row.ht_s2_at1_den.max(1);
        let den_n = row.hn_s2_at1_den.max(1);
        let den_h = row.hh_s2_at1_den.max(1);
        println!(
            "    {:>7} | {:>6} | {:>5} | ({:>4}/{} {:>4}/{:<4} {:>4}/{} {:>4}/{}) | ({:>4}/{} {:>4}/{:<4} {:>4}/{} {:>4}/{}) | ({:>4}/{} {:>4}/{:<4} {:>4}/{} {:>4}/{}) | ({:>4}/{} {:>4}/{} {:>4}/{})",
            row.density_ppm, nt, row.added_avg,
            row.ht_s1_at1, nt, row.ht_s2_at1_num, den_t, row.ht_e2e_at1, nt, row.ht_e2e_at3, nt,
            row.hn_s1_at1, nt, row.hn_s2_at1_num, den_n, row.hn_e2e_at1, nt, row.hn_e2e_at3, nt,
            row.hh_s1_at1, nt, row.hh_s2_at1_num, den_h, row.hh_e2e_at1, nt, row.hh_e2e_at3, nt,
            row.ft_at1, nt, row.fn_at1, nt, row.fn_at3, nt,
        );
        rows.push(row);
    }
    let _ = label;
    rows
}

// ─────────────────────────────────────────────────────
// Task 55: realistic upstream tag-classifier noise sweep
//   Tag bit には独立に 2 つのノイズチャネルを通す:
//     - drop  : 確率 p で意図したタグ bit を立てない (classifier miss)
//     - flip  : 確率 q で誤ったタグ bit (cluster 帯または doc 帯の他の位置)
//               を OR で立てる (classifier mis-fire)
//   これに加え既存の n-gram ノイズ (density_ppm) も V 部分に重畳する。
//   3 mode (tag-only / ngram-only / hybrid) × 小グリッド (p, q) を sweep し,
//   hybrid が tag-only と ngram-only を同時に上回る regime を示す。
// ─────────────────────────────────────────────────────
fn maybe_set_tag(b: &mut [u64], pos: usize, drop_ppm: u64, rng: &mut Rng) {
    if rng.rand_range(1_000_000) >= drop_ppm { ext_set(b, pos); }
}
fn maybe_or_wrong_tag(b: &mut [u64], lo: usize, hi: usize,
                      true_pos: usize, flip_ppm: u64, rng: &mut Rng) {
    if rng.rand_range(1_000_000) >= flip_ppm { return; }
    let span = (hi - lo) as u64;
    if span <= 1 { return; }
    for _ in 0..32 {
        let pick = lo + rng.rand_range(span) as usize;
        if pick != true_pos { ext_set(b, pick); return; }
    }
}

#[derive(Clone, Copy)]
struct TagNoise { drop_ppm: u64, flip_ppm: u64, ngram_ppm: u64 }

struct TagFlipRow {
    p_ppm: u64,
    q_ppm: u64,
    ng_ppm: u64,
    // hier-tag (e2e@1)
    ht_e2e_at1: u64,
    // hier-ngram (e2e@1)
    hn_e2e_at1: u64,
    // hier-hybrid (e2e@1)
    hh_e2e_at1: u64,
    n_trials: u64,
}

fn eval_tag_flip_sweep(label: &str, docs: &[Bitmap], assign: &[usize], k_clusters: usize,
                       grid_p_ppm: &[u64], grid_q_ppm: &[u64], ng_levels_ppm: &[u64],
                       n_trials: usize, seed: u64) -> Vec<TagFlipRow> {
    let docs_ext = build_docs_ext(docs, assign, k_clusters);
    let clusters_ext = build_clusters_ext(docs, assign, k_clusters);
    let cluster_members: Vec<Vec<usize>> = (0..k_clusters)
        .map(|c| (0..NDOC).filter(|&i| assign[i] == c).collect())
        .collect();
    let cluster_lo = V;
    let cluster_hi = V + k_clusters;
    let doc_lo = V + k_clusters;
    let doc_hi = V + k_clusters + NDOC;

    println!(
        "  Task55 tag-flip sweep ({}, NDOC={}, K={}, n_trials={}):",
        label, NDOC, k_clusters, n_trials
    );
    println!("    ng_ppm |  p (drop) |  q (flip) | hier-tag e2e@1 | hier-ng e2e@1 | hier-hy e2e@1 | hy>tag&ng?");
    let mut rows: Vec<TagFlipRow> = Vec::new();

    for &ng_ppm in ng_levels_ppm {
        for &p_ppm in grid_p_ppm {
            for &q_ppm in grid_q_ppm {
                let noise = TagNoise { drop_ppm: p_ppm, flip_ppm: q_ppm, ngram_ppm: ng_ppm };
                let mut row = TagFlipRow {
                    p_ppm, q_ppm, ng_ppm,
                    ht_e2e_at1: 0, hn_e2e_at1: 0, hh_e2e_at1: 0,
                    n_trials: n_trials as u64,
                };
                let mix_seed = seed
                    .wrapping_add(p_ppm.wrapping_mul(0x9e37))
                    .wrapping_add(q_ppm.wrapping_mul(0xbf58))
                    .wrapping_add(ng_ppm.wrapping_mul(0x94d0));
                let mut rng = Rng::new(mix_seed);

                for _ in 0..n_trials {
                    let g = (rng.rand_range(NDOC as u64)) as usize;
                    let true_c = assign[g];
                    let true_cluster_pos = cluster_lo + true_c;
                    let true_doc_pos = doc_lo + g;

                    // ── hier-tag ────────────────────────────
                    let mut q1 = make_ext(k_clusters);
                    maybe_set_tag(&mut q1, true_cluster_pos, noise.drop_ppm, &mut rng);
                    maybe_or_wrong_tag(&mut q1, cluster_lo, cluster_hi,
                                       true_cluster_pos, noise.flip_ppm, &mut rng);
                    add_ngram_noise_ext(&mut q1, noise.ngram_ppm, &mut rng);
                    let s1: Vec<i64> = (0..k_clusters)
                        .map(|c| ext_andpop(&clusters_ext[c], &q1) as i64).collect();
                    let pred_c = topk_idx(&s1, 1)[0];
                    let mut q2 = make_ext(k_clusters);
                    maybe_set_tag(&mut q2, true_doc_pos, noise.drop_ppm, &mut rng);
                    maybe_or_wrong_tag(&mut q2, doc_lo, doc_hi,
                                       true_doc_pos, noise.flip_ppm, &mut rng);
                    add_ngram_noise_ext(&mut q2, noise.ngram_ppm, &mut rng);
                    let members = &cluster_members[pred_c];
                    let s2: Vec<i64> = members.iter()
                        .map(|&i| ext_andpop(&docs_ext[i], &q2) as i64).collect();
                    let order = topk_idx(&s2, members.len().min(1));
                    let pred_top1 = if order.is_empty() { usize::MAX } else { members[order[0]] };
                    if pred_top1 == g { row.ht_e2e_at1 += 1; }

                    // ── hier-ngram (タグなしなので tag noise の影響を受けない) ─
                    let mut q1n = input_ngram_only(&docs[g], k_clusters);
                    add_ngram_noise_ext(&mut q1n, noise.ngram_ppm, &mut rng);
                    let s1n: Vec<i64> = (0..k_clusters)
                        .map(|c| ext_andpop(&clusters_ext[c], &q1n) as i64).collect();
                    let pred_cn = topk_idx(&s1n, 1)[0];
                    let mut q2n = input_ngram_only(&docs[g], k_clusters);
                    add_ngram_noise_ext(&mut q2n, noise.ngram_ppm, &mut rng);
                    let members_n = &cluster_members[pred_cn];
                    let s2n: Vec<i64> = members_n.iter()
                        .map(|&i| ext_andpop(&docs_ext[i], &q2n) as i64).collect();
                    let order_n = topk_idx(&s2n, members_n.len().min(1));
                    let pred_top1_n = if order_n.is_empty() { usize::MAX } else { members_n[order_n[0]] };
                    if pred_top1_n == g { row.hn_e2e_at1 += 1; }

                    // ── hier-hybrid (tag bit + n-gram, both 同時に corrupted) ──
                    let mut q1h = input_ngram_only(&docs[g], k_clusters);
                    maybe_set_tag(&mut q1h, true_cluster_pos, noise.drop_ppm, &mut rng);
                    maybe_or_wrong_tag(&mut q1h, cluster_lo, cluster_hi,
                                       true_cluster_pos, noise.flip_ppm, &mut rng);
                    add_ngram_noise_ext(&mut q1h, noise.ngram_ppm, &mut rng);
                    let s1h: Vec<i64> = (0..k_clusters)
                        .map(|c| ext_andpop(&clusters_ext[c], &q1h) as i64).collect();
                    let pred_ch = topk_idx(&s1h, 1)[0];
                    let mut q2h = input_ngram_only(&docs[g], k_clusters);
                    maybe_set_tag(&mut q2h, true_doc_pos, noise.drop_ppm, &mut rng);
                    maybe_or_wrong_tag(&mut q2h, doc_lo, doc_hi,
                                       true_doc_pos, noise.flip_ppm, &mut rng);
                    add_ngram_noise_ext(&mut q2h, noise.ngram_ppm, &mut rng);
                    let members_h = &cluster_members[pred_ch];
                    let s2h: Vec<i64> = members_h.iter()
                        .map(|&i| ext_andpop(&docs_ext[i], &q2h) as i64).collect();
                    let order_h = topk_idx(&s2h, members_h.len().min(1));
                    let pred_top1_h = if order_h.is_empty() { usize::MAX } else { members_h[order_h[0]] };
                    if pred_top1_h == g { row.hh_e2e_at1 += 1; }
                }
                let win = row.hh_e2e_at1 > row.ht_e2e_at1 && row.hh_e2e_at1 > row.hn_e2e_at1;
                println!(
                    "    {:>6} | {:>9} | {:>9} | {:>5}/{:<5} | {:>5}/{:<5} | {:>5}/{:<5} | {}",
                    row.ng_ppm, row.p_ppm, row.q_ppm,
                    row.ht_e2e_at1, n_trials,
                    row.hn_e2e_at1, n_trials,
                    row.hh_e2e_at1, n_trials,
                    if win { "YES" } else { "no " }
                );
                rows.push(row);
            }
        }
    }
    rows
}

// 比較対象: E176b 互換 (1-of-N 直交タグのみ, クラスタ軸なし)
//   Stage なし flat retrieval を doc tag-only / ngram-only で測定.
fn eval_flat_e176b(_label: &str, docs: &[Bitmap]) -> (u64, u64, u64) {
    // 拡張幅は本実験と整合するよう k_clusters=0 相当 (NDOC bit のみ末尾に追加)
    let k_clusters = 0;
    let words_ext = WORDS + (NDOC + 63) / 64;
    let mut docs_ext: Vec<Vec<u64>> = Vec::with_capacity(NDOC);
    for i in 0..NDOC {
        let mut e = vec![0u64; words_ext];
        e[..WORDS].copy_from_slice(&docs[i]);
        let pos = V + i;
        e[pos >> 6] |= 1u64 << (pos & 63);
        docs_ext.push(e);
    }
    let mut succ_tag = 0u64;
    let mut succ_ngram_top1 = 0u64;
    let mut succ_ngram_top3 = 0u64;
    for g in 0..NDOC {
        // tag-only: e_g
        let mut q = vec![0u64; words_ext];
        let pos = V + g;
        q[pos >> 6] |= 1u64 << (pos & 63);
        let s: Vec<i64> = (0..NDOC).map(|i| {
            let mut x = 0u32;
            for w in 0..words_ext { x += (docs_ext[i][w] & q[w]).count_ones(); }
            x as i64
        }).collect();
        if topk_idx(&s, 1)[0] == g { succ_tag += 1; }
        // ngram-only: doc[g]
        let mut q2 = vec![0u64; words_ext];
        q2[..WORDS].copy_from_slice(&docs[g]);
        let s2: Vec<i64> = (0..NDOC).map(|i| {
            let mut x = 0u32;
            for w in 0..words_ext { x += (docs_ext[i][w] & q2[w]).count_ones(); }
            x as i64
        }).collect();
        let tk = topk_idx(&s2, 3);
        if tk[0] == g { succ_ngram_top1 += 1; }
        if tk.contains(&g) { succ_ngram_top3 += 1; }
    }
    let _ = k_clusters;
    (succ_tag, succ_ngram_top1, succ_ngram_top3)
}

// ─────────────────────────────────────────────────────
// 主処理
// ─────────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    // K = ceil(sqrt(NDOC)) を整数演算で (公理 A0: f64 不使用)
    let k_clusters = {
        let mut k = 1usize;
        while k * k < NDOC { k += 1; }
        k
    };
    println!(
        "\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}, V={}, K_clusters={}, V''_logical={}) ══════",
        label, n, seg_w, NDOC, V, k_clusters, V + k_clusters + NDOC
    );

    let docs = build_docs(&chars);
    let pop_doc: Vec<u32> = docs.iter().map(pop).collect();
    println!("  docs popcount min/max = {}/{}",
             pop_doc.iter().min().unwrap(), pop_doc.iter().max().unwrap());

    // 1. b_AND_g を E175c の dump から canonical に読込 (fallback で再計算可)
    println!("\n─── Stage A: b_AND_g 入手 (canonical = E175c dump 読込) ───");
    let corpus_key = match label {
        "法律" => "law",
        "GitHubRust" => "rust",
        "Mixture" => "mixture",
        _ => "unknown",
    };
    let recompute_flag = std::env::var("BITRAG_RECOMPUTE_BAND").ok()
        .map(|s| s == "1").unwrap_or(false);
    let t0 = std::time::Instant::now();
    let b_and: Vec<Bitmap> = if recompute_flag {
        println!("  [BITRAG_RECOMPUTE_BAND=1] 非 canonical fallback: 縮小設定 R={}, T_max={} で再計算",
                 N_RESTARTS, T_MAX);
        compute_b_and(&docs, 0xa176_e000)
    } else {
        match load_b_and(corpus_key) {
            Ok(v) => v,
            Err(e) => {
                println!("  [WARN] dump 読込失敗 ({}); 非 canonical fallback で再計算 (R={}, T_max={})",
                         e, N_RESTARTS, T_MAX);
                println!("  [HINT] canonical artifact を生成するには 175c sweep を実行: ");
                println!("         bash artifacts/bitrag/experiment-175c-simd-merge/sweep.sh");
                compute_b_and(&docs, 0xa176_e000)
            }
        }
    };
    let dur_ms = t0.elapsed().as_millis();
    let pops: Vec<u32> = b_and.iter().map(pop).collect();
    let pop_min = *pops.iter().min().unwrap();
    let pop_max = *pops.iter().max().unwrap();
    let pop_avg = pops.iter().map(|&p| p as u64).sum::<u64>() / NDOC as u64;
    println!("  b_AND_g popcount min/avg/max = {}/{}/{}, 入手時間 = {} ms",
             pop_min, pop_avg, pop_max, dur_ms);
    // sanity: argmax(A·b_AND_g) = g ?
    let mut and_argmax_succ = 0u64;
    for g in 0..NDOC {
        let q = score_a_dot_b(&docs, &b_and[g]);
        let mut amx = 0usize; let mut mv = i64::MIN;
        for j in 0..NDOC { if q[j] > mv { mv = q[j]; amx = j; } }
        if amx == g { and_argmax_succ += 1; }
    }
    println!("  argmax(A·b_AND_g) = g  : {}/{} ({}%)",
             and_argmax_succ, NDOC, and_argmax_succ * 100 / NDOC as u64);

    // 2. クラスタリング
    println!("\n─── Stage B: b_AND_g クラスタリング (farthest-first → 最近重心割当, K={}) ───",
             k_clusters);
    let assign = cluster_docs(&b_and, k_clusters);
    let mut counts = vec![0usize; k_clusters];
    for &c in &assign { counts[c] += 1; }
    print!("  cluster size:");
    for (c, &n_in) in counts.iter().enumerate() { print!(" c{}={}", c, n_in); }
    println!();
    print!("  doc → cluster:");
    for (g, &c) in assign.iter().enumerate() { print!(" {}->c{}", g, c); }
    println!();

    // 3. 階層 retrieval 評価
    println!("\n─── Stage C: 階層 retrieval (A''=V+K+N, K={} cluster tags + N={} doc tags) ───",
             k_clusters, NDOC);
    println!("    mode               | s1@1       | s1@2       | s2@1       | e2e@1      | e2e@3      | avg cmp/q");
    let row_tag = eval_hierarchical(label, &docs, &assign, k_clusters, "tag");
    let row_ngram = eval_hierarchical(label, &docs, &assign, k_clusters, "ngram");
    let row_hybrid = eval_hierarchical(label, &docs, &assign, k_clusters, "hybrid");

    // 4. E176b 比較 (flat 1-of-N + flat n-gram only)
    println!("\n─── Stage D: 比較 vs E176b (flat 1-of-N, クラスタ軸なし) ───");
    let (flat_tag, flat_ng_t1, flat_ng_t3) = eval_flat_e176b(label, &docs);
    println!("    flat tag-only top-1            : {}/{} ({}%)",
             flat_tag, NDOC, flat_tag * 100 / NDOC as u64);
    println!("    flat ngram-only top-1          : {}/{} ({}%)",
             flat_ng_t1, NDOC, flat_ng_t1 * 100 / NDOC as u64);
    println!("    flat ngram-only top-3          : {}/{} ({}%)",
             flat_ng_t3, NDOC, flat_ng_t3 * 100 / NDOC as u64);

    // 4.5 ノイズ耐性 sweep (Task #54: 200k ppm までは 500 trial, 500k/1M ppm は 5000 trial で
    //     hier-hybrid vs hier-ngram の数 trial 差を統計的に分離する)
    println!("\n─── Stage E: n-gram noise sweep (Task #54 high-noise stress: 0..1M ppm, 500/5000 trials) ───");
    let density_trials: [(u64, usize); 8] = [
        (0,         500),
        (100,       500),
        (1_000,     500),
        (10_000,    500),
        (50_000,    500),
        (200_000,   500),
        (500_000,  5000),
        (1_000_000, 5000),
    ];
    let noise_rows = eval_noise_sweep(label, &docs, &assign, k_clusters, &density_trials, 0xa176_e_001);
    let _ = noise_rows;

    // 4.6 Task 55: realistic upstream tag-classifier noise sweep
    println!("\n─── Stage F: tag-classifier noise sweep (Task 55, drop p × flip q × n-gram) ───");
    // 小グリッド: p, q ∈ {0%, 30%, 60%}, ng ∈ {50000, 200000} ppm
    let grid_p_ppm: [u64; 3] = [0, 300_000, 600_000];
    let grid_q_ppm: [u64; 3] = [0, 300_000, 600_000];
    let ng_levels_ppm: [u64; 2] = [50_000, 200_000];
    let tf_rows = eval_tag_flip_sweep(label, &docs, &assign, k_clusters,
                                      &grid_p_ppm, &grid_q_ppm, &ng_levels_ppm,
                                      300, 0xa176_e_055);
    // Hybrid 勝利 cell の集計
    let mut win_cells = 0usize;
    let mut total_cells = 0usize;
    let mut hy_min_minus_max_baseline: i64 = i64::MAX;
    let mut tied_or_winning = 0usize;
    for r in &tf_rows {
        total_cells += 1;
        let max_base = r.ht_e2e_at1.max(r.hn_e2e_at1) as i64;
        let hy = r.hh_e2e_at1 as i64;
        if hy > max_base { win_cells += 1; }
        if hy >= max_base { tied_or_winning += 1; }
        let diff = hy - max_base;
        if diff < hy_min_minus_max_baseline { hy_min_minus_max_baseline = diff; }
    }
    println!(
        "  Task55 sweep summary ({}): hybrid > max(tag, ngram) を満たす cells = {}/{}, hybrid >= max = {}/{}, hy - max(baseline) の最小値 = {}",
        label, win_cells, total_cells, tied_or_winning, total_cells, hy_min_minus_max_baseline
    );

    // 5. サマリ表
    println!("\n─── Summary ({}, NDOC={}, K={}) ───", label, NDOC, k_clusters);
    println!("    method                              | recall@1 | recall@3 | doc-cmp/query");
    println!("    flat E176b (tag-only)               | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             flat_tag, NDOC, flat_tag, NDOC, NDOC);
    println!("    flat E176b (ngram-only)             | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             flat_ng_t1, NDOC, flat_ng_t3, NDOC, NDOC);
    println!("    hier E176e (tag-only,   K+|cluster|)| {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             row_tag.end_to_end_at1, NDOC, row_tag.end_to_end_at3, NDOC, row_tag.score_compares);
    println!("    hier E176e (ngram-only, K+|cluster|)| {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             row_ngram.end_to_end_at1, NDOC, row_ngram.end_to_end_at3, NDOC, row_ngram.score_compares);
    println!("    hier E176e (hybrid,     K+|cluster|)| {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             row_hybrid.end_to_end_at1, NDOC, row_hybrid.end_to_end_at3, NDOC, row_hybrid.score_compares);
}

// ── コーパス (E176b と同じ) ────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t); s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub).unwrap()
            .filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
            }
        }
    }
    s
}
fn load_mixture() -> String {
    let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s
}

fn main() {
    println!("=== E176e-OUT-START AND クラスタ ID をタグ bit 化した階層 retrieval ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}, R={}, T_max={}",
             N_GRAM, V, NDOC, N_RESTARTS, T_MAX);
    println!("公理 A0 遵守: u64/i64/u32/u8/usize のみ。f32/f64 不使用。");

    let corpus = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "law".to_string());
    println!("\n[corpus selector] BITRAG_CORPUS = {}", corpus);
    match corpus.as_str() {
        "law"     => run_corpus("法律", &load_law()),
        "rust"    => run_corpus("GitHubRust", &load_rust()),
        "mixture" => run_corpus("Mixture", &load_mixture()),
        _ => panic!("unknown corpus: {}", corpus),
    }

    println!("\n=== E176e-OUT-END ===");
}
