// E159-GitHubMixture: 環状木 (cyclic tree) 内部層の窓幅 w スイープ
// 法律6 + Rust5 を環状連結。w∈{2,3,4} で OR/AND-route 一致率を比較する。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;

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

struct CyclicTree {
    seg_starts: Vec<usize>,
    seg_ends:   Vec<usize>,
    leaves:     Vec<Bitmap>,
    inner_or:   Vec<Bitmap>,
    inner_and:  Vec<Bitmap>,
    w:          usize,
}

fn build_cyclic_tree(chars: &[char], w: usize) -> CyclicTree {
    let n = chars.len();
    let seg_w = n / NSEG;
    let mut starts = Vec::with_capacity(NSEG);
    let mut ends   = Vec::with_capacity(NSEG);
    let mut leaves: Vec<Bitmap> = Vec::with_capacity(NSEG);
    for i in 0..NSEG {
        let s = i * seg_w;
        let e_len = if i == NSEG - 1 { n - i * seg_w } else { seg_w };
        let e = s + e_len;
        starts.push(s); ends.push(e);
        leaves.push(build_bitmap_wrap(chars, s, e));
    }
    let mut inner_or:  Vec<Bitmap> = Vec::with_capacity(NSEG);
    let mut inner_and: Vec<Bitmap> = Vec::with_capacity(NSEG);
    for i in 0..NSEG {
        let mut o = leaves[i];
        let mut a = leaves[i];
        for k in 1..w {
            let j = (i + k) % NSEG;
            o = bor(&o, &leaves[j]);
            a = band(&a, &leaves[j]);
        }
        inner_or.push(o);
        inner_and.push(a);
    }
    CyclicTree { seg_starts: starts, seg_ends: ends, leaves, inner_or, inner_and, w }
}

fn route_cyclic_w(tree: &CyclicTree, q: &Bitmap, inner: &[Bitmap]) -> usize {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&inner[i], q));
        if s > best.1 { best = (i, s); }
    }
    let (i, _) = best;
    let mut best_leaf = i;
    let mut best_pop = pop_bm(&band(&tree.leaves[i], q));
    for k in 1..tree.w {
        let j = (i + k) % NSEG;
        let p = pop_bm(&band(&tree.leaves[j], q));
        if p > best_pop { best_pop = p; best_leaf = j; }
    }
    best_leaf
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

fn read_repo(repo: &str) -> String {
    let dir = format!("../experiment-36/github_corpus/{}", repo);
    let mut s = String::new();
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|_| panic!("read_dir {}", dir))
        .filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
        }
    }
    s
}

struct SweepRow {
    w: usize,
    or_hit: u32,
    and_hit: u32,
    total: u32,
    avg_or_pop: f64,
    avg_and_pop: f64,
    avg_and_or_ratio: f64,
}

fn run_sweep(chars: &[char], queries: &[(usize, usize, String)], w: usize) -> SweepRow {
    let n = chars.len();
    let tree = build_cyclic_tree(chars, w);
    let total = queries.len() as u32;
    let mut or_hit = 0u32;
    let mut and_hit = 0u32;
    let (mut sum_or, mut sum_and, mut sum_ratio) = (0u64, 0u64, 0.0f64);
    for i in 0..NSEG {
        let po = pop_bm(&tree.inner_or[i]) as u64;
        let pa = pop_bm(&tree.inner_and[i]) as u64;
        sum_or += po; sum_and += pa;
        if po > 0 { sum_ratio += pa as f64 / po as f64; }
    }
    for (_g, src_pos, q) in queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let pr_or  = route_cyclic_w(&tree, &qbm, &tree.inner_or);
        let pr_and = route_cyclic_w(&tree, &qbm, &tree.inner_and);
        if hit_wrap(*src_pos, tree.seg_starts[pr_or],  tree.seg_ends[pr_or],  n) { or_hit  += 1; }
        if hit_wrap(*src_pos, tree.seg_starts[pr_and], tree.seg_ends[pr_and], n) { and_hit += 1; }
    }
    SweepRow {
        w, or_hit, and_hit, total,
        avg_or_pop: sum_or as f64 / NSEG as f64,
        avg_and_pop: sum_and as f64 / NSEG as f64,
        avg_and_or_ratio: 100.0 * sum_ratio / NSEG as f64,
    }
}

fn print_per_query(chars: &[char], queries: &[(usize, usize, String)], w: usize) {
    let n = chars.len();
    let tree = build_cyclic_tree(chars, w);
    println!("─── 詳細 (w={}) ───", w);
    println!("  src_pos  | gold | OR_pred OR_hit | AND_pred AND_hit");
    println!("  {}", "─".repeat(66));
    for (gold0, src_pos, q) in queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let pr_or  = route_cyclic_w(&tree, &qbm, &tree.inner_or);
        let pr_and = route_cyclic_w(&tree, &qbm, &tree.inner_and);
        let h_or  = hit_wrap(*src_pos, tree.seg_starts[pr_or],  tree.seg_ends[pr_or],  n);
        let h_and = hit_wrap(*src_pos, tree.seg_starts[pr_and], tree.seg_ends[pr_and], n);
        println!("  {:>7}  |  t{}  |   t{}    {}     |   t{}     {}",
            src_pos, gold0 + 1,
            pr_or + 1,  if h_or  {"✓"} else {"✗"},
            pr_and + 1, if h_and {"✓"} else {"✗"});
    }
    println!();
}

fn main() {
    println!("=== E159-GitHubMixture-OUT-START 環状木 w スイープ (NSEG=8, w∈{{2,3,4}}) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];

    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (id, name) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  法律 {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let law_end = corpus.chars().count();
    for r in &repos {
        let t = read_repo(r);
        println!("  Rust {:<10} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    println!("  total = {} (法律=0..{}, Rust={}..{}), seg_w = {}, NSEG = {}\n",
        n, law_end, law_end, n, seg_w, NSEG);

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("  queries = {}\n", queries.len());

    let rows: Vec<SweepRow> = vec![2usize, 3, 4]
        .into_iter()
        .map(|w| run_sweep(&chars, &queries, w))
        .collect();

    for r in &rows { print_per_query(&chars, &queries, r.w); }

    println!("─── w スイープ サマリ (法律6 + Rust5) ───");
    println!("  w | inner_OR avg pop | inner_AND avg pop | AND/OR%(avg) | OR-route hit       | AND-route hit");
    println!("  {}", "─".repeat(96));
    for r in &rows {
        println!("  {} |   {:>13.1}  |   {:>14.1}  |   {:>9.2}  |  {:>3}/{:<3} = {:>5.1}%  |  {:>3}/{:<3} = {:>5.1}%",
            r.w, r.avg_or_pop, r.avg_and_pop, r.avg_and_or_ratio,
            r.or_hit, r.total, 100.0 * r.or_hit as f64 / r.total as f64,
            r.and_hit, r.total, 100.0 * r.and_hit as f64 / r.total as f64);
    }

    let best_and = rows.iter().max_by_key(|r| r.and_hit).unwrap();
    let best_or  = rows.iter().max_by_key(|r| r.or_hit).unwrap();
    println!("\n  best AND-route: w={} ({}/{} = {:.1}%)",
        best_and.w, best_and.and_hit, best_and.total,
        100.0 * best_and.and_hit as f64 / best_and.total as f64);
    println!("  best OR-route : w={} ({}/{} = {:.1}%)",
        best_or.w, best_or.or_hit, best_or.total,
        100.0 * best_or.or_hit as f64 / best_or.total as f64);
    println!("\n=== E159-GitHubMixture-OUT-END ===");
}
