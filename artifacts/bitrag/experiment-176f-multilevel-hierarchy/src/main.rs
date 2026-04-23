// E176f: 3 段階層 retrieval (super-cluster → cluster → doc)
//
// 目的:
//   E176e で 2 段 (cluster → doc) が K + |cluster| ≈ 2√N の比較数で
//   100% recall を達成。本実験は 3 段拡張で N → ~3·N^(1/3) (= O(log N))
//   への圧縮を検証する。拡張行列:
//
//     A''' = [ V (n-gram) | K_super (super tag) | K_cluster (cluster tag) | NDOC (doc tag) ]
//
//   K_cluster = ⌈N^(2/3)⌉, K_super = ⌈N^(1/3)⌉ をそれぞれ farthest-first
//   で割当 (cluster は b_AND_g を Jaccard で, super は cluster の OR proxy を
//   Jaccard で再帰的に)。比較表は flat E176b (N) / 2 段 E176e (~2√N) と並べる。
//
// 公理 A0: f32/f64 不使用。u64/i64/u32/u8/usize のみ。整数演算で全て表現。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit (n-gram 部分)
const NDOC: usize = 16;            // sweep.sh が NDOC ∈ {16, 20, 32} へ書換える

// b_AND fallback 探索パラメタ (canonical dump 不在時のみ使用)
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

// ─── Rng ─────────────────────────────────────────────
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
}
fn random_b(rng: &mut Rng) -> Bitmap {
    let mut b = [0u64; WORDS];
    for w in 0..WORDS { b[w] = rng.next(); }
    b
}

// ─── A^T パターン辞書 + steepest ascent (E175c / E176e と同一) ───
fn build_a_transpose(docs: &[Bitmap]) -> Vec<u64> {
    let mut at = vec![0u64; V];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                at[w * 64 + bit] |= 1u64 << i;
                word &= word - 1;
            }
        }
    }
    at
}
struct PatternIndex {
    patterns: Vec<u64>,
    v_lists: Vec<Vec<u32>>,
}
fn build_pattern_index(at: &[u64]) -> PatternIndex {
    let mut map: std::collections::HashMap<u64, Vec<u32>> = std::collections::HashMap::new();
    for v in 0..V { map.entry(at[v]).or_default().push(v as u32); }
    let mut patterns: Vec<u64> = Vec::with_capacity(map.len());
    let mut v_lists: Vec<Vec<u32>> = Vec::with_capacity(map.len());
    for (p, vs) in map.into_iter() { patterns.push(p); v_lists.push(vs); }
    PatternIndex { patterns, v_lists }
}
fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> Vec<i64> {
    (0..NDOC).map(|i| and_pop(&docs[i], b) as i64).collect()
}
fn steepest_step_simd(b: &mut Bitmap, q: &mut [i64],
                      at: &[u64], pidx: &PatternIndex, g: usize) -> bool {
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

// ─── b_AND_g loader: E175c canonical dump → fallback recompute ───
const E175C_RESULTS_DIR: &str =
    "/home/runner/workspace/artifacts/bitrag/experiment-175c-simd-merge/results";

fn load_b_and(corpus: &str) -> Result<Vec<Bitmap>, String> {
    let path = format!("{}/b_and_{}_n{}.bin", E175C_RESULTS_DIR, corpus, NDOC);
    let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {}", path, e))?;
    let expected = NDOC * WORDS * 8;
    if bytes.len() != expected {
        return Err(format!("size mismatch: {} bytes (expected {})", bytes.len(), expected));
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
    println!("  ── E175c dump 読込 OK: {} ({} bytes) ──", path, bytes.len());
    Ok(out)
}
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

// ─── farthest-first Jaccard クラスタリング (E176e と同義, 任意点集合) ───
fn jaccard_num_den(a: &Bitmap, b: &Bitmap) -> (u64, u64) {
    let mut inter = 0u64;
    let mut uni = 0u64;
    for w in 0..WORDS {
        inter += (a[w] & b[w]).count_ones() as u64;
        uni   += (a[w] | b[w]).count_ones() as u64;
    }
    (inter, uni.max(1))
}
// d1 > d2 (距離) を整数比較で: i1*u2 < i2*u1
fn dist_lt(d1: (u64, u64), d2: (u64, u64)) -> bool { d1.0 * d2.1 < d1.1 * d2.0 }

// 与えられた点集合を K クラスタに割当て (戻り値: (assign[0..n], 各クラスタの member 配列))
fn cluster_points(points: &[Bitmap], k: usize) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = points.len();
    let k = k.min(n).max(1);
    // farthest-first
    let mut centers: Vec<usize> = vec![0];
    while centers.len() < k {
        let mut best_doc: usize = 0;
        let mut best_min: (u64, u64) = (1, 1);
        let mut have_candidate = false;
        for d in 0..n {
            if centers.contains(&d) { continue; }
            let mut max_jac: (u64, u64) = (0, 1);
            for &c in &centers {
                let j = jaccard_num_den(&points[d], &points[c]);
                if j.0 * max_jac.1 > max_jac.0 * j.1 { max_jac = j; }
            }
            if !have_candidate || dist_lt(best_min, max_jac) {
                best_min = max_jac; best_doc = d; have_candidate = true;
            }
        }
        if !have_candidate { break; }
        centers.push(best_doc);
    }
    // 最近 (Jaccard 最大) center に割当
    let mut assign = vec![0usize; n];
    for d in 0..n {
        let mut best_c = 0usize;
        let mut best_j: (u64, u64) = (0, 1);
        for (ci, &c) in centers.iter().enumerate() {
            let j = jaccard_num_den(&points[d], &points[c]);
            if j.0 * best_j.1 > best_j.0 * j.1 { best_j = j; best_c = ci; }
        }
        assign[d] = best_c;
    }
    let mut members: Vec<Vec<usize>> = (0..centers.len()).map(|_| Vec::new()).collect();
    for d in 0..n { members[assign[d]].push(d); }
    (assign, members)
}

// ─── 拡張ビットマップ A''' = [V | K_super | K_cluster | NDOC] ───
fn ext_words(k_super: usize, k_cluster: usize) -> usize {
    WORDS + (k_super + k_cluster + NDOC + 63) / 64
}
fn make_ext(k_super: usize, k_cluster: usize) -> Vec<u64> { vec![0u64; ext_words(k_super, k_cluster)] }
fn ext_set(b: &mut [u64], pos: usize) { b[pos >> 6] |= 1u64 << (pos & 63); }
fn ext_andpop(a: &[u64], b: &[u64]) -> u32 {
    let n = a.len().min(b.len());
    let mut s = 0u32;
    for w in 0..n { s += (a[w] & b[w]).count_ones(); }
    s
}
// オフセット: V .. V+K_super (super tag), V+K_super .. V+K_super+K_cluster (cluster tag),
//             V+K_super+K_cluster .. V+K_super+K_cluster+NDOC (doc tag)
fn off_super() -> usize { V }
fn off_cluster(k_super: usize) -> usize { V + k_super }
fn off_doc(k_super: usize, k_cluster: usize) -> usize { V + k_super + k_cluster }

fn build_docs_ext(docs: &[Bitmap], assign_c: &[usize], assign_s: &[usize],
                  k_super: usize, k_cluster: usize) -> Vec<Vec<u64>> {
    (0..NDOC).map(|i| {
        let mut e = make_ext(k_super, k_cluster);
        e[..WORDS].copy_from_slice(&docs[i]);
        let s = assign_s[assign_c[i]];     // doc i の super-cluster
        ext_set(&mut e, off_super() + s);
        ext_set(&mut e, off_cluster(k_super) + assign_c[i]);
        ext_set(&mut e, off_doc(k_super, k_cluster) + i);
        e
    }).collect()
}
// クラスタ proxy (Stage 2): cluster c に属する全 doc の n-gram OR + cluster tag c
fn build_clusters_ext(docs: &[Bitmap], assign_c: &[usize], assign_s: &[usize],
                      k_super: usize, k_cluster: usize) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = (0..k_cluster).map(|_| make_ext(k_super, k_cluster)).collect();
    for i in 0..NDOC {
        let c = assign_c[i];
        for w in 0..WORDS { out[c][w] |= docs[i][w]; }
        ext_set(&mut out[c], off_cluster(k_super) + c);
        ext_set(&mut out[c], off_super() + assign_s[c]);
    }
    out
}
// super-cluster proxy (Stage 1): super s に属する全 doc の n-gram OR + super tag s
fn build_supers_ext(docs: &[Bitmap], assign_c: &[usize], assign_s: &[usize],
                    k_super: usize, k_cluster: usize) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = (0..k_super).map(|_| make_ext(k_super, k_cluster)).collect();
    for i in 0..NDOC {
        let s = assign_s[assign_c[i]];
        for w in 0..WORDS { out[s][w] |= docs[i][w]; }
        ext_set(&mut out[s], off_super() + s);
    }
    out
}

fn input_super_tag(s: usize, k_super: usize, k_cluster: usize) -> Vec<u64> {
    let mut b = make_ext(k_super, k_cluster);
    ext_set(&mut b, off_super() + s); b
}
fn input_cluster_tag(c: usize, k_super: usize, k_cluster: usize) -> Vec<u64> {
    let mut b = make_ext(k_super, k_cluster);
    ext_set(&mut b, off_cluster(k_super) + c); b
}
fn input_doc_tag(g: usize, k_super: usize, k_cluster: usize) -> Vec<u64> {
    let mut b = make_ext(k_super, k_cluster);
    ext_set(&mut b, off_doc(k_super, k_cluster) + g); b
}
fn input_ngram_only(d: &Bitmap, k_super: usize, k_cluster: usize) -> Vec<u64> {
    let mut e = make_ext(k_super, k_cluster);
    e[..WORDS].copy_from_slice(d); e
}

fn topk_idx(s: &[i64], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..s.len()).collect();
    idx.sort_by(|&a, &b| s[b].cmp(&s[a]).then(a.cmp(&b)));
    idx.truncate(k); idx
}

// ─── 評価 ───────────────────────────────────────────
struct EvalRow {
    name: &'static str,
    s1_at1: u64, s2_at1: u64, s3_at1: u64,
    s2_at1_denom: u64, s3_at1_denom: u64,
    e2e_at1: u64, e2e_at3: u64,
    score_compares: u64,
}

fn eval_3level(docs: &[Bitmap], assign_c: &[usize], assign_s: &[usize],
               cl_members: &[Vec<usize>], su_clusters: &[Vec<usize>],
               k_super: usize, k_cluster: usize, mode: &str) -> EvalRow {
    let docs_ext = build_docs_ext(docs, assign_c, assign_s, k_super, k_cluster);
    let cl_ext = build_clusters_ext(docs, assign_c, assign_s, k_super, k_cluster);
    let su_ext = build_supers_ext(docs, assign_c, assign_s, k_super, k_cluster);

    let mut row = EvalRow {
        name: match mode { "tag"=>"hier3(tag-only)", "ngram"=>"hier3(ngram-only)", _=>"?"},
        s1_at1: 0, s2_at1: 0, s3_at1: 0,
        s2_at1_denom: 0, s3_at1_denom: 0,
        e2e_at1: 0, e2e_at3: 0, score_compares: 0,
    };
    let mut total_compares: u64 = 0;

    for g in 0..NDOC {
        let true_c = assign_c[g];
        let true_s = assign_s[true_c];

        // Stage 1: super-cluster top-1
        let q1 = match mode {
            "tag"   => input_super_tag(true_s, k_super, k_cluster),
            "ngram" => input_ngram_only(&docs[g], k_super, k_cluster),
            _ => unreachable!(),
        };
        let s1: Vec<i64> = (0..k_super)
            .map(|s| ext_andpop(&su_ext[s], &q1) as i64).collect();
        let pred_s = topk_idx(&s1, 1)[0];
        if pred_s == true_s { row.s1_at1 += 1; }
        total_compares += k_super as u64;

        // Stage 2: cluster top-1 within predicted super
        let q2 = match mode {
            "tag"   => input_cluster_tag(true_c, k_super, k_cluster),
            "ngram" => input_ngram_only(&docs[g], k_super, k_cluster),
            _ => unreachable!(),
        };
        let cands_c = &su_clusters[pred_s];
        total_compares += cands_c.len() as u64;
        let s2: Vec<i64> = cands_c.iter()
            .map(|&c| ext_andpop(&cl_ext[c], &q2) as i64).collect();
        let pred_c = if s2.is_empty() { usize::MAX }
                     else { cands_c[topk_idx(&s2, 1)[0]] };
        if pred_s == true_s {
            row.s2_at1_denom += 1;
            if pred_c == true_c { row.s2_at1 += 1; }
        }

        // Stage 3: doc top-k within predicted cluster
        let q3 = match mode {
            "tag"   => input_doc_tag(g, k_super, k_cluster),
            "ngram" => input_ngram_only(&docs[g], k_super, k_cluster),
            _ => unreachable!(),
        };
        let cands_d: &[usize] = if pred_c == usize::MAX { &[] } else { &cl_members[pred_c] };
        total_compares += cands_d.len() as u64;
        let s3: Vec<i64> = cands_d.iter()
            .map(|&i| ext_andpop(&docs_ext[i], &q3) as i64).collect();
        let order = topk_idx(&s3, cands_d.len().min(3));
        let pred_d_top1 = if order.is_empty() { usize::MAX } else { cands_d[order[0]] };
        let pred_top3: Vec<usize> = order.iter().map(|&oi| cands_d[oi]).collect();
        if pred_c == true_c {
            row.s3_at1_denom += 1;
            if pred_d_top1 == g { row.s3_at1 += 1; }
        }
        if pred_d_top1 == g { row.e2e_at1 += 1; }
        if pred_top3.contains(&g) { row.e2e_at3 += 1; }
    }
    row.score_compares = total_compares / NDOC as u64;
    println!(
        "    {:<20} | s1@1 = {:>2}/{:<2} | s2@1 = {:>2}/{:<2} | s3@1 = {:>2}/{:<2} | e2e@1 = {:>2}/{:<2} | e2e@3 = {:>2}/{:<2} | avg cmp/q = {:>3}",
        row.name,
        row.s1_at1, NDOC,
        row.s2_at1, row.s2_at1_denom.max(1),
        row.s3_at1, row.s3_at1_denom.max(1),
        row.e2e_at1, NDOC,
        row.e2e_at3, NDOC,
        row.score_compares,
    );
    row
}

// 2 段階層 (E176e 同等) を本実験内で再評価し直接比較する
fn eval_2level(docs: &[Bitmap], assign_c: &[usize], cl_members: &[Vec<usize>],
               k_super_zero: usize, k_cluster: usize, mode: &str) -> EvalRow {
    // assign_s をダミー (全 cluster → super 0) にして k_super=1 で eval すると等価
    let assign_s_dummy = vec![0usize; k_cluster];
    let su_clusters = vec![(0..k_cluster).collect::<Vec<_>>()];
    // Stage1 は K_super=1 で 1 比較のみ → 実質 stage2 から
    let _ = k_super_zero;
    let docs_ext = {
        let k_super = 1;
        let k_cluster_ = k_cluster;
        let mut v = Vec::with_capacity(NDOC);
        for i in 0..NDOC {
            let mut e = vec![0u64; WORDS + (k_super + k_cluster_ + NDOC + 63) / 64];
            e[..WORDS].copy_from_slice(&docs[i]);
            // cluster tag (offset = V + k_super)
            let pos_c = V + k_super + assign_c[i];
            e[pos_c >> 6] |= 1u64 << (pos_c & 63);
            // doc tag
            let pos_d = V + k_super + k_cluster_ + i;
            e[pos_d >> 6] |= 1u64 << (pos_d & 63);
            v.push(e);
        }
        v
    };
    let cl_ext: Vec<Vec<u64>> = (0..k_cluster).map(|c| {
        let k_super = 1;
        let mut e = vec![0u64; WORDS + (k_super + k_cluster + NDOC + 63) / 64];
        for &i in &cl_members[c] { for w in 0..WORDS { e[w] |= docs[i][w]; } }
        let pos_c = V + k_super + c;
        e[pos_c >> 6] |= 1u64 << (pos_c & 63);
        e
    }).collect();
    let mut row = EvalRow {
        name: match mode { "tag"=>"hier2(tag-only)", "ngram"=>"hier2(ngram-only)", _=>"?"},
        s1_at1: 0, s2_at1: 0, s3_at1: 0,
        s2_at1_denom: 0, s3_at1_denom: 0,
        e2e_at1: 0, e2e_at3: 0, score_compares: 0,
    };
    let mut total: u64 = 0;
    let words_ext = WORDS + (1 + k_cluster + NDOC + 63) / 64;
    for g in 0..NDOC {
        let true_c = assign_c[g];
        let q1 = {
            let mut q = vec![0u64; words_ext];
            match mode {
                "tag"   => { let pos = V + 1 + true_c; q[pos >> 6] |= 1u64 << (pos & 63); }
                "ngram" => { q[..WORDS].copy_from_slice(&docs[g]); }
                _ => unreachable!(),
            }
            q
        };
        let s1: Vec<i64> = (0..k_cluster)
            .map(|c| ext_andpop(&cl_ext[c], &q1) as i64).collect();
        let pred_c = topk_idx(&s1, 1)[0];
        total += k_cluster as u64;
        if pred_c == true_c { row.s2_at1 += 1; row.s2_at1_denom += 1; }
        else { row.s2_at1_denom += 1; }
        let q2 = {
            let mut q = vec![0u64; words_ext];
            match mode {
                "tag"   => { let pos = V + 1 + k_cluster + g; q[pos >> 6] |= 1u64 << (pos & 63); }
                "ngram" => { q[..WORDS].copy_from_slice(&docs[g]); }
                _ => unreachable!(),
            }
            q
        };
        let cands = &cl_members[pred_c];
        total += cands.len() as u64;
        let s2: Vec<i64> = cands.iter()
            .map(|&i| ext_andpop(&docs_ext[i], &q2) as i64).collect();
        let order = topk_idx(&s2, cands.len().min(3));
        let pred_top1 = if order.is_empty() { usize::MAX } else { cands[order[0]] };
        let pred_top3: Vec<usize> = order.iter().map(|&oi| cands[oi]).collect();
        if pred_top1 == g { row.e2e_at1 += 1; }
        if pred_top3.contains(&g) { row.e2e_at3 += 1; }
    }
    row.score_compares = total / NDOC as u64;
    let _ = assign_s_dummy; let _ = su_clusters;
    println!(
        "    {:<20} | s2@1 = {:>2}/{:<2} | e2e@1 = {:>2}/{:<2} | e2e@3 = {:>2}/{:<2} | avg cmp/q = {:>3}",
        row.name,
        row.s2_at1, row.s2_at1_denom.max(1),
        row.e2e_at1, NDOC,
        row.e2e_at3, NDOC,
        row.score_compares,
    );
    row
}

fn eval_flat(docs: &[Bitmap], mode: &str) -> EvalRow {
    let words_ext = WORDS + (NDOC + 63) / 64;
    let mut docs_ext: Vec<Vec<u64>> = Vec::with_capacity(NDOC);
    for i in 0..NDOC {
        let mut e = vec![0u64; words_ext];
        e[..WORDS].copy_from_slice(&docs[i]);
        let pos = V + i;
        e[pos >> 6] |= 1u64 << (pos & 63);
        docs_ext.push(e);
    }
    let mut row = EvalRow {
        name: match mode { "tag"=>"flat (tag-only)", "ngram"=>"flat (ngram-only)", _=>"?"},
        s1_at1: 0, s2_at1: 0, s3_at1: 0,
        s2_at1_denom: 0, s3_at1_denom: 0,
        e2e_at1: 0, e2e_at3: 0, score_compares: NDOC as u64,
    };
    for g in 0..NDOC {
        let mut q = vec![0u64; words_ext];
        match mode {
            "tag"   => { let pos = V + g; q[pos >> 6] |= 1u64 << (pos & 63); }
            "ngram" => { q[..WORDS].copy_from_slice(&docs[g]); }
            _ => unreachable!(),
        }
        let s: Vec<i64> = (0..NDOC)
            .map(|i| ext_andpop(&docs_ext[i], &q) as i64).collect();
        let order = topk_idx(&s, 3);
        if order[0] == g { row.e2e_at1 += 1; }
        if order.contains(&g) { row.e2e_at3 += 1; }
    }
    println!(
        "    {:<20} |                                                     e2e@1 = {:>2}/{:<2} | e2e@3 = {:>2}/{:<2} | avg cmp/q = {:>3}",
        row.name, row.e2e_at1, NDOC, row.e2e_at3, NDOC, row.score_compares,
    );
    row
}

// ─── 主処理 ─────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    // K_cluster = ⌈N^(2/3)⌉, K_super = ⌈N^(1/3)⌉ を整数演算で
    let k_super = {
        let mut k = 1usize;
        while k * k * k < NDOC { k += 1; }
        k
    };
    let k_cluster = {
        // N^(2/3) = (N^2)^(1/3)
        let n2 = NDOC * NDOC;
        let mut k = 1usize;
        while k * k * k < n2 { k += 1; }
        k
    };
    println!(
        "\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}, V={}, K_super={}, K_cluster={}) ══════",
        label, n, seg_w, NDOC, V, k_super, k_cluster
    );
    println!("  予測 cmp/q (3 段) ≈ K_super + N/K_super/K_cluster_per_super + N/K_cluster ≈ 3·N^(1/3)");

    let docs = build_docs(&chars);
    let pop_doc: Vec<u32> = docs.iter().map(pop).collect();
    println!("  docs popcount min/max = {}/{}",
             pop_doc.iter().min().unwrap(), pop_doc.iter().max().unwrap());

    // 1. b_AND_g (canonical 175c dump → fallback recompute)
    println!("\n─── Stage A: b_AND_g 入手 ───");
    let corpus_key = match label {
        "法律" => "law", "GitHubRust" => "rust", "Mixture" => "mixture",
        _ => "unknown",
    };
    let recompute_flag = std::env::var("BITRAG_RECOMPUTE_BAND").ok()
        .map(|s| s == "1").unwrap_or(false);
    let t0 = std::time::Instant::now();
    let b_and: Vec<Bitmap> = if recompute_flag {
        println!("  [BITRAG_RECOMPUTE_BAND=1] 非 canonical fallback (R={}, T_max={})",
                 N_RESTARTS, T_MAX);
        compute_b_and(&docs, 0xa176_f000)
    } else {
        match load_b_and(corpus_key) {
            Ok(v) => v,
            Err(e) => {
                println!("  [WARN] dump 読込失敗 ({}); 非 canonical fallback (R={}, T_max={})",
                         e, N_RESTARTS, T_MAX);
                compute_b_and(&docs, 0xa176_f000)
            }
        }
    };
    let dur_ms = t0.elapsed().as_millis();
    let pops: Vec<u32> = b_and.iter().map(pop).collect();
    let pop_min = *pops.iter().min().unwrap();
    let pop_max = *pops.iter().max().unwrap();
    let pop_avg = pops.iter().map(|&p| p as u64).sum::<u64>() / NDOC as u64;
    println!("  b_AND_g popcount min/avg/max = {}/{}/{}, 時間 = {} ms",
             pop_min, pop_avg, pop_max, dur_ms);
    let mut and_ok = 0u64;
    for g in 0..NDOC {
        let q = score_a_dot_b(&docs, &b_and[g]);
        let mut amx = 0usize; let mut mv = i64::MIN;
        for j in 0..NDOC { if q[j] > mv { mv = q[j]; amx = j; } }
        if amx == g { and_ok += 1; }
    }
    println!("  argmax(A·b_AND_g) = g  : {}/{} ({}%)",
             and_ok, NDOC, and_ok * 100 / NDOC as u64);

    // 2. Level 1: doc → cluster (K_cluster クラスタ, b_AND_g を Jaccard)
    println!("\n─── Stage B1: b_AND_g → {} クラスタ (farthest-first Jaccard) ───", k_cluster);
    let (assign_c, cl_members) = cluster_points(&b_and, k_cluster);
    print!("  cluster size:");
    for (c, m) in cl_members.iter().enumerate() { print!(" c{}={}", c, m.len()); }
    println!();

    // 3. Level 2: cluster → super-cluster (cluster proxy = members の b_AND_g OR を Jaccard)
    println!("\n─── Stage B2: cluster proxy → {} super-cluster (再帰 farthest-first) ───", k_super);
    // cluster proxy = メンバーの b_AND_g を OR
    let cluster_proxies: Vec<Bitmap> = (0..k_cluster).map(|c| {
        let mut p: Bitmap = [0u64; WORDS];
        for &i in &cl_members[c] { for w in 0..WORDS { p[w] |= b_and[i][w]; } }
        p
    }).collect();
    let (assign_s, su_clusters) = cluster_points(&cluster_proxies, k_super);
    print!("  super-cluster size (in #clusters):");
    for (s, c) in su_clusters.iter().enumerate() { print!(" s{}={}", s, c.len()); }
    println!();
    print!("  cluster → super:");
    for (c, &s) in assign_s.iter().enumerate() { print!(" c{}->s{}", c, s); }
    println!();

    // 4. 評価
    println!("\n─── Stage C: 3 段階層 retrieval (A'''=V+K_s+K_c+N) ───");
    println!("    mode                 | s1@1       | s2@1       | s3@1       | e2e@1      | e2e@3      | avg cmp/q");
    let r3_tag = eval_3level(&docs, &assign_c, &assign_s, &cl_members, &su_clusters,
                             k_super, k_cluster, "tag");
    let r3_ng  = eval_3level(&docs, &assign_c, &assign_s, &cl_members, &su_clusters,
                             k_super, k_cluster, "ngram");

    println!("\n─── Stage D: 2 段階層 (E176e 同等; 同じ assign_c で再評価) ───");
    println!("    mode                 | s2@1       | e2e@1      | e2e@3      | avg cmp/q");
    let r2_tag = eval_2level(&docs, &assign_c, &cl_members, k_super, k_cluster, "tag");
    let r2_ng  = eval_2level(&docs, &assign_c, &cl_members, k_super, k_cluster, "ngram");

    println!("\n─── Stage E: flat (E176b 同等) ───");
    let rf_tag = eval_flat(&docs, "tag");
    let rf_ng  = eval_flat(&docs, "ngram");

    // 5. 比較表
    println!("\n─── Comparison Table ({}, NDOC={}) ───", label, NDOC);
    println!("    method                              | recall@1 | recall@3 | doc-cmp/query");
    println!("    flat E176b (tag-only)               | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             rf_tag.e2e_at1, NDOC, rf_tag.e2e_at3, NDOC, rf_tag.score_compares);
    println!("    flat E176b (ngram-only)             | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             rf_ng.e2e_at1, NDOC, rf_ng.e2e_at3, NDOC, rf_ng.score_compares);
    println!("    2-level E176e (tag-only)            | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             r2_tag.e2e_at1, NDOC, r2_tag.e2e_at3, NDOC, r2_tag.score_compares);
    println!("    2-level E176e (ngram-only)          | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             r2_ng.e2e_at1, NDOC, r2_ng.e2e_at3, NDOC, r2_ng.score_compares);
    println!("    3-level E176f (tag-only)            | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             r3_tag.e2e_at1, NDOC, r3_tag.e2e_at3, NDOC, r3_tag.score_compares);
    println!("    3-level E176f (ngram-only)          | {:>4}/{:<2} | {:>4}/{:<2} | {:>5}",
             r3_ng.e2e_at1, NDOC, r3_ng.e2e_at3, NDOC, r3_ng.score_compares);
}

// ─── コーパス (E176b / E176e と同じ) ──────────────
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
    println!("=== E176f-OUT-START 3-level cluster-tag hierarchy (super → cluster → doc) ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}, R(fallback)={}, T_max(fallback)={}",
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
    println!("\n=== E176f-OUT-END ===");
}
