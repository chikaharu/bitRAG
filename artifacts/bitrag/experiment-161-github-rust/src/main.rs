// E161-GitHubRust: 全論理演算子ルーティング比較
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

fn main() {
    println!("=== E161-GitHubRust-OUT-START 全演算子ルーティング比較 ===\n");

    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for r in &repos {
        let t = read_repo(r);
        println!("  {:<12} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len(); let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total={} seg_w={} K={} NSEG={}\n", n, seg_w, K_OFFSETS, NSEG);

    let all_trees: Vec<SegTrees> = offsets.iter()
        .map(|&off| build_segtrees(&chars, off)).collect();

    let mut queries: Vec<(usize, usize, String)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..2 {
            let center = (2*i+1)*n/(2*NSEG);
            let off = j*31;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s+40).min(n);
            if e > s+N { queries.push((i, (s+e)/2, chars[s..e].iter().collect())); }
        }
    }
    let total = queries.len() as u32;

    let mut hits = vec![[0u32; K_OFFSETS]; N_OPS];
    let mut per_q_op: Vec<Vec<u32>> = vec![vec![0u32; N_OPS]; queries.len()];
    let mut maj = vec![0u32; N_OPS];

    for (qi, (_seg0, src_pos, q)) in queries.iter().enumerate() {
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

    // per-query 表
    println!("─── per-query 多数決ヒット数 ───");
    print!("  {:>7} │", "src");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!();
    for (qi, (_seg0, src_pos, _)) in queries.iter().enumerate() {
        print!("  {:>7} │", src_pos);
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

    // スコア分布 (k=0, q[0])
    println!("\n─── スコア分布 (k=0, src={}) ───", queries[0].1);
    let qbm = build_bitmap(&queries[0].2.chars().collect::<Vec<_>>());
    let st0 = &all_trees[0];
    println!("  leaf │  AND    OR   XOR  XNOR   NOR  NAND NOT_AND NOT_Q");
    for i in 0..NSEG {
        let s = &st0.segs[i];
        println!("   {:>2}  │{:>5} {:>5} {:>5} {:>5} {:>5} {:>5}   {:>5} {:>5}",
            i, score_and(&qbm,s), score_or(&qbm,s), score_xor(&qbm,s), score_xnor(&qbm,s),
            score_nor(&qbm,s), score_nand(&qbm,s), score_not_and(&qbm,s), score_not_q(&qbm,s));
    }

    // ─── NOT_AND 詳細診断 ───
    println!("\n─── セグメント popcount 全オフセット (pop(S) per leaf) ───");
    let off_labels = ["   0","sw/128"," sw/64"," sw/32"," sw/16","  sw/8","  sw/4"];
    print!("  k │ offset  │");
    for i in 0..NSEG { print!(" seg{:>2}", i); }
    println!(" │  min   max  range");
    for k in 0..K_OFFSETS {
        let st = &all_trees[k];
        let pops: Vec<u32> = (0..NSEG).map(|i| pop_bm(&st.segs[i])).collect();
        let mn = *pops.iter().min().unwrap();
        let mx = *pops.iter().max().unwrap();
        print!("  {} │ {:>7} │", k, off_labels[k]);
        for &p in &pops { print!(" {:>5}", p); }
        println!(" │{:>5} {:>5}  {:>5}", mn, mx, mx-mn);
    }

    println!("\n─── NOT_AND ゼロヒット詳細: k=4 (sw/16) と k=5 (sw/8) ───");
    println!("  NOT_AND スコア = pop(~Q & S) = pop(S) - pop(Q & S)");
    println!("  maximizing NOT_AND ≒ maximizing pop(S) − AND_score\n");

    for k in [4usize, 5usize] {
        let st = &all_trees[k];
        println!("  ── k={} (offset={}) ──", k, off_labels[k]);
        println!("  qi src_pos  | q_pop | correct | pred | NOT_AND scores per seg ([] = correct, ** = pred) | HIT?");
        for (qi, (_seg0, src_pos, q)) in queries.iter().enumerate() {
            let qchars: Vec<char> = q.chars().collect();
            let qbm2 = build_bitmap(&qchars);
            let q_pop = pop_bm(&qbm2);
            // find correct segment
            let correct_seg = (0..NSEG).find(|&i|
                hit_wrap(*src_pos, st.starts[i], st.ends[i], n)
            ).unwrap_or(99);
            let pred_seg = argmax_score(&st.segs, &qbm2, score_not_and);
            let na_scores: Vec<u32> = (0..NSEG).map(|i| score_not_and(&qbm2, &st.segs[i])).collect();
            let and_scores: Vec<u32> = (0..NSEG).map(|i| score_and(&qbm2, &st.segs[i])).collect();
            let pop_s: Vec<u32> = (0..NSEG).map(|i| pop_bm(&st.segs[i])).collect();
            let na_str: String = na_scores.iter().enumerate().map(|(i,v)| {
                if i == correct_seg { format!("[{:>4}]", v) }
                else if i == pred_seg { format!("*{:>4}*", v) }
                else { format!(" {:>4} ", v) }
            }).collect::<Vec<_>>().join(" ");
            let hit = pred_seg == correct_seg;
            println!("  q{:>2} src={:>7} │{:>6} │   seg{} │ seg{} │ {} {}",
                qi, src_pos, q_pop, correct_seg, pred_seg, na_str,
                if hit { "HIT" } else { "MISS" });
            // breakdown: show pop(S)[correct], AND[correct], pop(S)[pred], AND[pred]
            if !hit && correct_seg < NSEG {
                println!("      → correct seg{}: pop(S)={} AND={} NOT_AND={}",
                    correct_seg, pop_s[correct_seg], and_scores[correct_seg], na_scores[correct_seg]);
                println!("      → pred    seg{}: pop(S)={} AND={} NOT_AND={}",
                    pred_seg, pop_s[pred_seg], and_scores[pred_seg], na_scores[pred_seg]);
                let delta_pop = pop_s[pred_seg] as i64 - pop_s[correct_seg] as i64;
                let delta_and = and_scores[pred_seg] as i64 - and_scores[correct_seg] as i64;
                println!("      → Δpop(S)={:>+5}  Δ(AND)={:>+5}  (pred wins because pop(S) advantage={} > AND penalty={})",
                    delta_pop, delta_and, delta_pop, -delta_and);
            }
        }
        println!();
    }

    // Segment density variance summary across all k
    // Anomaly criterion: pop(S)_range / max_AND_score_diff > DENSITY_DOMINANCE_THRESHOLD
    // When this ratio is large, NOT_AND degenerates to pure density ranking.
    const DENSITY_DOMINANCE_THRESHOLD: f64 = 10.0;
    println!("─── pop(S) 分散サマリー (NOT_AND の均質性判定) ───");
    println!("  判定基準: pop(S)_range / max_AND_diff > {:.0} → NOT_AND ≒ 密度順位付けに退化",
        DENSITY_DOMINANCE_THRESHOLD);
    println!("  k │ offset  │  σ²       range │ max_AND_diff │ range/AND_diff │ density dominates?");
    for k in 0..K_OFFSETS {
        let st = &all_trees[k];
        let pops: Vec<f64> = (0..NSEG).map(|i| pop_bm(&st.segs[i]) as f64).collect();
        let mean = pops.iter().sum::<f64>() / NSEG as f64;
        let var = pops.iter().map(|&p| (p-mean)*(p-mean)).sum::<f64>() / NSEG as f64;
        let range = pops.iter().cloned().fold(f64::MIN, f64::max)
                  - pops.iter().cloned().fold(f64::MAX, f64::min);
        // Compute max AND score spread across all queries for this offset
        let max_and_diff = queries.iter().map(|(_,_, q)| {
            let qbm2 = build_bitmap(&q.chars().collect::<Vec<_>>());
            let and_scores: Vec<u32> = (0..NSEG).map(|i| score_and(&qbm2, &st.segs[i])).collect();
            let mx = *and_scores.iter().max().unwrap();
            let mn = *and_scores.iter().min().unwrap();
            (mx - mn) as f64
        }).fold(f64::MIN, f64::max);
        let ratio = if max_and_diff > 0.0 { range / max_and_diff } else { f64::INFINITY };
        let density_dominates = ratio > DENSITY_DOMINANCE_THRESHOLD;
        println!("  {} │ {:>7} │ {:>8.1}  {:>5.0} │ {:>12.1} │ {:>14.1} │ {}",
            k, off_labels[k], var, range, max_and_diff, ratio,
            if density_dominates { "YES — NOT_AND ≒ anti-AND" } else { "no" });
    }

    println!("\n=== E161-GitHubRust-OUT-END ===");
}
