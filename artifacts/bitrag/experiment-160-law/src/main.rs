// E160-法律: 16層膜 × 4段ルーティングツリー
//
// NSEG=16 leaf (膜16枚) で深さ4の完全二分木を構成。
// E155 (K=7 対蹠除外 dyadic) をオフセット ensemble 基盤に使用。
// n-gram は 4-char FNV-1a → u16 折り畳み、WORDS=1024。
//
// 可視化:
//   各クエリで 4段ルーティング過程 (膜通過の popcount) を表示。
//   E152/E155/E160 の多数決一致率を最終比較。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 16;
const TREE_NODES: usize = 2 * NSEG - 1;  // 31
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

// 4段ルーティング (greedy OR-tree descent)
fn route_greedy(tree: &[Bitmap], q: &Bitmap, nseg: usize) -> usize {
    let tree_nodes = 2 * nseg - 1;
    let mut node = 0;
    while 2 * node + 1 < tree_nodes {
        let l = 2 * node + 1; let r = 2 * node + 2;
        node = if pop_bm(&band(&tree[l], q)) >= pop_bm(&band(&tree[r], q)) { l } else { r };
    }
    node - (nseg - 1)
}

// 4段ルーティング過程を記録
fn route_greedy_trace(tree: &[Bitmap], q: &Bitmap, nseg: usize) -> (usize, Vec<(usize, u32, u32)>) {
    let tree_nodes = 2 * nseg - 1;
    let mut node = 0;
    let mut trace: Vec<(usize, u32, u32)> = Vec::new(); // (chosen_node, pop_left, pop_right)
    while 2 * node + 1 < tree_nodes {
        let l = 2 * node + 1; let r = 2 * node + 2;
        let pl = pop_bm(&band(&tree[l], q));
        let pr = pop_bm(&band(&tree[r], q));
        trace.push((node, pl, pr));
        node = if pl >= pr { l } else { r };
    }
    (node - (nseg - 1), trace)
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

fn main() {
    println!("=== E160-法律-OUT-START 16層膜 × 4段ルーティング ===\n");

    let corpus_dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let laws: Vec<(&str, &str)> = vec![
        ("憲法", "kenpo"), ("民法", "minpo"), ("商法", "shoho"),
        ("刑法", "keiho"), ("民訴", "minso"), ("刑訴", "keiso"),
    ];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (name, id) in &laws {
        let path = format!("{}/{}.txt", corpus_dir, id);
        let t = fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("読み込み失敗: {}", path));
        println!("  {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total = {}, seg_w = {} (16膜), K = {} (対蹠除外 dyadic)", n, seg_w, K_OFFSETS);
    println!("  offsets = {:?}", offsets);
    println!("  ツリー深さ = {} (NSEG=16, log2=4段)\n", (NSEG as f64).log2() as usize);

    // ── ensemble 構築 ──
    let mut otrees: Vec<OffsetTree> = offsets.iter()
        .map(|&off| build_offset_tree(&chars, NSEG, off))
        .collect();

    // ── 膜密度の可視化 (k=0 のみ) ──
    println!("─── leaf 膜密度 (k=0, popcount / 65536) ───");
    print!("  leaf |");
    for i in 0..NSEG { print!(" {:>5}", i); }
    println!();
    print!("  pop  |");
    let tree0 = &otrees[0];
    for i in 0..NSEG {
        let p = pop_bm(&tree0.or_tree[NSEG - 1 + i]);
        print!(" {:>5}", p);
    }
    println!();
    print!("  % |");
    for i in 0..NSEG {
        let p = pop_bm(&tree0.or_tree[NSEG - 1 + i]);
        print!(" {:>4.1}", 100.0 * p as f64 / 65536.0);
    }
    println!("\n");

    // ── 内部ノード密度 (各段) ──
    println!("─── 内部ノード膜密度 (k=0, 各段の平均 popcount) ───");
    let levels: Vec<(usize, usize)> = vec![
        (0, 1),    // 深さ0: root (1 node)
        (1, 3),    // 深さ1: 2 nodes
        (3, 7),    // 深さ2: 4 nodes
        (7, 15),   // 深さ3: 8 nodes
        (15, 31),  // 深さ4: 16 leaves
    ];
    for (depth, (lo, hi)) in levels.iter().enumerate() {
        let count = hi - lo;
        let avg_or: f64 = ((*lo)..(*hi))
            .map(|i| pop_bm(&tree0.or_tree[i]) as f64)
            .sum::<f64>() / count as f64;
        let avg_and: f64 = ((*lo)..(*hi))
            .map(|i| pop_bm(&tree0.and_tree[i]) as f64)
            .sum::<f64>() / count as f64;
        println!("  段{} (node {:>2}..{:>2}, {}個): OR平均 {:>6.0}  AND平均 {:>6.0}  AND/OR={:.1}%",
            depth, lo, hi, count, avg_or, avg_and, 100.0 * avg_and / avg_or.max(1.0));
    }
    println!();

    // ── クエリ生成 (NSEG×2 = 32件) ──
    let mut queries: Vec<(usize, usize, String)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..2 {
            let center = (2 * i + 1) * n / (2 * NSEG);
            let off = j * 21;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s + 40).min(n);
            if e > s + N {
                let q: String = chars[s..e].iter().collect();
                let mid = (s + e) / 2;
                queries.push((i, mid, q));
            }
        }
    }
    println!("─── クエリ ({} 件) ───", queries.len());
    for (seg0, src_pos, q) in &queries {
        let preview: String = q.chars().take(30).collect::<String>().replace('\n', " ");
        println!("  src_pos={:>7} (k=0 では t{:>2}) 「{}」", src_pos, seg0 + 1, preview);
    }
    println!();

    // ── 4段ルーティング過程を最初の4クエリで可視化 ──
    println!("─── 4段ルーティング過程 (k=0, 最初の4クエリ) ───");
    for (seg0, src_pos, q) in queries.iter().take(4) {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let (pred, trace) = route_greedy_trace(&tree0.or_tree, &qbm, NSEG);
        let hit = hit_wrap(*src_pos, tree0.seg_starts[pred], tree0.seg_ends[pred], n);
        println!("  src={:>7} (正解 t{:>2}) → 予測 t{:>2} {}",
            src_pos, seg0 + 1, pred + 1, if hit {"✓"} else {"✗"});
        for (stage, (parent, pl, pr)) in trace.iter().enumerate() {
            let chose_left = *pl >= *pr;
            println!("    段{}: node{:>2} → L={:>5} R={:>5} → {}",
                stage + 1, parent, pl, pr, if chose_left {"←L"} else {"R→"});
        }
    }
    println!();

    // ── 全クエリ評価 ──
    println!("─── 評価 ({} 件, 全オフセット) ───", queries.len());
    print!("  src_pos  |");
    for k in 0..K_OFFSETS { print!(" k{}", k); }
    println!(" | OR/K AND/K | OR_maj AND_maj");
    println!("  {}", "─".repeat(80));

    let mut per_off_or  = vec![0u32; K_OFFSETS];
    let mut per_off_and = vec![0u32; K_OFFSETS];
    let mut or_hit_dist  = vec![0u32; K_OFFSETS + 1];
    let mut and_hit_dist = vec![0u32; K_OFFSETS + 1];
    let mut or_maj = 0u32;
    let mut and_maj = 0u32;
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1;

    for (_seg0, src_pos, q) in &queries {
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
        println!("  {:>7}  | {} | {:>2}/{} {:>2}/{} | {} {}",
            src_pos, row, or_h, K_OFFSETS, and_h, K_OFFSETS,
            if or_h  as usize >= majority {"✓"} else {"✗"},
            if and_h as usize >= majority {"✓"} else {"✗"});
    }
    println!();

    println!("─── per-offset 一致率 ───");
    println!("  {:<6} {:<10} | {:>10} {:>10}", "k", "scale", "OR", "AND");
    for k in 0..K_OFFSETS {
        println!("  k={:<3} {:<10} | {:>4}/{:<4} {:>4}/{:<4}",
            k, OFF_LABELS[k], per_off_or[k], total, per_off_and[k], total);
    }
    let or_avg  = per_off_or.iter().sum::<u32>()  as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let and_avg = per_off_and.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    println!("  平均 OR={:.1}% AND={:.1}%\n", or_avg, and_avg);

    println!("─── ensemble: hit 数分布 ───");
    println!("  hits | OR  AND");
    for h in 0..=K_OFFSETS {
        println!("  {:>4} | {:>3}  {:>3}", h, or_hit_dist[h], and_hit_dist[h]);
    }

    let or_pct  = 100.0 * or_maj  as f64 / total as f64;
    let and_pct = 100.0 * and_maj as f64 / total as f64;
    println!("\n─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    println!("  OR-tree  : {}/{} = {:.1}%", or_maj,  total, or_pct);
    println!("  AND-tree : {}/{} = {:.1}%", and_maj, total, and_pct);

    println!("\n─── 比較: NSEG=8 vs NSEG=16 (多数決) ───");
    println!("  E152 線形  NSEG=8   OR= 87.5%  AND=100.0%  (K=8)");
    println!("  E155 NSEG=8 K=7    OR= 87.5%  AND=100.0%  (対蹠除外)");
    println!("  E160 NSEG=16 K=7   OR={:>6.1}%  AND={:>6.1}%  (16層膜, 4段)", or_pct, and_pct);

    println!("\n─── 膜構造サマリー ───");
    println!("  leaf 数 = {}  (膜16枚)", NSEG);
    println!("  ルーティング段数 = 4  (2^4 = 16)");
    println!("  seg_w = {} 文字/膜", seg_w);
    println!("  膜粒度 = {:.1}x 細かい (NSEG=8 比)", NSEG as f64 / 8.0);

    println!("\n=== E160-法律-OUT-END ===");
}
