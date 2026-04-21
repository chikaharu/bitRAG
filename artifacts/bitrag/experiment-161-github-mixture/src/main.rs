// E161-GitHubMixture: 全論理演算子ルーティング比較 / 法律+Rust 混合
// NSEG=8, K=7 (対蹠除外 dyadic), N=4-gram

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 7;
const TOTAL_BITS: u32 = (WORDS * 64) as u32;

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
#[inline] fn bxor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] ^ b[i]; } r
}
#[inline] fn bnot(a: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = !a[i]; } r
}

#[inline] fn score_and    (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(q, s)) }
#[inline] fn score_or     (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&bor(q, s)) }
#[inline] fn score_xor    (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&bxor(q, s)) }
#[inline] fn score_xnor   (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_xor(q, s) }
#[inline] fn score_nor    (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_or(q, s) }
#[inline] fn score_nand   (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_and(q, s) }
#[inline] fn score_not_and(q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(&bnot(q), s)) }
#[inline] fn score_not_q  (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(q, &bnot(s))) }

fn argmax_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate().map(|(i, s)| (i, f(q, s)))
        .max_by_key(|&(_, sc)| sc).map(|(i, _)| i).unwrap_or(0)
}
fn argmin_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate().map(|(i, s)| (i, f(q, s)))
        .min_by_key(|&(_, sc)| sc).map(|(i, _)| i).unwrap_or(0)
}
fn route_tree(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1; let r = 2 * node + 2;
        node = if pop_bm(&band(&tree[l], q)) >= pop_bm(&band(&tree[r], q)) { l } else { r };
    }
    node - (NSEG - 1)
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

struct SegTrees {
    segs: Vec<Bitmap>, starts: Vec<usize>, ends: Vec<usize>,
    or_tree: Vec<Bitmap>, and_tree: Vec<Bitmap>,
}
fn build_segtrees(chars: &[char], offset: usize) -> SegTrees {
    let n = chars.len(); let seg_w = n / NSEG;
    let mut starts = vec![]; let mut ends = vec![]; let mut segs = vec![];
    for i in 0..NSEG {
        let s = (offset + i * seg_w) % n;
        let elen = if i == NSEG-1 { n - i*seg_w } else { seg_w };
        starts.push(s); ends.push(s + elen);
        segs.push(build_bitmap_wrap(chars, s, s + elen));
    }
    let mut or_tree:  Vec<Bitmap> = vec![[0u64;WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64;WORDS]; TREE_NODES];
    for i in 0..NSEG { or_tree[NSEG-1+i] = segs[i]; and_tree[NSEG-1+i] = segs[i]; }
    for i in (0..NSEG-1).rev() {
        or_tree[i]  = bor(&or_tree[2*i+1],  &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    SegTrees { segs, starts, ends, or_tree, and_tree }
}

const OPS: &[(&str, bool)] = &[
    ("AND",true),("OR",false),("XOR",false),("XNOR",true),
    ("NOR",true),("NAND",true),("NOT_AND",true),("NOT_Q",false),
    ("OR_tree",true),("AND_tree",true),
];
const N_OPS: usize = 10;

fn route(op: usize, st: &SegTrees, q: &Bitmap) -> usize {
    match op {
        0 => argmax_score(&st.segs, q, score_and),
        1 => argmin_score(&st.segs, q, score_or),
        2 => argmin_score(&st.segs, q, score_xor),
        3 => argmax_score(&st.segs, q, score_xnor),
        4 => argmax_score(&st.segs, q, score_nor),
        5 => argmax_score(&st.segs, q, score_nand),
        6 => argmax_score(&st.segs, q, score_not_and),
        7 => argmin_score(&st.segs, q, score_not_q),
        8 => route_tree(&st.or_tree, q),
        9 => route_tree(&st.and_tree, q),
        _ => unreachable!(),
    }
}

fn read_repo(repo: &str) -> String {
    let dir = format!("/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus/{}", repo);
    let mut s = String::new();
    let mut entries: Vec<_> = fs::read_dir(&dir).unwrap()
        .filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
        }
    }
    s
}

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w>>7, seg_w>>6, seg_w>>5, seg_w>>4, seg_w>>3, seg_w>>2]
}

fn dom_label(pos: usize, law_end: usize) -> &'static str {
    if pos < law_end { "法律" } else { "Rust" }
}

fn main() {
    println!("=== E161-GitHubMixture-OUT-START 全演算子ルーティング比較 ===\n");

    let corpus_dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let laws = [("憲法","kenpo"),("民法","minpo"),("商法","shoho"),
                ("刑法","keiho"),("民訴","minso"),("刑訴","keiso")];
    let repos = ["bore","git-absorb","htmlq","starship","xh"];

    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (name, id) in &laws {
        let t = fs::read_to_string(format!("{}/{}.txt", corpus_dir, id)).unwrap();
        println!("  法律 {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let law_end = corpus.chars().count();
    for r in &repos {
        let t = read_repo(r);
        println!("  Rust  {:<10} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len(); let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total={} (法律=0..{}, Rust={}..{})", n, law_end, law_end, n);
    println!("  seg_w={} K={} NSEG={}\n", seg_w, K_OFFSETS, NSEG);

    let all_trees: Vec<SegTrees> = offsets.iter()
        .map(|&off| build_segtrees(&chars, off)).collect();

    let mut queries: Vec<(usize, usize, String, &str)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..2 {
            let center = (2*i+1)*n/(2*NSEG);
            let off = j*31;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s+40).min(n);
            if e > s+N {
                let mid = (s+e)/2;
                queries.push((i, mid, chars[s..e].iter().collect(), dom_label(mid, law_end)));
            }
        }
    }
    let total = queries.len() as u32;

    let mut hits = vec![[0u32; K_OFFSETS]; N_OPS];
    let mut per_q_op: Vec<Vec<u32>> = vec![vec![0u32; N_OPS]; queries.len()];
    let mut maj = vec![0u32; N_OPS];

    for (qi, (_seg0, src_pos, q, _dom)) in queries.iter().enumerate() {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        for (k, st) in all_trees.iter().enumerate() {
            for op in 0..N_OPS {
                let pred = route(op, st, &qbm);
                if hit_wrap(*src_pos, st.starts[pred], st.ends[pred], n) {
                    hits[op][k] += 1; per_q_op[qi][op] += 1;
                }
            }
        }
    }
    let majority = K_OFFSETS/2+1;
    for qi in 0..queries.len() {
        for op in 0..N_OPS {
            if per_q_op[qi][op] as usize >= majority { maj[op] += 1; }
        }
    }

    // per-query
    println!("─── per-query 多数決ヒット数 ───");
    print!("  {:>7} dom │", "src");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!();
    for (qi, (_seg0, src_pos, _, dom)) in queries.iter().enumerate() {
        print!("  {:>7} {:>4} │", src_pos, dom);
        for op in 0..N_OPS { print!(" {:>7}", per_q_op[qi][op]); }
        println!();
    }
    println!();

    // per-offset
    println!("─── per-offset 一致率 ───");
    let off_labels = ["   0","sw/128"," sw/64"," sw/32"," sw/16","  sw/8","  sw/4"];
    print!("  k │ offset  │");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!();
    for k in 0..K_OFFSETS {
        print!("  {} │ {:>7} │", k, off_labels[k]);
        for op in 0..N_OPS { print!(" {:>5.1}%", 100.0*hits[op][k] as f64/total as f64); }
        println!();
    }
    print!("  avg      │");
    for op in 0..N_OPS {
        print!(" {:>5.1}%", hits[op].iter().sum::<u32>() as f64/(K_OFFSETS as f64*total as f64)*100.0);
    }
    println!("\n");

    // 多数決サマリー
    println!("─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    let groups = ["GROUP_A","GROUP_B","GROUP_C","GROUP_C","GROUP_B","GROUP_A","UNIQUE","GROUP_A","TREE","TREE"];
    for op in 0..N_OPS {
        let pct = 100.0*maj[op] as f64/total as f64;
        let bar: String = "█".repeat((pct/5.0) as usize);
        println!("  {:>9} │ {:>3}/{:<3} = {:>6.1}% {} [{}]",
            OPS[op].0, maj[op], total, pct, bar, groups[op]);
    }

    // 等価グループ検証
    println!("\n─── 等価グループ検証 ───");
    let check = |a: usize, b: usize| {
        let same = (0..queries.len()).all(|qi|
            (0..K_OFFSETS).all(|k| {
                let qbm = build_bitmap(&queries[qi].2.chars().collect::<Vec<_>>());
                route(a, &all_trees[k], &qbm) == route(b, &all_trees[k], &qbm)
            })
        );
        println!("  {} ≡ {}: {}", OPS[a].0, OPS[b].0, if same {"完全一致 ✓"} else {"相違あり ✗"});
    };
    check(0, 5); check(0, 7); check(1, 4); check(2, 3); check(0, 9); check(8, 9);

    // ドメイン別集計
    println!("\n─── ドメイン別 多数決一致率 ───");
    let mut law_maj  = vec![0u32; N_OPS];
    let mut rust_maj = vec![0u32; N_OPS];
    let mut law_cnt = 0u32; let mut rust_cnt = 0u32;
    for (qi, (_seg0, _src_pos, _, dom)) in queries.iter().enumerate() {
        for op in 0..N_OPS {
            let ok = per_q_op[qi][op] as usize >= majority;
            if *dom == "法律" { if op == 0 { law_cnt += 1; } if ok { law_maj[op]  += 1; } }
            else              { if op == 0 { rust_cnt += 1; } if ok { rust_maj[op] += 1; } }
        }
    }
    print!("  dom  │");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!();
    print!("  法律  │");
    for op in 0..N_OPS { print!(" {:>5.1}%", 100.0*law_maj[op] as f64/law_cnt as f64); }
    println!();
    print!("  Rust  │");
    for op in 0..N_OPS { print!(" {:>5.1}%", 100.0*rust_maj[op] as f64/rust_cnt as f64); }
    println!();

    // スコア分布 k=0 q[0]
    println!("\n─── スコア分布 (k=0, src={}, dom={}) ───", queries[0].1, queries[0].3);
    let qbm = build_bitmap(&queries[0].2.chars().collect::<Vec<_>>());
    let st0 = &all_trees[0];
    println!("  leaf │  AND    OR   XOR  XNOR   NOR  NAND NOT_AND NOT_Q");
    for i in 0..NSEG {
        let s = &st0.segs[i];
        println!("   {:>2}  │{:>5} {:>5} {:>5} {:>5} {:>5} {:>5}   {:>5} {:>5}",
            i, score_and(&qbm,s), score_or(&qbm,s), score_xor(&qbm,s), score_xnor(&qbm,s),
            score_nor(&qbm,s), score_nand(&qbm,s), score_not_and(&qbm,s), score_not_q(&qbm,s));
    }

    println!("\n=== E161-GitHubMixture-OUT-END ===");
}
