// E157-GitHubMixture: 環状木 (cyclic tree) — leaf 8 + 環状内部層 8
// 法律6 + Rust5 を環状連結。隣接 leaf が法律/Rust にまたがる場合 (MIX) を可視化。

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
}

fn build_cyclic_tree(chars: &[char]) -> CyclicTree {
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
        let j = (i + 1) % NSEG;
        inner_or.push(bor(&leaves[i], &leaves[j]));
        inner_and.push(band(&leaves[i], &leaves[j]));
    }
    CyclicTree { seg_starts: starts, seg_ends: ends, leaves, inner_or, inner_and }
}

fn route_cyclic(tree: &CyclicTree, q: &Bitmap, inner: &[Bitmap]) -> usize {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&inner[i], q));
        if s > best.1 { best = (i, s); }
    }
    let (i, _) = best;
    let j = (i + 1) % NSEG;
    let si = pop_bm(&band(&tree.leaves[i], q));
    let sj = pop_bm(&band(&tree.leaves[j], q));
    if si >= sj { i } else { j }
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
    println!("=== E157-GitHubMixture-OUT-START 環状木 (cyclic tree) / 法律6 + Rust5 ===\n");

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
    println!("  total = {} (法律=0..{}, Rust={}..{}), seg_w = {}, NSEG = {} (環状木)\n",
        n, law_end, law_end, n, seg_w, NSEG);

    let tree = build_cyclic_tree(&chars);

    println!("─── leaf セグメント + domain ───");
    print!("  leaf# |");
    for i in 0..NSEG { print!(" t{:<14}", i + 1); }
    println!();
    print!("  range |");
    for i in 0..NSEG { print!(" {:>6}..{:<7} ", tree.seg_starts[i], tree.seg_ends[i]); }
    println!();
    print!("  dom   |");
    for i in 0..NSEG {
        let d = leaf_domain(tree.seg_starts[i], tree.seg_ends[i], n, law_end);
        print!(" {:<14}", d);
    }
    println!();
    print!("  pop   |");
    for i in 0..NSEG { print!(" {:<14}", pop_bm(&tree.leaves[i])); }
    println!("\n");

    println!("─── 内部層 (環状 inner[i] = leaf[i] op leaf[(i+1) mod {}]) ───", NSEG);
    print!("  inner#       |");
    for i in 0..NSEG { print!(" L{}-L{}            ", i + 1, ((i + 1) % NSEG) + 1); }
    println!();
    print!("  pop OR       |");
    for i in 0..NSEG { print!(" {:<16}", pop_bm(&tree.inner_or[i])); }
    println!();
    print!("  pop AND      |");
    for i in 0..NSEG { print!(" {:<16}", pop_bm(&tree.inner_and[i])); }
    println!();
    print!("  AND/OR ratio |");
    for i in 0..NSEG {
        let o = pop_bm(&tree.inner_or[i]) as f64;
        let a = pop_bm(&tree.inner_and[i]) as f64;
        let r = if o > 0.0 { 100.0 * a / o } else { 0.0 };
        print!(" {:<16.2}", r);
    }
    println!("\n");

    println!("─── 隣接 leaf 重複度ランキング (AND popcount 降順) ───");
    let mut idx: Vec<usize> = (0..NSEG).collect();
    idx.sort_by(|&a, &b| pop_bm(&tree.inner_and[b]).cmp(&pop_bm(&tree.inner_and[a])));
    for &i in &idx {
        let j = (i + 1) % NSEG;
        let pa = pop_bm(&tree.inner_and[i]);
        let po = pop_bm(&tree.inner_or[i]);
        let di = leaf_domain(tree.seg_starts[i], tree.seg_ends[i], n, law_end);
        let dj = leaf_domain(tree.seg_starts[j], tree.seg_ends[j], n, law_end);
        let cross = if di != dj { " ← 跨ぎ境界" } else if i == NSEG - 1 { " ← 環状境界" } else { "" };
        println!("  inner#{} (L{}={} - L{}={}) AND={:<6} OR={:<6} ratio={:>5.2}%{}",
            i, i + 1, di, j + 1, dj, pa, po,
            100.0 * pa as f64 / po as f64, cross);
    }
    println!();

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── クエリ ({} 件) ───", queries.len());
    for (gold0, src_pos, q) in &queries {
        let dom = if *src_pos < law_end { "法律" } else { "Rust" };
        let preview: String = q.chars().take(28).collect::<String>().replace('\n', " ");
        println!("  src_pos={:>7} dom={} (t{}) 「{}」", src_pos, dom, gold0 + 1, preview);
    }
    println!();

    println!("─── 評価 (環状木 route OR, MIX leaf は dom で甘い扱い) ───");
    println!("  src_pos  | gold dom | pred(t/dom) | seg_hit dom_hit");
    println!("  {}", "─".repeat(66));

    let mut seg_hit = 0u32;
    let mut dom_hit = 0u32;
    let total = queries.len() as u32;

    for (_gold0, src_pos, q) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let dom_gold = if *src_pos < law_end { "法律" } else { "Rust" };
        let pr = route_cyclic(&tree, &qbm, &tree.inner_or);
        let h_seg = hit_wrap(*src_pos, tree.seg_starts[pr], tree.seg_ends[pr], n);
        let pr_dom = leaf_domain(tree.seg_starts[pr], tree.seg_ends[pr], n, law_end);
        let h_dom = pr_dom == dom_gold || pr_dom == "MIX";
        if h_seg { seg_hit += 1; }
        if h_dom { dom_hit += 1; }
        println!("  {:>7}  |   {}    |  t{}/{}     |   {}      {}",
            src_pos, dom_gold, pr + 1, pr_dom,
            if h_seg {"✓"} else {"✗"},
            if h_dom {"✓"} else {"✗"});
    }
    println!();

    println!("─── 一致率 ───");
    println!("  seg : {}/{} = {:.1}%", seg_hit, total, 100.0 * seg_hit as f64 / total as f64);
    println!("  dom : {}/{} = {:.1}%", dom_hit, total, 100.0 * dom_hit as f64 / total as f64);

    println!("\n─── 比較: E152 線形多数決 / E154 環状 dyadic 多数決 / E157 環状木 ───");
    println!("  E152 線形多数決      seg=100.0%  dom=100.0%");
    println!("  E154 環状 dyadic    seg=100.0%  dom=100.0%");
    println!("  E157 環状木          seg={:>5.1}%  dom={:>5.1}%",
        100.0 * seg_hit as f64 / total as f64,
        100.0 * dom_hit as f64 / total as f64);

    println!("\n=== E157-GitHubMixture-OUT-END ===");
}
