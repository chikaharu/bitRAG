// E155'-GitHubMixture: 非対蹠 dyadic ensemble / 法律6 + Rust5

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
    if end <= n { build_bitmap(&chars[start..end]) }
    else {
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
    for i in 0..k { or_tree[k - 1 + i] = segs[i]; }
    for i in (0..k - 1).rev() {
        or_tree[i] = bor(&or_tree[2*i+1], &or_tree[2*i+2]);
    }
    OffsetTree { seg_starts: starts, seg_ends: ends, or_tree }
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

fn dyadic_offsets_full(seg_w: usize, k: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(k);
    v.push(0);
    for d in 1..k { v.push(seg_w >> (k - d)); }
    v
}
fn dyadic_offsets_with_tail(seg_w: usize, k: usize, tail: usize) -> Vec<usize> {
    let mut v = dyadic_offsets_full(seg_w, k);
    *v.last_mut().unwrap() = tail;
    v
}
fn dyadic_offsets_excluded(seg_w: usize, k: usize) -> Vec<usize> {
    let v = dyadic_offsets_full(seg_w, k);
    v[..k - 1].to_vec()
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

fn leaf_domain(start: usize, end: usize, n: usize, law_end: usize) -> &'static str {
    let probes: [usize; 3] = [start, ((start + end) / 2) % n, (end - 1) % n];
    let mut law_cnt = 0;
    let mut rust_cnt = 0;
    for &p in &probes {
        if p < law_end { law_cnt += 1; } else { rust_cnt += 1; }
    }
    if law_cnt > rust_cnt { "法律" } else if rust_cnt > law_cnt { "Rust" } else { "MIX" }
}

struct EvalResult {
    seg_maj_pct: f64,
    dom_maj_pct: f64,
    seg_avg_pct: f64,
    dom_avg_pct: f64,
}

fn evaluate(label: &str, chars: &[char], offsets: &[usize], queries: &[(usize, usize, String)], law_end: usize, verbose: bool) -> EvalResult {
    let n = chars.len();
    let k_off = offsets.len();
    let majority = k_off / 2 + 1;
    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(k_off);
    for &off in offsets { otrees.push(build_offset_tree_circ(chars, NSEG, off)); }

    let mut per_off_seg = vec![0u32; k_off];
    let mut per_off_dom = vec![0u32; k_off];
    let mut seg_maj = 0u32;
    let mut dom_maj = 0u32;
    let total = queries.len() as u32;

    if verbose {
        println!("─── 評価 [{}] (K_off={}, majority≧{}) ───", label, k_off, majority);
    }

    for (_g0, src_pos, q) in queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let dom_gold = if *src_pos < law_end { "法律" } else { "Rust" };
        let mut sh = 0u32; let mut dh = 0u32;
        for (k, ot) in otrees.iter().enumerate() {
            let pr = route_greedy(&ot.or_tree, &qbm);
            let hit_seg = hit_wrap(*src_pos, ot.seg_starts[pr], ot.seg_ends[pr], n);
            let pr_dom = leaf_domain(ot.seg_starts[pr], ot.seg_ends[pr], n, law_end);
            let hit_dom = pr_dom == dom_gold || pr_dom == "MIX";
            if hit_seg { sh += 1; per_off_seg[k] += 1; }
            if hit_dom { dh += 1; per_off_dom[k] += 1; }
        }
        if sh as usize >= majority { seg_maj += 1; }
        if dh as usize >= majority { dom_maj += 1; }
    }
    let s_avg = per_off_seg.iter().sum::<u32>() as f64 / (k_off as f64 * total as f64) * 100.0;
    let d_avg = per_off_dom.iter().sum::<u32>() as f64 / (k_off as f64 * total as f64) * 100.0;
    EvalResult {
        seg_maj_pct: 100.0 * seg_maj as f64 / total as f64,
        dom_maj_pct: 100.0 * dom_maj as f64 / total as f64,
        seg_avg_pct: s_avg, dom_avg_pct: d_avg,
    }
}

fn main() {
    println!("=== E155'-GitHubMixture-OUT-START 非対蹠 dyadic / 法律6 + Rust5 ===\n");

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

    let off_e154 = dyadic_offsets_full(seg_w, NSEG);
    let off_e155 = dyadic_offsets_excluded(seg_w, NSEG);
    let off_a    = dyadic_offsets_with_tail(seg_w, NSEG, seg_w / 3);
    let off_b    = dyadic_offsets_with_tail(seg_w, NSEG, 2 * seg_w / 5);

    println!("  total = {} (法律=0..{}), seg_w = {}", n, law_end, seg_w);
    println!("  E154    sw/2 末尾   K=8: {:?}", off_e154);
    println!("  E155    除外        K=7: {:?}", off_e155);
    println!("  E155'-A sw/3 末尾   K=8: {:?}", off_a);
    println!("  E155'-B 2sw/5 末尾  K=8: {:?}\n", off_b);

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── クエリ ({} 件) ───\n", queries.len());

    let r_e154 = evaluate("E154 sw/2",     &chars, &off_e154, &queries, law_end, false);
    let r_e155 = evaluate("E155 除外",     &chars, &off_e155, &queries, law_end, false);
    let r_a    = evaluate("E155'-A sw/3",  &chars, &off_a,    &queries, law_end, true);
    let r_b    = evaluate("E155'-B 2sw/5", &chars, &off_b,    &queries, law_end, true);

    println!("─── 5 段比較 (多数決一致率, OR-tree) ───");
    println!("  構成              | K |       seg |       dom | 末尾オフセット");
    println!("  ------------------+---+-----------+-----------+----------------");
    println!("  E154 環状 sw/2    | {} | {:>8.1}% | {:>8.1}% | sw/2 = {}",
        off_e154.len(), r_e154.seg_maj_pct, r_e154.dom_maj_pct, seg_w / 2);
    println!("  E155 除外         | {} | {:>8.1}% | {:>8.1}% | (除外)",
        off_e155.len(), r_e155.seg_maj_pct, r_e155.dom_maj_pct);
    println!("  E155'-A sw/3      | {} | {:>8.1}% | {:>8.1}% | sw/3 = {}",
        off_a.len(), r_a.seg_maj_pct, r_a.dom_maj_pct, seg_w / 3);
    println!("  E155'-B 2sw/5     | {} | {:>8.1}% | {:>8.1}% | 2sw/5 = {}",
        off_b.len(), r_b.seg_maj_pct, r_b.dom_maj_pct, 2 * seg_w / 5);

    println!("\n  per-offset 平均: E154 seg={:.1}/dom={:.1}, E155 seg={:.1}/dom={:.1}, A seg={:.1}/dom={:.1}, B seg={:.1}/dom={:.1}",
        r_e154.seg_avg_pct, r_e154.dom_avg_pct,
        r_e155.seg_avg_pct, r_e155.dom_avg_pct,
        r_a.seg_avg_pct,    r_a.dom_avg_pct,
        r_b.seg_avg_pct,    r_b.dom_avg_pct);

    println!("\n=== E155'-GitHubMixture-OUT-END ===");
}
