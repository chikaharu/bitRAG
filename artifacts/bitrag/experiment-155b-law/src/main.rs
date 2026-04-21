// E155'-法律: 非対蹠 dyadic ensemble (sw/2 を sw/3 / 2sw/5 に置換)
//
// 同一バイナリで以下 4 構成を同時に評価し 5 段比較する:
//   - E154        : K=8 dyadic {0, sw/2^7..sw/2^2, sw/2}             (環状)
//   - E155 (除外) : K=7 dyadic {0, sw/2^7..sw/2^2}                   (対蹠除外)
//   - E155'-A     : K=8 dyadic {0, sw/2^7..sw/2^2, sw/3}             (非対蹠 sw/3)
//   - E155'-B     : K=8 dyadic {0, sw/2^7..sw/2^2, 2sw/5}            (非対蹠 2sw/5)
//
// 目的: 「対蹠点だけが悪い」のか「最大 step 自体が悪い」のかを切り分ける。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] & b[i]; } r
}
#[inline] fn bor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] | b[i]; } r
}

fn build_bitmap(text_chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if text_chars.len() < N { return b; }
    for i in 0..=text_chars.len() - N { set_bit(&mut b, nhm_u16(&text_chars[i..i + N])); }
    b
}

fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n {
        build_bitmap(&chars[start..end])
    } else {
        let mut combined: Vec<char> = Vec::with_capacity(end - start);
        combined.extend_from_slice(&chars[start..n]);
        combined.extend_from_slice(&chars[0..end - n]);
        build_bitmap(&combined)
    }
}

fn hit_wrap(src_pos: usize, start: usize, end: usize, n: usize) -> bool {
    if end <= n { src_pos >= start && src_pos < end }
    else { src_pos >= start || src_pos < end - n }
}

struct OffsetTree {
    seg_starts: Vec<usize>,
    seg_ends:   Vec<usize>,
    or_tree:    Vec<Bitmap>,
    and_tree:   Vec<Bitmap>,
}

fn build_offset_tree_circ(chars: &[char], k: usize, offset: usize) -> OffsetTree {
    let n = chars.len();
    let seg_w = n / k;
    let mut starts = Vec::with_capacity(k);
    let mut ends = Vec::with_capacity(k);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(k);
    for i in 0..k {
        let raw_s = offset + i * seg_w;
        let s = raw_s % n;
        let e_len = if i == k - 1 { n - i * seg_w } else { seg_w };
        let e = s + e_len;
        starts.push(s); ends.push(e);
        segs.push(build_bitmap_wrap(chars, s, e));
    }
    let mut or_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..k { or_tree[k - 1 + i] = segs[i]; and_tree[k - 1 + i] = segs[i]; }
    for i in (0..k - 1).rev() {
        or_tree[i] = bor(&or_tree[2*i+1], &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    OffsetTree { seg_starts: starts, seg_ends: ends, or_tree, and_tree }
}

fn route_greedy(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1; let r = 2 * node + 2;
        let sl = pop_bm(&band(&tree[l], q));
        let sr = pop_bm(&band(&tree[r], q));
        node = if sl >= sr { l } else { r };
    }
    node - (NSEG - 1)
}

fn best_leaf_and(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&tree[NSEG - 1 + i], q));
        if s > best.1 { best = (i, s); }
    }
    best.0
}

fn extract_queries(chars: &[char], k: usize, k_per_seg: usize, qlen: usize) -> Vec<(usize, usize, String)> {
    let n = chars.len();
    let mut out = Vec::new();
    for i in 0..k {
        let center = (2 * i + 1) * n / (2 * k);
        for j in 0..k_per_seg {
            let off = j * (qlen / k_per_seg + 1);
            let s = center.saturating_sub(qlen / 2).saturating_add(off);
            let s = s.min(n.saturating_sub(qlen));
            let e = (s + qlen).min(n);
            if e > s + N {
                let q: String = chars[s..e].iter().collect();
                let mid = (s + e) / 2;
                out.push((i, mid, q));
            }
        }
    }
    out
}

// 標準 dyadic offsets {0, sw/2^(K-1), sw/2^(K-2), ..., sw/2^1}
fn dyadic_offsets_full(seg_w: usize, k: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(k);
    v.push(0);
    for d in 1..k { v.push(seg_w >> (k - d)); }
    v
}

// 末尾 sw/2 を tail に置換
fn dyadic_offsets_with_tail(seg_w: usize, k: usize, tail: usize) -> Vec<usize> {
    let mut v = dyadic_offsets_full(seg_w, k);
    *v.last_mut().unwrap() = tail;
    v
}

// E155 (除外): K=8 から末尾 sw/2 を捨てた K=7 構成
fn dyadic_offsets_excluded(seg_w: usize, k: usize) -> Vec<usize> {
    let v = dyadic_offsets_full(seg_w, k);
    v[..k - 1].to_vec()
}

struct EvalResult {
    or_maj_pct:  f64,
    and_maj_pct: f64,
    or_avg_pct:  f64,
    and_avg_pct: f64,
    per_off_or:  Vec<u32>,
    per_off_and: Vec<u32>,
    or_hit_dist:  Vec<u32>,
    and_hit_dist: Vec<u32>,
}

fn evaluate(label: &str, chars: &[char], offsets: &[usize], queries: &[(usize, usize, String)], verbose: bool) -> EvalResult {
    let n = chars.len();
    let k_off = offsets.len();
    let majority = k_off / 2 + 1;

    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(k_off);
    for &off in offsets { otrees.push(build_offset_tree_circ(chars, NSEG, off)); }

    let mut per_off_or  = vec![0u32; k_off];
    let mut per_off_and = vec![0u32; k_off];
    let mut or_hit_dist:  Vec<u32> = vec![0; k_off + 1];
    let mut and_hit_dist: Vec<u32> = vec![0; k_off + 1];
    let mut or_maj  = 0u32;
    let mut and_maj = 0u32;
    let total = queries.len() as u32;

    if verbose {
        println!("─── 評価 [{}] (K_off={}, majority≧{}) ───", label, k_off, majority);
        print!("  src_pos  |");
        for k in 0..k_off { print!(" k={:<2}", k); }
        println!(" | OR/K  AND/K | OR_maj AND_maj");
    }

    for (_g0, src_pos, q) in queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let mut or_h = 0u32; let mut and_h = 0u32;
        let mut row_or = String::new();
        let mut row_and = String::new();
        for (k, ot) in otrees.iter().enumerate() {
            let pr_or  = route_greedy(&ot.or_tree, &qbm);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm);
            let hit_or  = hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n);
            let hit_and = hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n);
            if hit_or  { or_h  += 1; per_off_or[k]  += 1; }
            if hit_and { and_h += 1; per_off_and[k] += 1; }
            row_or.push_str(if hit_or {"✓ "} else {"✗ "});
            row_and.push_str(if hit_and {"✓ "} else {"✗ "});
        }
        or_hit_dist[or_h as usize]   += 1;
        and_hit_dist[and_h as usize] += 1;
        if or_h  as usize >= majority { or_maj  += 1; }
        if and_h as usize >= majority { and_maj += 1; }
        if verbose {
            print!("  {:>7}  | {} | OR={}/{} AND={}/{} | ", src_pos, row_or, or_h, k_off, and_h, k_off);
            println!("{} {}",
                if or_h as usize >= majority {"✓"} else {"✗"},
                if and_h as usize >= majority {"✓"} else {"✗"});
        }
    }
    if verbose { println!(); }

    let or_avg  = per_off_or.iter().sum::<u32>()  as f64 / (k_off as f64 * total as f64) * 100.0;
    let and_avg = per_off_and.iter().sum::<u32>() as f64 / (k_off as f64 * total as f64) * 100.0;
    EvalResult {
        or_maj_pct:  100.0 * or_maj  as f64 / total as f64,
        and_maj_pct: 100.0 * and_maj as f64 / total as f64,
        or_avg_pct:  or_avg,
        and_avg_pct: and_avg,
        per_off_or, per_off_and, or_hit_dist, and_hit_dist,
    }
}

fn print_per_off(label: &str, offsets: &[usize], r: &EvalResult, total: u32) {
    println!("─── per-offset 一致率 [{}] ───", label);
    println!("  k     offset   |        OR        AND");
    for (k, &o) in offsets.iter().enumerate() {
        println!("  k={:<3} {:<8} | {:>4}/{:<4} {:>4}/{:<4}",
            k, o, r.per_off_or[k], total, r.per_off_and[k], total);
    }
    println!("  平均一致率 OR={:.1}%  AND={:.1}%", r.or_avg_pct, r.and_avg_pct);
    println!("  hit分布: OR={:?}  AND={:?}\n", r.or_hit_dist, r.and_hit_dist);
}

fn main() {
    println!("=== E155'-法律-OUT-START 非対蹠 dyadic ensemble (sw/3, 2sw/5 で末尾置換) ===\n");

    let laws: Vec<&str> = vec!["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let names: Vec<&str> = vec!["憲法", "民法", "商法", "刑法", "民訴", "刑訴"];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (id, name) in laws.iter().zip(names.iter()) {
        let path = format!("../experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;

    // 4 構成のオフセット集合
    let off_e154 = dyadic_offsets_full(seg_w, NSEG);                 // sw/2 末尾 (K=8)
    let off_e155 = dyadic_offsets_excluded(seg_w, NSEG);             // 除外 (K=7)
    let off_a    = dyadic_offsets_with_tail(seg_w, NSEG, seg_w / 3); // sw/3 末尾 (K=8)
    let off_b    = dyadic_offsets_with_tail(seg_w, NSEG, 2 * seg_w / 5); // 2sw/5 末尾 (K=8)

    println!("  total = {}, seg_w = {}", n, seg_w);
    println!("  E154    sw/2 末尾   K=8: {:?}", off_e154);
    println!("  E155    除外        K=7: {:?}", off_e155);
    println!("  E155'-A sw/3 末尾   K=8: {:?}", off_a);
    println!("  E155'-B 2sw/5 末尾  K=8: {:?}", off_b);
    println!();

    // 末尾オフセットの "対蹠距離" (Z_K=8 での leaf shift 表現): seg_w/2 が対蹠点
    let antipode = seg_w / 2;
    let dist = |o: usize| -> f64 {
        let d = (o as i64 - antipode as i64).abs() as f64 / seg_w as f64;
        d
    };
    println!("─── 末尾オフセットの対蹠距離 (|tail - sw/2| / sw) ───");
    println!("  E154    sw/2  : 0.000 (= 対蹠)");
    println!("  E155'-A sw/3  : {:.3}", dist(seg_w / 3));
    println!("  E155'-B 2sw/5 : {:.3}", dist(2 * seg_w / 5));
    println!();

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── 動的抽出クエリ ({} 件) ───", queries.len());
    for (gold0, src_pos, q) in &queries {
        let preview: String = q.chars().take(28).collect();
        println!("  src_pos={:>7} (offset=0 では t{}) 「{}…」", src_pos, gold0 + 1, preview);
    }
    println!();

    let total = queries.len() as u32;

    // 4 構成を順次評価 (verbose は 2 変種のみ表示しログ膨張を防ぐ)
    let r_e154 = evaluate("E154 sw/2",     &chars, &off_e154, &queries, false);
    let r_e155 = evaluate("E155 除外",     &chars, &off_e155, &queries, false);
    let r_a    = evaluate("E155'-A sw/3",  &chars, &off_a,    &queries, true);
    let r_b    = evaluate("E155'-B 2sw/5", &chars, &off_b,    &queries, true);

    print_per_off("E154 sw/2",     &off_e154, &r_e154, total);
    print_per_off("E155 除外 (K=7)",&off_e155, &r_e155, total);
    print_per_off("E155'-A sw/3",  &off_a,    &r_a,    total);
    print_per_off("E155'-B 2sw/5", &off_b,    &r_b,    total);

    println!("─── 5 段比較 (多数決一致率) ───");
    println!("  構成              | K |        OR |       AND | 末尾オフセット");
    println!("  ------------------+---+-----------+-----------+----------------");
    println!("  E153 線形 dyadic  | 8 |     87.5% |     93.8% | sw/2 (参考)");
    println!("  E154 環状 sw/2    | {} | {:>8.1}% | {:>8.1}% | sw/2 = {}",
        off_e154.len(), r_e154.or_maj_pct, r_e154.and_maj_pct, seg_w / 2);
    println!("  E155 除外         | {} | {:>8.1}% | {:>8.1}% | (除外)",
        off_e155.len(), r_e155.or_maj_pct, r_e155.and_maj_pct);
    println!("  E155'-A sw/3      | {} | {:>8.1}% | {:>8.1}% | sw/3 = {}",
        off_a.len(), r_a.or_maj_pct, r_a.and_maj_pct, seg_w / 3);
    println!("  E155'-B 2sw/5     | {} | {:>8.1}% | {:>8.1}% | 2sw/5 = {}",
        off_b.len(), r_b.or_maj_pct, r_b.and_maj_pct, 2 * seg_w / 5);

    println!("\n─── 解釈 ───");
    println!("  対蹠点 sw/2 を非対蹠 sw/3 / 2sw/5 に置換した変種が");
    println!("  E155 除外 と同等以上なら → 「最大 step そのもの」が悪いのではなく");
    println!("                              「対蹠点」固有のノイズが原因 (除去仮説 OK)");
    println!("  E155 除外 より低いなら   → 「step を小さくする」効果も寄与している");

    println!("\n=== E155'-法律-OUT-END ===");
}
