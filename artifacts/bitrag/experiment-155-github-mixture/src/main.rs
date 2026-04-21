// E155-GitHubMixture: 対蹠除外 dyadic ensemble (K=7) / 法律6 + Rust5
//
// E154 (K=8) で末尾オフセット sw/2 (Z_K 対蹠点) が ノイズメンバーとなる
// 現象を直接検証するため、当該オフセットを除いた K=7 dyadic で再評価。
// 多数決閾値は ⌈K/2⌉+1 = 4。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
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

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w >> 7, seg_w >> 6, seg_w >> 5, seg_w >> 4, seg_w >> 3, seg_w >> 2]
}

const OFF_LABELS: [&str; K_OFFSETS] = [
    "0", "sw/2^7", "sw/2^6", "sw/2^5", "sw/2^4", "sw/2^3", "sw/2^2",
];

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

fn main() {
    println!("=== E155-GitHubMixture-OUT-START 対蹠除外 dyadic ensemble (K=7) / 法律6 + Rust5 ===\n");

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
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total = {} (法律=0..{}, Rust={}..{}), seg_w = {}, K = {} (環状, 対蹠除外)",
        n, law_end, law_end, n, seg_w, K_OFFSETS);
    println!("  dyadic offsets (K=7) = {:?}", offsets);
    println!("  除外: sw/2 = {} (Z_K 対蹠点)\n", seg_w >> 1);

    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for &off in &offsets { otrees.push(build_offset_tree_circ(&chars, NSEG, off)); }

    println!("─── 環状セグメント + 葉 domain (MIX = 法律 / Rust 跨ぎ) ───");
    print!("  off#         |");
    for i in 0..NSEG { print!(" t{:<14}", i + 1); }
    println!();
    for (k, ot) in otrees.iter().enumerate() {
        print!("  k={} ({:<6}) |", k, OFF_LABELS[k]);
        for i in 0..NSEG {
            let dom = leaf_domain(ot.seg_starts[i], ot.seg_ends[i], n, law_end);
            let wrap_mark = if ot.seg_ends[i] > n { "*" } else { " " };
            print!(" {:>6}({:<3}){}", ot.seg_starts[i], dom, wrap_mark);
        }
        println!();
    }
    println!();

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── クエリ ({} 件) ───", queries.len());
    for (gold0, src_pos, q) in &queries {
        let dom = if *src_pos < law_end { "法律" } else { "Rust" };
        let preview: String = q.chars().take(28).collect::<String>().replace('\n', " ");
        println!("  src_pos={:>7} dom={} (offset=0 では t{}) 「{}」", src_pos, dom, gold0 + 1, preview);
    }
    println!();

    println!("─── seg/dom hit (per-offset, OR-tree) ───");
    print!("  src_pos  |");
    for k in 0..K_OFFSETS { print!(" k={:<2}", k); }
    println!(" | seg dom | seg_maj dom_maj");
    println!("  {}", "─".repeat(80));

    let mut per_off_seg = vec![0u32; K_OFFSETS];
    let mut per_off_dom = vec![0u32; K_OFFSETS];
    let mut seg_hit_dist: Vec<u32> = vec![0; K_OFFSETS + 1];
    let mut dom_hit_dist: Vec<u32> = vec![0; K_OFFSETS + 1];
    let mut seg_maj = 0u32;
    let mut dom_maj = 0u32;
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1; // 4

    for (_gold0, src_pos, q) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let dom_gold = if *src_pos < law_end { "法律" } else { "Rust" };
        let mut sh = 0u32; let mut dh = 0u32;
        let mut row = String::new();
        for (k, ot) in otrees.iter().enumerate() {
            let pr = route_greedy(&ot.or_tree, &qbm);
            let hit_seg = hit_wrap(*src_pos, ot.seg_starts[pr], ot.seg_ends[pr], n);
            let pr_dom = leaf_domain(ot.seg_starts[pr], ot.seg_ends[pr], n, law_end);
            let hit_dom = pr_dom == dom_gold || pr_dom == "MIX";
            if hit_seg { sh += 1; per_off_seg[k] += 1; }
            if hit_dom { dh += 1; per_off_dom[k] += 1; }
            row.push_str(&format!("{}{} ",
                if hit_seg {"S"} else {"s"},
                if hit_dom {"D"} else {"d"}));
        }
        seg_hit_dist[sh as usize] += 1;
        dom_hit_dist[dh as usize] += 1;
        if sh as usize >= majority { seg_maj += 1; }
        if dh as usize >= majority { dom_maj += 1; }
        print!("  {:>7}  | {} | seg={}/{} dom={}/{} | ", src_pos, row, sh, K_OFFSETS, dh, K_OFFSETS);
        println!("{} {}",
            if sh as usize >= majority {"✓"} else {"✗"},
            if dh as usize >= majority {"✓"} else {"✗"});
    }
    println!();

    println!("─── per-offset 一致率 (OR, MIX leaf は dom で甘い扱い, 対蹠除外) ───");
    println!("  {:<6} {:<10} | {:>10} {:>10}", "k", "scale", "seg", "dom");
    for k in 0..K_OFFSETS {
        println!("  k={:<3} {:<10} | {:>4}/{:<4} {:>4}/{:<4}",
            k, OFF_LABELS[k], per_off_seg[k], total, per_off_dom[k], total);
    }
    let s_avg = per_off_seg.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let d_avg = per_off_dom.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    println!("  平均 seg={:.1}% dom={:.1}%\n", s_avg, d_avg);

    println!("─── ensemble: hit 数分布 ───");
    println!("  hits | seg  dom");
    for h in 0..=K_OFFSETS {
        println!("  {:>4} | {:>3}  {:>3}", h, seg_hit_dist[h], dom_hit_dist[h]);
    }
    println!("\n─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    println!("  seg : {}/{} = {:.1}%", seg_maj, total, 100.0 * seg_maj as f64 / total as f64);
    println!("  dom : {}/{} = {:.1}%", dom_maj, total, 100.0 * dom_maj as f64 / total as f64);

    let s_pct = 100.0 * seg_maj as f64 / total as f64;
    let d_pct = 100.0 * dom_maj as f64 / total as f64;
    println!("\n─── 比較: E152 線形 / E153 dyadic / E154 環状dy / E155 対蹠除外 (多数決) ───");
    println!("  E152 線形       seg=100.0%  dom=100.0%  (K=8)");
    println!("  E153 dyadic     seg=100.0%  dom=100.0%  (K=8)");
    println!("  E154 環状dy     seg=100.0%  dom=100.0%  (K=8)");
    println!("  E155 対蹠除外   seg={:>5.1}%  dom={:>5.1}%  (K=7, sw/2 を除外)", s_pct, d_pct);

    println!("\n=== E155-GitHubMixture-OUT-END ===");
}
