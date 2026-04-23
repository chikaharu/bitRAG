// E184: パンチカード patchwork 演算子と新規性測定
//
// What & Why:
//   E175c/E176d で得た各 doc のパンチカード b_AND_g (~50–100 bit を主に
//   greedy 削除 / R=4–8 の AND 合成で得る) を素材に, 複数枚を bitwise
//   OR / AND / XOR / 差集合 (A AND NOT B...) で合成する patchwork 演算を
//   実装。合成カードの retrieval 挙動 (popcount 分布, argmax, Jaccard) と
//   新規性 (どの training doc にも一致しない比率) を 3 コーパスで測定する。
//
// 公理 A0: f32/f64 不使用。u64/i64/u32/u8/usize のみ。
// スケジューラ: sweep.sh から qsub 経由。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64; // 65536 bit
// NDOC は corpus ごとに sweep.sh で sed 書換 (default 8)
const NDOC: usize = 8;

// b_AND_g 計算パラメタ (E175c/E176a と同じ R=8 / T=2000)
const N_RESTARTS: usize = 8;
const T_MAX: usize = 2000;
// E176d 式 greedy 削除で b_AND_g を ~K_REDUCE bit に圧縮 (punch card レベル)
const K_REDUCE: usize = 100;
// patchwork: k = 2..=K_MAX_CAP, ただし min(NDOC, K_MAX_CAP)
const K_MAX_CAP: usize = 5;

// argmax tie / Jaccard 新規性しきい値
const NOVELTY_JACCARD_NUM: u64 = 1; // < 0.10 を「ほぼ無関係」と判定
const NOVELTY_JACCARD_DEN: u64 = 10;

type Bitmap = [u64; WORDS];

// ── ビット操作 ─────────────────────────────────────────────
#[inline]
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline]
fn set_bit(b: &mut Bitmap, h: u16) {
    b[(h >> 6) as usize] |= 1u64 << (h & 63);
}
#[inline]
fn test_bit(b: &Bitmap, v: usize) -> bool {
    (b[v >> 6] >> (v & 63)) & 1 == 1
}
#[inline]
fn pop(b: &Bitmap) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}
#[inline]
fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & b[w]).count_ones();
    }
    s
}
#[inline]
fn or_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] | b[w]).count_ones();
    }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM {
        return b;
    }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
    }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n {
        return build_bitmap(&chars[start..end]);
    }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC)
        .map(|i| {
            let s = i * seg_w;
            let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
            build_bitmap_wrap(chars, s, s + elen)
        })
        .collect()
}

// ── RNG (xoshiro mix, A0 遵守) ─────────────────────────────
struct Rng {
    s: u64,
}
impl Rng {
    fn new(seed: u64) -> Self {
        Rng {
            s: seed.wrapping_add(0x9e3779b97f4a7c15),
        }
    }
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
    for w in 0..WORDS {
        b[w] = rng.next();
    }
    b
}

// ── b_AND_g 計算 (E176e fallback と同等の SIMD steepest ascent) ─────
fn build_a_transpose(docs: &[Bitmap]) -> Vec<u32> {
    assert!(NDOC <= 32);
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
    for v in 0..V {
        map.entry(at[v]).or_default().push(v as u32);
    }
    let mut patterns: Vec<u32> = Vec::with_capacity(map.len());
    let mut v_lists: Vec<Vec<u32>> = Vec::with_capacity(map.len());
    for (p, vs) in map.into_iter() {
        patterns.push(p);
        v_lists.push(vs);
    }
    PatternIndex { patterns, v_lists }
}
fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> Vec<i64> {
    (0..NDOC).map(|i| and_pop(&docs[i], b) as i64).collect()
}
fn steepest_step_simd(
    b: &mut Bitmap,
    q: &mut [i64],
    at: &[u32],
    pidx: &PatternIndex,
    g: usize,
) -> bool {
    let mut max_other = i64::MIN;
    for j in 0..NDOC {
        if j != g && q[j] > max_other {
            max_other = q[j];
        }
    }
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
            if j == g {
                continue;
            }
            let bit = ((p >> j) & 1) as i64;
            let np = q[j] + bit;
            let nn = q[j] - bit;
            if np > new_max_pos {
                new_max_pos = np;
            }
            if nn > new_max_neg {
                new_max_neg = nn;
            }
        }
        let new_gap_pos = new_qg_pos - new_max_pos;
        let new_gap_neg = new_qg_neg - new_max_neg;
        if new_gap_pos > best_gap {
            for &v in &pidx.v_lists[pi] {
                if !test_bit(b, v as usize) {
                    best_v = v as i32;
                    best_gap = new_gap_pos;
                    break;
                }
            }
        }
        if new_gap_neg > best_gap {
            for &v in &pidx.v_lists[pi] {
                if test_bit(b, v as usize) {
                    best_v = v as i32;
                    best_gap = new_gap_neg;
                    break;
                }
            }
        }
    }
    if best_v >= 0 {
        let v = best_v as usize;
        let p = at[v];
        let sign: i64 = if test_bit(b, v) { -1 } else { 1 };
        for i in 0..NDOC {
            if (p >> i) & 1 == 1 {
                q[i] += sign;
            }
        }
        b[v >> 6] ^= 1u64 << (v & 63);
        true
    } else {
        false
    }
}

// 各 g について R 個の独立解を AND 合成 → b_AND_g (生 ~1800 bit)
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
                if !steepest_step_simd(&mut b, &mut q, &at, &pidx, g) {
                    break;
                }
            }
            for w in 0..WORDS {
                acc[w] &= b[w];
            }
        }
        b_and.push(acc);
    }
    b_and
}

// E176d 式 greedy 削除: 生 b_and から「Δgap = A[max_other][v] − A[g][v] が最大の bit」
// を 1 つずつ削除し popcount=k_target に到達まで繰り返す。
// 各 step で max_other (= argmax_{j≠g} q[j]) を再計算して厳密 gap を維持。
fn greedy_reduce(docs: &[Bitmap], b_init: &Bitmap, g: usize, k_target: usize) -> Bitmap {
    let mut b = *b_init;
    let mut q = score_a_dot_b(docs, &b);
    loop {
        let cur_pop = pop(&b) as usize;
        if cur_pop <= k_target {
            break;
        }
        // max_other index
        let mut max_other_j = 0usize;
        let mut max_other_v = i64::MIN;
        for j in 0..NDOC {
            if j != g && q[j] > max_other_v {
                max_other_v = q[j];
                max_other_j = j;
            }
        }
        // 最も「他 doc に有利で g に不利」な bit を選択
        // Δgap (削除時) = (A[g][v] − A[max_other][v]) を最小にしたい (= 削除すると gap が最も増える)
        // → A[max_other][v] − A[g][v] が最大の v を削除
        let mut best_v: i32 = -1;
        let mut best_score: i32 = i32::MIN;
        for w in 0..WORDS {
            let mut word = b[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                let g_bit = if test_bit(&docs[g], v) { 1i32 } else { 0 };
                let o_bit = if test_bit(&docs[max_other_j], v) {
                    1i32
                } else {
                    0
                };
                let s = o_bit - g_bit;
                if s > best_score {
                    best_score = s;
                    best_v = v as i32;
                }
                word &= word - 1;
            }
        }
        if best_v < 0 {
            break;
        }
        let v = best_v as usize;
        // q を 更新 (bit 消去)
        for i in 0..NDOC {
            if test_bit(&docs[i], v) {
                q[i] -= 1;
            }
        }
        b[v >> 6] ^= 1u64 << (v & 63);
    }
    b
}

fn reduce_all(docs: &[Bitmap], b_and_full: &[Bitmap], k_target: usize) -> Vec<Bitmap> {
    (0..NDOC)
        .map(|g| greedy_reduce(docs, &b_and_full[g], g, k_target))
        .collect()
}

// ── patchwork 4 演算子 (k 枚の入力カード) ───────────────────
//   OR : ∪
//   AND: ∩
//   XOR: 対称差 (奇数枚にのみ含まれる bit)
//   DIFF: smallest indexed card \ (∪ rest)   ← 非対称, 最小 index を被減数に固定
fn patch_or(cards: &[&Bitmap]) -> Bitmap {
    let mut o = [0u64; WORDS];
    for c in cards {
        for w in 0..WORDS {
            o[w] |= c[w];
        }
    }
    o
}
fn patch_and(cards: &[&Bitmap]) -> Bitmap {
    let mut o = [u64::MAX; WORDS];
    for c in cards {
        for w in 0..WORDS {
            o[w] &= c[w];
        }
    }
    o
}
fn patch_xor(cards: &[&Bitmap]) -> Bitmap {
    let mut o = [0u64; WORDS];
    for c in cards {
        for w in 0..WORDS {
            o[w] ^= c[w];
        }
    }
    o
}
fn patch_diff(cards: &[&Bitmap]) -> Bitmap {
    // cards[0] AND NOT (cards[1] | ... | cards[k-1])
    let mut union_rest = [0u64; WORDS];
    for c in &cards[1..] {
        for w in 0..WORDS {
            union_rest[w] |= c[w];
        }
    }
    let mut o = [0u64; WORDS];
    for w in 0..WORDS {
        o[w] = cards[0][w] & !union_rest[w];
    }
    o
}

// ── 組合せ列挙 (lexicographic) ──────────────────────────────
fn combinations(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    if k == 0 || k > n {
        return out;
    }
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        out.push(idx.clone());
        // 次の組合せ
        let mut i = k;
        while i > 0 {
            i -= 1;
            if idx[i] != i + n - k {
                break;
            }
        }
        if idx[i] == i + n - k {
            break;
        }
        idx[i] += 1;
        for j in (i + 1)..k {
            idx[j] = idx[j - 1] + 1;
        }
    }
    out
}

// ── メトリクス集計 ─────────────────────────────────────────
struct OpStats {
    op: &'static str,
    k: usize,
    n_combos: usize,
    pop_min: u32,
    pop_med: u32,
    pop_max: u32,
    // argmax: doc 別カウント (NDOC 要素)
    argmax_count: Vec<u64>,
    // tie: 最大値が 2 個以上の doc に並ぶ件数
    tie_count: u64,
    // empty: popcount = 0 → スコア全 0, argmax は doc 0 に倒れるが除外
    empty_count: u64,
    // Jaccard ヒストグラム: bin = (best Jaccard bucket 0..=10), 各 doc に対し最大値を取る
    // 全 (combo, doc) ペアの Jaccard を集計
    jac_hist_pairs: [u64; 11],
    // best Jaccard (combo の任意 training doc に対する最大) 分布
    jac_hist_best: [u64; 11],
    // 新規性: best Jaccard < 0.10 もしくは argmax tie のカード数 / 全カード数
    novel_count: u64,
}

fn percentile(sorted: &[u32], num: u32, den: u32) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() as u64 * num as u64) / den as u64) as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn argmax_with_tie(scores: &[i64]) -> (usize, bool, i64) {
    let mut max_v = i64::MIN;
    let mut max_i = 0usize;
    for i in 0..scores.len() {
        if scores[i] > max_v {
            max_v = scores[i];
            max_i = i;
        }
    }
    let mut tie = 0;
    for &s in scores {
        if s == max_v {
            tie += 1;
        }
    }
    (max_i, tie >= 2, max_v)
}

fn jaccard_bucket(inter: u64, uni: u64) -> usize {
    if uni == 0 {
        return 0;
    }
    let b = (inter * 10) / uni;
    if b > 10 {
        10
    } else {
        b as usize
    }
}

fn compute_op_stats(
    op_name: &'static str,
    k: usize,
    combos: &[Vec<usize>],
    cards: &[Bitmap],
    docs: &[Bitmap],
    op_fn: fn(&[&Bitmap]) -> Bitmap,
) -> OpStats {
    let mut pops: Vec<u32> = Vec::with_capacity(combos.len());
    let mut argmax_count = vec![0u64; NDOC];
    let mut tie_count = 0u64;
    let mut empty_count = 0u64;
    let mut jac_hist_pairs = [0u64; 11];
    let mut jac_hist_best = [0u64; 11];
    let mut novel_count = 0u64;

    for combo in combos {
        let refs: Vec<&Bitmap> = combo.iter().map(|&i| &cards[i]).collect();
        let merged = op_fn(&refs);
        let p = pop(&merged);
        pops.push(p);
        if p == 0 {
            empty_count += 1;
            // empty card は argmax 不定 → novel 判定で集計
            novel_count += 1;
            // best Jaccard = 0 → bucket 0
            jac_hist_best[0] += 1;
            for _d in 0..NDOC {
                jac_hist_pairs[0] += 1;
            }
            continue;
        }
        let scores = score_a_dot_b(docs, &merged);
        let (am, tie, _max_v) = argmax_with_tie(&scores);
        argmax_count[am] += 1;
        if tie {
            tie_count += 1;
        }
        // 全 doc に対する Jaccard
        let mut best_inter: u64 = 0;
        let mut best_uni: u64 = 1;
        for d in 0..NDOC {
            let inter = and_pop(&merged, &docs[d]) as u64;
            let uni = or_pop(&merged, &docs[d]) as u64;
            let bk = jaccard_bucket(inter, uni);
            jac_hist_pairs[bk] += 1;
            // best (max Jaccard): inter/uni 比較
            if inter * best_uni > best_inter * uni {
                best_inter = inter;
                best_uni = uni.max(1);
            }
        }
        let best_bk = jaccard_bucket(best_inter, best_uni);
        jac_hist_best[best_bk] += 1;
        // 新規性: best Jaccard < 0.10 もしくは tie
        let novel_by_jac = best_inter * NOVELTY_JACCARD_DEN < NOVELTY_JACCARD_NUM * best_uni;
        if novel_by_jac || tie {
            novel_count += 1;
        }
    }

    pops.sort();
    let pop_min = if pops.is_empty() { 0 } else { pops[0] };
    let pop_max = if pops.is_empty() {
        0
    } else {
        *pops.last().unwrap()
    };
    let pop_med = percentile(&pops, 1, 2);

    OpStats {
        op: op_name,
        k,
        n_combos: combos.len(),
        pop_min,
        pop_med,
        pop_max,
        argmax_count,
        tie_count,
        empty_count,
        jac_hist_pairs,
        jac_hist_best,
        novel_count,
    }
}

fn print_stats_int(label: &str, st: &OpStats) {
    let novel_pct_x10 = if st.n_combos == 0 {
        0
    } else {
        (st.novel_count * 1000) / st.n_combos as u64
    };
    println!(
        "  [{}] op={:<4} k={} | combos={:>6} | pop min/med/max = {:>5} / {:>5} / {:>5} | tie = {:>5} | empty = {:>4} | novel = {:>5} ({}.{}%)",
        label,
        st.op,
        st.k,
        st.n_combos,
        st.pop_min,
        st.pop_med,
        st.pop_max,
        st.tie_count,
        st.empty_count,
        st.novel_count,
        novel_pct_x10 / 10,
        novel_pct_x10 % 10,
    );
    // argmax dist
    print!("    argmax doc → ");
    for d in 0..NDOC {
        print!("d{:02}={} ", d, st.argmax_count[d]);
        if d > 0 && d % 8 == 7 && d + 1 < NDOC {
            print!("\n                 ");
        }
    }
    println!();
    // Jaccard histogram (best)
    println!("    Jaccard(best) ASCII histogram (11 buckets):");
    let max_h = *st.jac_hist_best.iter().max().unwrap_or(&1);
    let bar_w: u64 = 40;
    for bk in 0..=10 {
        let c = st.jac_hist_best[bk];
        let bar = if max_h == 0 {
            0
        } else {
            (c * bar_w) / max_h
        };
        let label = match bk {
            0 => "[0.00, 0.10)",
            1 => "[0.10, 0.20)",
            2 => "[0.20, 0.30)",
            3 => "[0.30, 0.40)",
            4 => "[0.40, 0.50)",
            5 => "[0.50, 0.60)",
            6 => "[0.60, 0.70)",
            7 => "[0.70, 0.80)",
            8 => "[0.80, 0.90)",
            9 => "[0.90, 1.00)",
            _ => "[1.00, 1.00]",
        };
        let bar_str: String = std::iter::repeat('#').take(bar as usize).collect();
        println!("      {} {:>6} {}", label, c, bar_str);
    }
    // pair-wise hist (簡略)
    let total_pairs: u64 = st.jac_hist_pairs.iter().sum();
    println!(
        "    Jaccard(per-pair) totals (sum={}): [0,.1)={} [.1,.2)={} [.2,.3)={} [.3,.4)={} [.4,.5)={} [.5,1]={}",
        total_pairs,
        st.jac_hist_pairs[0],
        st.jac_hist_pairs[1],
        st.jac_hist_pairs[2],
        st.jac_hist_pairs[3],
        st.jac_hist_pairs[4],
        st.jac_hist_pairs[5..].iter().sum::<u64>(),
    );
}

// ── corpus loaders (E175c と同一) ──────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t);
        s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) {
                    s.push_str(&t);
                    s.push('\n');
                }
            }
        }
    }
    s
}
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}

// ── 主処理 ─────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    println!(
        "\n========== [{}] NDOC={}, V={}, chars={} ==========",
        label,
        NDOC,
        V,
        chars.len()
    );
    let docs = build_docs(&chars);
    for i in 0..NDOC {
        println!("  doc[{}] popcount = {}", i, pop(&docs[i]));
    }

    println!(
        "  -- compute b_AND_g (R={}, T_MAX={}) --",
        N_RESTARTS, T_MAX
    );
    let t0 = std::time::Instant::now();
    let b_and_full = compute_b_and(&docs, 0x9d65 ^ (label.len() as u64));
    let dt = t0.elapsed().as_millis();
    println!("  done in {} ms", dt);
    for g in 0..NDOC {
        let scores = score_a_dot_b(&docs, &b_and_full[g]);
        let (am, _tie, mx) = argmax_with_tie(&scores);
        println!(
            "    b_AND_g_full[{}] popcount={} | argmax=d{} (max={}) {}",
            g,
            pop(&b_and_full[g]),
            am,
            mx,
            if am == g { "✓" } else { "✗" }
        );
    }
    println!("  -- greedy reduce to ≤{} bits (E176d 式) --", K_REDUCE);
    let t1 = std::time::Instant::now();
    let b_and = reduce_all(&docs, &b_and_full, K_REDUCE);
    println!("  reduce done in {} ms", t1.elapsed().as_millis());
    for g in 0..NDOC {
        let scores = score_a_dot_b(&docs, &b_and[g]);
        let (am, tie, mx) = argmax_with_tie(&scores);
        println!(
            "    b_AND_g[{}] popcount={} | argmax=d{} (max={}, tie={}) {}",
            g,
            pop(&b_and[g]),
            am,
            mx,
            tie,
            if am == g { "✓" } else { "✗" }
        );
    }

    let k_max = NDOC.min(K_MAX_CAP);
    let ops: [(&'static str, fn(&[&Bitmap]) -> Bitmap); 4] = [
        ("OR", patch_or),
        ("AND", patch_and),
        ("XOR", patch_xor),
        ("DIFF", patch_diff),
    ];

    for k in 2..=k_max {
        let combos = combinations(NDOC, k);
        println!(
            "\n  ── patchwork k={} (combinations C({},{}) = {}) ──",
            k,
            NDOC,
            k,
            combos.len()
        );
        for (op_name, op_fn) in ops.iter() {
            let st = compute_op_stats(op_name, k, &combos, &b_and, &docs, *op_fn);
            print_stats_int(label, &st);
        }
    }
}

fn main() {
    println!("=== E184 START patchwork operators & novelty ===");
    println!(
        "[config] NDOC={}, V={}, N_GRAM={}, R={}, T_MAX={}, K_MAX_CAP={}",
        NDOC, V, N_GRAM, N_RESTARTS, T_MAX, K_MAX_CAP
    );

    let sel = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "all".to_string());
    println!("[corpus selector] BITRAG_CORPUS = {}", sel);

    if sel == "law" || sel == "all" {
        run_corpus("law", &load_law());
    }
    if sel == "rust" || sel == "all" {
        run_corpus("rust", &load_rust());
    }
    if sel == "mixture" || sel == "all" {
        run_corpus("mixture", &load_mixture());
    }

    println!("\n=== E184 END ===");
}
