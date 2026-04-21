// E160-GitHubMixture: 16層膜 × 4段ルーティングツリー / 法律6 + Rust5 混合
//
// NSEG=16, K=7 (対蹠除外 dyadic), N=4-gram
// 混合コーパスで 16 膜がドメイン境界をどう配置するかを確認。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 16;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 7;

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

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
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

fn build_offset_tree(chars: &[char], nseg: usize, offset: usize) -> OffsetTree {
    let n = chars.len();
    let seg_w = n / nseg;
    let mut starts = Vec::with_capacity(nseg);
    let mut ends   = Vec::with_capacity(nseg);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(nseg);
    for i in 0..nseg {
        let s = (offset + i * seg_w) % n;
        let elen = if i == nseg - 1 { n - i * seg_w } else { seg_w };
        let e = s + elen;
        starts.push(s); ends.push(e);
        segs.push(build_bitmap_wrap(chars, s, e));
    }
    let tree_nodes = 2 * nseg - 1;
    let mut or_tree:  Vec<Bitmap> = vec![[0u64; WORDS]; tree_nodes];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; tree_nodes];
    for i in 0..nseg { or_tree[nseg - 1 + i] = segs[i]; and_tree[nseg - 1 + i] = segs[i]; }
    for i in (0..nseg - 1).rev() {
        or_tree[i]  = bor(&or_tree[2*i+1],  &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    OffsetTree { seg_starts: starts, seg_ends: ends, or_tree, and_tree }
}

fn route_greedy(tree: &[Bitmap], q: &Bitmap, nseg: usize) -> usize {
    let tree_nodes = 2 * nseg - 1;
    let mut node = 0;
    while 2 * node + 1 < tree_nodes {
        let l = 2 * node + 1; let r = 2 * node + 2;
        node = if pop_bm(&band(&tree[l], q)) >= pop_bm(&band(&tree[r], q)) { l } else { r };
    }
    node - (nseg - 1)
}

fn best_leaf_and(tree: &[Bitmap], q: &Bitmap, nseg: usize) -> usize {
    (0..nseg).max_by_key(|&i| pop_bm(&band(&tree[nseg - 1 + i], q))).unwrap_or(0)
}

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w >> 7, seg_w >> 6, seg_w >> 5, seg_w >> 4, seg_w >> 3, seg_w >> 2]
}

const OFF_LABELS: [&str; K_OFFSETS] = [
    "0", "sw/2^7", "sw/2^6", "sw/2^5", "sw/2^4", "sw/2^3", "sw/2^2",
];

fn read_repo(repo: &str) -> String {
    let dir = format!("/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus/{}", repo);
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

fn dom_label(pos: usize, law_end: usize) -> &'static str {
    if pos < law_end { "法律" } else { "Rust" }
}

fn main() {
    println!("=== E160-GitHubMixture-OUT-START 16層膜 × 4段 / 法律+Rust 混合 ===\n");

    let corpus_dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let laws: Vec<(&str, &str)> = vec![
        ("憲法", "kenpo"), ("民法", "minpo"), ("商法", "shoho"),
        ("刑法", "keiho"), ("民訴", "minso"), ("刑訴", "keiso"),
    ];
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];

    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (name, id) in &laws {
        let t = fs::read_to_string(format!("{}/{}.txt", corpus_dir, id))
            .unwrap_or_else(|e| panic!("{}", e));
        println!("  法律 {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let law_end = corpus.chars().count();
    for r in &repos {
        let t = read_repo(r);
        println!("  Rust  {:<6} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total = {} (法律=0..{}, Rust={}..{})", n, law_end, law_end, n);
    println!("  seg_w = {} (16膜), K = {} (対蹠除外)\n", seg_w, K_OFFSETS);

    // ── leaf ドメイン分類 (k=0) ──
    println!("─── leaf ドメイン分類 (k=0) ───");
    let otrees: Vec<OffsetTree> = offsets.iter()
        .map(|&off| build_offset_tree(&chars, NSEG, off))
        .collect();
    let tree0 = &otrees[0];
    for i in 0..NSEG {
        let s = tree0.seg_starts[i];
        let e = tree0.seg_ends[i];
        let mid = (s + e.min(n)) / 2;
        let dom = dom_label(mid, law_end);
        let pop = pop_bm(&tree0.or_tree[NSEG - 1 + i]);
        println!("  leaf{:>2}: {:>7}..{:>7}  dom={} pop={}", i, s, e, dom, pop);
    }
    println!();

    // ── クエリ (2 per leaf = 32件) ──
    let mut queries: Vec<(usize, usize, String, &str)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..2 {
            let center = (2 * i + 1) * n / (2 * NSEG);
            let off = j * 21;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s + 40).min(n);
            if e > s + N {
                let mid = (s + e) / 2;
                let dom = dom_label(mid, law_end);
                queries.push((i, mid, chars[s..e].iter().collect(), dom));
            }
        }
    }
    println!("─── クエリ ({} 件) ───", queries.len());
    for (seg0, src_pos, q, dom) in &queries {
        let preview: String = q.chars().take(26).collect::<String>().replace('\n', " ");
        println!("  src_pos={:>7} dom={} (k=0 t{:>2}) 「{}」", src_pos, dom, seg0 + 1, preview);
    }
    println!();

    // ── 評価 ──
    let mut per_off_or  = vec![0u32; K_OFFSETS];
    let mut per_off_and = vec![0u32; K_OFFSETS];
    let mut or_hit_dist  = vec![0u32; K_OFFSETS + 1];
    let mut and_hit_dist = vec![0u32; K_OFFSETS + 1];
    let mut or_maj = 0u32; let mut and_maj = 0u32;
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1;

    println!("─── 評価 ───");
    print!("  src_pos  dom |");
    for k in 0..K_OFFSETS { print!(" k{}", k); }
    println!(" | OR AND | maj");

    for (_seg0, src_pos, q, dom) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let mut or_h = 0u32; let mut and_h = 0u32;
        let mut row = String::new();
        for (k, ot) in otrees.iter().enumerate() {
            let pr_or  = route_greedy(&ot.or_tree,  &qbm, NSEG);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm, NSEG);
            let hit_or  = hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n);
            let hit_and = hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n);
            if hit_or  { or_h  += 1; per_off_or[k]  += 1; }
            if hit_and { and_h += 1; per_off_and[k] += 1; }
            row.push(if hit_or {'✓'} else {'✗'});
            row.push(' ');
        }
        or_hit_dist[or_h as usize]   += 1;
        and_hit_dist[and_h as usize] += 1;
        if or_h  as usize >= majority { or_maj  += 1; }
        if and_h as usize >= majority { and_maj += 1; }
        println!("  {:>7} {} | {} | {:>2}/{} {:>2}/{} | {} {}",
            src_pos, dom, row, or_h, K_OFFSETS, and_h, K_OFFSETS,
            if or_h  as usize >= majority {"✓"} else {"✗"},
            if and_h as usize >= majority {"✓"} else {"✗"});
    }

    println!("\n─── per-offset 一致率 ───");
    for k in 0..K_OFFSETS {
        println!("  k={} {:>8} | OR {:>3}/{:<3} AND {:>3}/{:<3}",
            k, OFF_LABELS[k], per_off_or[k], total, per_off_and[k], total);
    }
    let or_avg  = per_off_or.iter().sum::<u32>()  as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let and_avg = per_off_and.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    println!("  平均 OR={:.1}% AND={:.1}%\n", or_avg, and_avg);

    let or_pct  = 100.0 * or_maj  as f64 / total as f64;
    let and_pct = 100.0 * and_maj as f64 / total as f64;
    println!("─── 多数決 (≧{}/{}) ───", majority, K_OFFSETS);
    println!("  OR  : {}/{} = {:.1}%", or_maj,  total, or_pct);
    println!("  AND : {}/{} = {:.1}%", and_maj, total, and_pct);

    println!("\n─── 比較: E155 (NSEG=8) vs E160 (NSEG=16) ───");
    println!("  E155 NSEG=8  seg=100.0%  dom=100.0%  (K=7)");
    println!("  E160 NSEG=16 OR={:>5.1}%  AND={:>5.1}%  (K=7, 16層膜)", or_pct, and_pct);

    // ── ドメイン境界の膜 ──
    println!("\n─── 法律/Rust ドメイン境界付近の膜 ───");
    for i in 0..NSEG {
        let s = tree0.seg_starts[i];
        let e = tree0.seg_ends[i].min(n);
        let mid = (s + e) / 2;
        let next_mid = if i + 1 < NSEG {
            let ns = tree0.seg_starts[(i + 1) % NSEG];
            let ne = tree0.seg_ends[(i + 1) % NSEG].min(n);
            (ns + ne) / 2
        } else { n };
        if (mid < law_end && next_mid >= law_end) || (mid >= law_end && s < law_end) {
            println!("  ★ leaf{:>2} ({}..{}) ドメイン境界をまたぐ膜", i, s, e);
        }
    }

    println!("\n=== E160-GitHubMixture-OUT-END ===");
}
