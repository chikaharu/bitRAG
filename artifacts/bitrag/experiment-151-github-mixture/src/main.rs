// E151-GitHubMixture: 動的クエリ + シフト混合 / 法律6 + Rust5
// 各セグメントから抽出したクエリの「領域 (法律 vs Rust)」も評価対象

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

fn rotate_within_blocks(x: u16, block_size: u32, shift: u32) -> u16 {
    if block_size == 0 || shift == 0 { return x; }
    let nblocks = 16 / block_size;
    let mask: u32 = if block_size == 16 { 0xffff } else { (1u32 << block_size) - 1 };
    let mut out: u32 = 0;
    let s = shift % block_size;
    for i in 0..nblocks {
        let block = ((x as u32) >> (i * block_size)) & mask;
        let rotated = ((block << s) | (block >> (block_size - s))) & mask;
        out |= rotated << (i * block_size);
    }
    out as u16
}

fn mix_diffuse_u16(x: u16) -> u16 {
    let mut y = x;
    y = rotate_within_blocks(y, 16, 3);
    y = rotate_within_blocks(y,  8, 5);
    y = rotate_within_blocks(y,  4, 1);
    y = rotate_within_blocks(y,  2, 1);
    y
}

#[inline] fn nhm_mixed(s: &[char]) -> u16 { mix_diffuse_u16(nhm_u16(s)) }

#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] & b[i]; } r
}
#[inline] fn bor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] | b[i]; } r
}

fn build_bitmap_with(text: &str, hash: fn(&[char]) -> u16) -> Bitmap {
    let chars: Vec<char> = text.chars().collect();
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, hash(&chars[i..i + N])); }
    b
}

fn split_into_segments_with(text: &str, k: usize, hash: fn(&[char]) -> u16) -> (Vec<Bitmap>, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut bms = Vec::with_capacity(k);
    let mut sizes = Vec::with_capacity(k);
    for i in 0..k {
        let s = i * n / k;
        let e = ((i + 1) * n / k).min(n);
        sizes.push(e - s);
        let mut b = [0u64; WORDS];
        if e > s + N - 1 {
            for j in s..=e - N { set_bit(&mut b, hash(&chars[j..j + N])); }
        }
        bms.push(b);
    }
    (bms, sizes)
}

fn build_or_tree(segs: &[Bitmap]) -> Vec<Bitmap> {
    let mut nodes: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..NSEG { nodes[NSEG - 1 + i] = segs[i]; }
    for i in (0..NSEG - 1).rev() { nodes[i] = bor(&nodes[2*i+1], &nodes[2*i+2]); }
    nodes
}
fn build_and_tree(segs: &[Bitmap]) -> Vec<Bitmap> {
    let mut nodes: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..NSEG { nodes[NSEG - 1 + i] = segs[i]; }
    for i in (0..NSEG - 1).rev() { nodes[i] = band(&nodes[2*i+1], &nodes[2*i+2]); }
    nodes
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

fn best_leaf_and(tree: &[Bitmap], q: &Bitmap) -> (usize, u32, u32) {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&tree[NSEG - 1 + i], q));
        if s > best.1 { best = (i, s); }
    }
    let s_root = pop_bm(&band(&tree[0], q));
    (best.0, best.1, s_root)
}

fn extract_queries(text: &str, k: usize, k_per_seg: usize, qlen: usize) -> Vec<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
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
                out.push((i, q));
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

fn main() {
    println!("=== E151-GitHubMixture-OUT-START 動的クエリ + シフト混合 / 法律6 + Rust5 ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];

    let mut corpus = String::new();
    println!("─── 入力 (順序: 法律 → Rust) ───");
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
    let total = corpus.chars().count();
    println!("  total = {} (法律 = {}, Rust = {})\n", total, law_end, total - law_end);

    let (segs_raw, sizes) = split_into_segments_with(&corpus, NSEG, nhm_u16);
    let (segs_mix, _)     = split_into_segments_with(&corpus, NSEG, nhm_mixed);
    let or_raw = build_or_tree(&segs_raw);
    let or_mix = build_or_tree(&segs_mix);
    let and_raw = build_and_tree(&segs_raw);
    let and_mix = build_and_tree(&segs_mix);

    let mut seg_domain = Vec::new();
    let mut cum = 0usize;
    for i in 0..NSEG {
        let mid = cum + sizes[i] / 2;
        seg_domain.push(if mid < law_end { "法律" } else { "Rust" });
        cum += sizes[i];
    }
    println!("─── 葉 domain ───");
    for i in 0..NSEG { println!("  t{} = {}", i+1, seg_domain[i]); }
    println!();

    println!("─── ノードサイズ比較 ───");
    println!("{:<3} | {:>8} {:>8} | {:>8} {:>8}", "idx", "OR.raw", "OR.mix", "AND.raw", "AND.mix");
    println!("{}", "─".repeat(48));
    for i in 0..TREE_NODES {
        println!("{:>3} | {:>8} {:>8} | {:>8} {:>8}",
            i, pop_bm(&or_raw[i]), pop_bm(&or_mix[i]),
            pop_bm(&and_raw[i]), pop_bm(&and_mix[i]));
    }
    println!();

    let queries = extract_queries(&corpus, NSEG, 2, 40);
    println!("─── 動的抽出クエリ ({} 件) ───", queries.len());
    for (gold, q) in &queries {
        let preview: String = q.chars().take(40).collect::<String>().replace('\n', " ");
        println!("  正解=t{} ({}) 「{}」", gold + 1, seg_domain[*gold], preview);
    }
    println!();

    println!("─── 評価: セグメント正解 + 領域(法律/Rust) 正解 ───");
    println!("{:<10} | {:>10} {:>10}", "gold(seg)", "OR raw/mix", "AND raw/mix");
    println!("{}", "─".repeat(46));
    let mut acc_seg  = [0u32; 4];   // OR.r OR.m AND.r AND.m
    let mut acc_dom  = [0u32; 4];
    let total_q = queries.len() as u32;
    for (gold, q) in &queries {
        let q_raw = build_bitmap_with(q, nhm_u16);
        let q_mix = build_bitmap_with(q, nhm_mixed);
        let or_r = route_greedy(&or_raw, &q_raw);
        let or_m = route_greedy(&or_mix, &q_mix);
        let (and_r, _, _) = best_leaf_and(&and_raw, &q_raw);
        let (and_m, _, _) = best_leaf_and(&and_mix, &q_mix);
        let dom_gold = seg_domain[*gold];
        if or_r == *gold { acc_seg[0] += 1; }
        if or_m == *gold { acc_seg[1] += 1; }
        if and_r == *gold { acc_seg[2] += 1; }
        if and_m == *gold { acc_seg[3] += 1; }
        if seg_domain[or_r]  == dom_gold { acc_dom[0] += 1; }
        if seg_domain[or_m]  == dom_gold { acc_dom[1] += 1; }
        if seg_domain[and_r] == dom_gold { acc_dom[2] += 1; }
        if seg_domain[and_m] == dom_gold { acc_dom[3] += 1; }
        println!("  t{}({})    | t{}({}){}{}  t{}({}){}{} | t{}({}){}{}  t{}({}){}{}",
            gold + 1, dom_gold,
            or_r + 1, seg_domain[or_r], if or_r == *gold {"✓"} else {"✗"}, if seg_domain[or_r]==dom_gold {"D"} else {"d"},
            or_m + 1, seg_domain[or_m], if or_m == *gold {"✓"} else {"✗"}, if seg_domain[or_m]==dom_gold {"D"} else {"d"},
            and_r + 1, seg_domain[and_r], if and_r == *gold {"✓"} else {"✗"}, if seg_domain[and_r]==dom_gold {"D"} else {"d"},
            and_m + 1, seg_domain[and_m], if and_m == *gold {"✓"} else {"✗"}, if seg_domain[and_m]==dom_gold {"D"} else {"d"});
    }
    println!();
    println!("─── セグメント一致率 ───");
    println!("  OR-tree  raw : {:>2}/{} = {:.1}%", acc_seg[0], total_q, 100.0 * acc_seg[0] as f64 / total_q as f64);
    println!("  OR-tree  mix : {:>2}/{} = {:.1}%", acc_seg[1], total_q, 100.0 * acc_seg[1] as f64 / total_q as f64);
    println!("  AND-tree raw : {:>2}/{} = {:.1}%", acc_seg[2], total_q, 100.0 * acc_seg[2] as f64 / total_q as f64);
    println!("  AND-tree mix : {:>2}/{} = {:.1}%", acc_seg[3], total_q, 100.0 * acc_seg[3] as f64 / total_q as f64);
    println!("─── 領域 (法律 vs Rust) 一致率 ───");
    println!("  OR-tree  raw : {:>2}/{} = {:.1}%", acc_dom[0], total_q, 100.0 * acc_dom[0] as f64 / total_q as f64);
    println!("  OR-tree  mix : {:>2}/{} = {:.1}%", acc_dom[1], total_q, 100.0 * acc_dom[1] as f64 / total_q as f64);
    println!("  AND-tree raw : {:>2}/{} = {:.1}%", acc_dom[2], total_q, 100.0 * acc_dom[2] as f64 / total_q as f64);
    println!("  AND-tree mix : {:>2}/{} = {:.1}%", acc_dom[3], total_q, 100.0 * acc_dom[3] as f64 / total_q as f64);

    println!("\n─── AND-tree 特異性比 ρ ───");
    println!("{:<10} | {:>10} | {:>10}", "gold", "raw ρ", "mix ρ");
    let mut sum_r = 0.0; let mut sum_m = 0.0; let mut cnt = 0;
    for (gold, q) in &queries {
        let q_raw = build_bitmap_with(q, nhm_u16);
        let q_mix = build_bitmap_with(q, nhm_mixed);
        let (_, sl_r, sr_r) = best_leaf_and(&and_raw, &q_raw);
        let (_, sl_m, sr_m) = best_leaf_and(&and_mix, &q_mix);
        let rho_r = if sr_r > 0 { sl_r as f64 / sr_r as f64 } else { f64::INFINITY };
        let rho_m = if sr_m > 0 { sl_m as f64 / sr_m as f64 } else { f64::INFINITY };
        let f = |x: f64| if x.is_finite() { format!("{:.2}", x) } else { "∞".to_string() };
        println!("  t{}({})    | {:>10} | {:>10}", gold + 1, seg_domain[*gold], f(rho_r), f(rho_m));
        if rho_r.is_finite() && rho_m.is_finite() { sum_r += rho_r; sum_m += rho_m; cnt += 1; }
    }
    if cnt > 0 {
        println!("  平均(両者有限) raw={:.2}  mix={:.2}", sum_r / cnt as f64, sum_m / cnt as f64);
    }

    println!("\n=== E151-GitHubMixture-OUT-END ===");
}
