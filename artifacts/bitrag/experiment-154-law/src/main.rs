// E154-法律: ノード環状化 — コーパスを循環とみなす dyadic ensemble
//
// E153 との違い:
//   E153: 各オフセット k で body_len = n - offset を K 分割 → 末尾の offset 文字を捨てる
//         leaf 番号 [0, K-1] は線形 (leaf 0 と leaf K-1 は隣接ではない)
//   E154: コーパスを環状 (mod n) とみなす
//         seg_starts[i] = (offset + i*n/K) mod n
//         全オフセットで全 n 文字を使い切る (情報損失ゼロ)
//         leaf も circular: leaf K-1 と leaf 0 が隣接
//         seg が wrap する場合は chars[start..n] + chars[0..end-n] を連結して bitmap 構築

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

// 環状区間 [start, end) (end は n を超えうる) から bitmap を構築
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

// 環状一致判定: src_pos が [start, end) mod n に含まれるか
fn hit_wrap(src_pos: usize, start: usize, end: usize, n: usize) -> bool {
    if end <= n {
        src_pos >= start && src_pos < end
    } else {
        src_pos >= start || src_pos < end - n
    }
}

struct OffsetTree {
    seg_starts: Vec<usize>,  // mod n 済み
    seg_ends:   Vec<usize>,  // n を超えうる (wrap 表現)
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
        let e_len = if i == k - 1 { n - i * seg_w } else { seg_w }; // 最終 leaf は剰余を吸収
        let e = s + e_len; // wrap 表現 (n を超えうる)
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

fn best_leaf_and(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&tree[NSEG - 1 + i], q));
        if s > best.1 { best = (i, s); }
    }
    best.0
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

fn dyadic_offsets(seg_w: usize, k: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(k);
    v.push(0);
    for d in 1..k { v.push(seg_w >> (k - d)); }
    v
}

fn main() {
    println!("=== E154-法律-OUT-START ノード環状化 dyadic ensemble (wrap-around) ===\n");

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
    let offsets = dyadic_offsets(seg_w, K_OFFSETS);
    println!("  total = {}, seg_w = {}, K = {} (環状 dyadic)", n, seg_w, K_OFFSETS);
    println!("  dyadic offsets = {:?}\n", offsets);

    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for &off in &offsets {
        otrees.push(build_offset_tree_circ(&chars, NSEG, off));
    }

    println!("─── オフセットごとの環状セグメント (start..end mod {}, wrap=*) ───", n);
    print!("  off#         |");
    for i in 0..NSEG { print!(" t{:<14}", i + 1); }
    println!();
    for (k, ot) in otrees.iter().enumerate() {
        let label = if k == 0 { "0".to_string() } else { format!("seg_w/2^{}", K_OFFSETS - k) };
        print!("  k={} ({:<8}) |", k, label);
        for i in 0..NSEG {
            let wrap_mark = if ot.seg_ends[i] > n { "*" } else { " " };
            print!(" {:>6}..{:<6}{} ", ot.seg_starts[i], ot.seg_ends[i] % (2*n).max(1), wrap_mark);
        }
        println!();
    }
    println!();

    println!("─── 各オフセットの leaf popcount (環状) ───");
    print!("  off#         |");
    for i in 0..NSEG { print!(" t{:<6}", i + 1); }
    println!();
    for (k, ot) in otrees.iter().enumerate() {
        print!("  k={:<11} |", k);
        for i in 0..NSEG {
            print!(" {:<7}", pop_bm(&ot.or_tree[NSEG - 1 + i]));
        }
        println!();
    }
    println!();

    let queries = extract_queries(&chars, NSEG, 2, 40);
    println!("─── 動的抽出クエリ ({} 件) ───", queries.len());
    for (gold0, src_pos, q) in &queries {
        let preview: String = q.chars().take(28).collect();
        println!("  src_pos={:>7} (offset=0 では t{}) 「{}…」", src_pos, gold0 + 1, preview);
    }
    println!();

    println!("─── 評価 (環状 hit 判定) ───");
    print!("  src_pos  |");
    for k in 0..K_OFFSETS { print!(" k={:<2}", k); }
    println!(" | OR_hits AND_hits | OR_maj AND_maj");
    println!("  {}", "─".repeat(82));

    let mut per_off_or  = vec![0u32; K_OFFSETS];
    let mut per_off_and = vec![0u32; K_OFFSETS];
    let mut or_hit_dist:  Vec<u32> = vec![0; K_OFFSETS + 1];
    let mut and_hit_dist: Vec<u32> = vec![0; K_OFFSETS + 1];
    let mut or_maj  = 0u32;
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
            let hit_or  = hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n);
            let hit_and = hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n);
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

    println!("─── per-offset 一致率 (環状 dyadic スケール別) ───");
    println!("  {:<6} {:<10} | {:>10} {:>10}", "k", "scale", "OR", "AND");
    for k in 0..K_OFFSETS {
        let label = if k == 0 { "0".to_string() } else { format!("seg_w/2^{}", K_OFFSETS - k) };
        println!("  k={:<3} {:<10} | {:>4}/{:<4} {:>4}/{:<4}",
            k, label, per_off_or[k], total, per_off_and[k], total);
    }
    let or_avg = per_off_or.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let and_avg = per_off_and.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    println!("  平均一致率 OR={:.1}%  AND={:.1}%\n", or_avg, and_avg);

    println!("─── ensemble: hit 数分布 ───");
    println!("  hits | OR  AND");
    for h in 0..=K_OFFSETS {
        println!("  {:>4} | {:>3}  {:>3}", h, or_hit_dist[h], and_hit_dist[h]);
    }
    println!("\n─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    println!("  OR-tree  : {}/{} = {:.1}%", or_maj, total, 100.0 * or_maj as f64 / total as f64);
    println!("  AND-tree : {}/{} = {:.1}%", and_maj, total, 100.0 * and_maj as f64 / total as f64);

    println!("\n─── 比較: E152 線形 / E153 dyadic / E154 環状dyadic (多数決) ───");
    println!("  E152 線形    OR=87.5%  AND=100.0%");
    println!("  E153 dyadic  OR=87.5%  AND= 93.8%");
    println!("  E154 環状dy  OR={:.1}%  AND={:.1}%",
        100.0 * or_maj as f64 / total as f64,
        100.0 * and_maj as f64 / total as f64);

    println!("\n=== E154-法律-OUT-END ===");
}
