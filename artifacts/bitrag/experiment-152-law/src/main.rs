// E152-法律: セグメント境界 1bit スライド オフセットアンサンブル
//
// E151 の発見: mix_diffuse は両側全単射 → popcount 不変 → 検索精度に影響なし
// 対策: ハッシュではなく **セグメント境界の方** をスライド
//   - K = NSEG = 8 通りのオフセット
//   - step = (n / NSEG) / K 文字 (= seg_w / K)
//   - 各オフセットで OR-tree を構築 → 計 K 本
//   - クエリは offset=0 から抽出し、各 source 文字位置 src_pos を保持
//   - 各オフセット tree で route_greedy → 予測セグメント → その文字範囲 [lo, hi)
//   - hit = src_pos ∈ [lo, hi)
//   - per-offset 一致率 + ensemble (hit 数の分布 / 多数決) を比較

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 8;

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

// 1 つのオフセット tree: 文字 [offset, n) を NSEG 等分
struct OffsetTree {
    seg_starts: Vec<usize>,   // 各セグメント開始 char index (グローバル座標)
    seg_ends:   Vec<usize>,   // 各セグメント終了 char index (排他、グローバル座標)
    or_tree:    Vec<Bitmap>,  // 2*NSEG - 1 ノード
    and_tree:   Vec<Bitmap>,
}

fn build_offset_tree(chars: &[char], k: usize, offset: usize) -> OffsetTree {
    let n = chars.len();
    let body_len = n - offset;
    let mut starts = Vec::with_capacity(k);
    let mut ends = Vec::with_capacity(k);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(k);
    for i in 0..k {
        let s = offset + i * body_len / k;
        let e = offset + (i + 1) * body_len / k;
        starts.push(s);
        ends.push(e);
        segs.push(build_bitmap(&chars[s..e]));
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

// (gold_seg_at_offset_0, src_center_pos, query_text)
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

fn main() {
    println!("=== E152-法律-OUT-START 境界 1bit スライド / オフセットアンサンブル ===\n");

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
    let step = seg_w / K_OFFSETS;
    println!("  total = {}, seg_w = {}, K = {}, step = {} chars\n", n, seg_w, K_OFFSETS, step);

    // K 本のオフセット tree 構築
    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for k in 0..K_OFFSETS {
        let off = k * step;
        otrees.push(build_offset_tree(&chars, NSEG, off));
    }

    // 各オフセットの境界を表示
    println!("─── オフセットごとのセグメント境界 (start char index) ───");
    print!("  off# |");
    for i in 0..NSEG { print!(" t{:<7}", i + 1); }
    println!();
    for (k, ot) in otrees.iter().enumerate() {
        print!("  k={:<3}|", k);
        for i in 0..NSEG { print!(" {:<8}", ot.seg_starts[i]); }
        println!();
    }
    println!();

    // クエリ抽出 (offset=0 ベース)
    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── 動的抽出クエリ ({} 件、src_pos = 文字中央) ───", queries.len());
    for (gold0, src_pos, q) in &queries {
        let preview: String = q.chars().take(28).collect();
        println!("  src_pos={:>7} (offset=0 では t{}) 「{}…」", src_pos, gold0 + 1, preview);
    }
    println!();

    // 評価: per-offset hit + ensemble vote
    println!("─── オフセットごとの hit 一致率 (OR-tree greedy) ───");
    println!("  per-offset hit = src_pos ∈ [予測セグメント開始, 終了) かどうか\n");
    print!("  src_pos  |");
    for k in 0..K_OFFSETS { print!(" k={:<2}", k); }
    print!(" | OR_hits AND_hits  | OR_maj AND_maj");
    println!();
    println!("  {}", "─".repeat(78));

    let mut per_off_or  = vec![0u32; K_OFFSETS];
    let mut per_off_and = vec![0u32; K_OFFSETS];
    let mut or_hit_dist:  Vec<u32> = vec![0; K_OFFSETS + 1]; // hit 数 0..=K
    let mut and_hit_dist: Vec<u32> = vec![0; K_OFFSETS + 1];
    let mut or_maj  = 0u32;  // ≧ K/2+1 オフセットで hit
    let mut and_maj = 0u32;
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1;

    for (_gold0, src_pos, q) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let mut or_h = 0u32; let mut and_h = 0u32;
        let mut row_or = String::new();
        let mut row_and = String::new();
        for (k, ot) in otrees.iter().enumerate() {
            let pr_or  = route_greedy(&ot.or_tree, &qbm);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm);
            let hit_or  = *src_pos >= ot.seg_starts[pr_or]  && *src_pos < ot.seg_ends[pr_or];
            let hit_and = *src_pos >= ot.seg_starts[pr_and] && *src_pos < ot.seg_ends[pr_and];
            if hit_or  { or_h  += 1; per_off_or[k]  += 1; }
            if hit_and { and_h += 1; per_off_and[k] += 1; }
            row_or.push_str(if hit_or {"✓ "} else {"✗ "});
            row_and.push_str(if hit_and {"✓ "} else {"✗ "});
        }
        or_hit_dist[or_h as usize]   += 1;
        and_hit_dist[and_h as usize] += 1;
        if or_h  as usize >= majority { or_maj  += 1; }
        if and_h as usize >= majority { and_maj += 1; }
        print!("  {:>7}  | {} | OR={}/{} AND={}/{} | ", src_pos, row_or, or_h, K_OFFSETS, and_h, K_OFFSETS);
        println!("{} {}",
            if or_h as usize >= majority {"✓"} else {"✗"},
            if and_h as usize >= majority {"✓"} else {"✗"});
    }
    println!();

    println!("─── per-offset 一致率 (各オフセット単独) ───");
    println!("  {:<6} | {:>10} {:>10}", "k", "OR", "AND");
    for k in 0..K_OFFSETS {
        println!("  k={:<3} | {:>4}/{:<4} {:>4}/{:<4}",
            k, per_off_or[k], total, per_off_and[k], total);
    }
    let or_avg = per_off_or.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let and_avg = per_off_and.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    println!("  平均一致率 OR={:.1}%  AND={:.1}%\n", or_avg, and_avg);

    println!("─── ensemble: hit 数分布 (K={} オフセット中) ───", K_OFFSETS);
    println!("  hits | OR  AND");
    for h in 0..=K_OFFSETS {
        println!("  {:>4} | {:>3}  {:>3}", h, or_hit_dist[h], and_hit_dist[h]);
    }
    println!("\n─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    println!("  OR-tree  : {}/{} = {:.1}%", or_maj, total, 100.0 * or_maj as f64 / total as f64);
    println!("  AND-tree : {}/{} = {:.1}%", and_maj, total, 100.0 * and_maj as f64 / total as f64);

    // E151 単独 (offset=0) と比較
    println!("\n─── 比較: 単独 (k=0) vs 多数決 ─── ");
    println!("  OR  単独 k=0 : {}/{} = {:.1}%   多数決: {}/{} = {:.1}%",
        per_off_or[0], total, 100.0 * per_off_or[0] as f64 / total as f64,
        or_maj, total, 100.0 * or_maj as f64 / total as f64);
    println!("  AND 単独 k=0 : {}/{} = {:.1}%   多数決: {}/{} = {:.1}%",
        per_off_and[0], total, 100.0 * per_off_and[0] as f64 / total as f64,
        and_maj, total, 100.0 * and_maj as f64 / total as f64);

    println!("\n=== E152-法律-OUT-END ===");
}
