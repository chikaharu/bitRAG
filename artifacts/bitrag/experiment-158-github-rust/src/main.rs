// E158-GitHubRust: クエリインサートノイズ耐性 1000件評価
//
// E155 (K=7 dyadic 対蹠除外) を基盤に、クエリ文字列にランダムな文字を
// 挿入したノイズクエリで ensemble の耐性を測る。
// ノイズ量 = {0, 2, 5, 10, 20} 文字 (挿入位置はランダム)。
// 1000 件でのOR/AND 多数決一致率を全金 (100%) 目標で評価する。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 7;
const N_QUERIES: usize = 1000;
const QLEN: usize = 40;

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
    let mut or_tree:  Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..k { or_tree[k - 1 + i] = segs[i]; and_tree[k - 1 + i] = segs[i]; }
    for i in (0..k - 1).rev() {
        or_tree[i]  = bor(&or_tree[2*i+1],  &or_tree[2*i+2]);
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

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w >> 7, seg_w >> 6, seg_w >> 5, seg_w >> 4, seg_w >> 3, seg_w >> 2]
}

// 線形合同法による再現性ある乱数列 (seed 固定)
struct Lcg { state: u64 }
impl Lcg {
    fn new(seed: u64) -> Self { Lcg { state: seed } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
    fn next_usize(&mut self, n: usize) -> usize { (self.next() as usize) % n }
    fn next_char(&mut self) -> char {
        // 印字可能 ASCII 0x20..=0x7e からランダムに1文字
        let v = 0x20u8 + (self.next() % 0x5f) as u8;
        v as char
    }
}

fn insert_noise(chars: &[char], n_noise: usize, rng: &mut Lcg) -> Vec<char> {
    let mut v: Vec<char> = chars.to_vec();
    for _ in 0..n_noise {
        let pos = if v.is_empty() { 0 } else { rng.next_usize(v.len() + 1) };
        v.insert(pos, rng.next_char());
    }
    v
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

fn evaluate(
    otrees: &[OffsetTree],
    query_samples: &[(usize, Vec<char>)],  // (src_pos, clean_chars)
    n_noise: usize,
    n_corpus: usize,
    rng: &mut Lcg,
) -> (u32, u32, u32) {  // (total, or_maj, and_maj)
    let majority = K_OFFSETS / 2 + 1;
    let total = query_samples.len() as u32;
    let mut or_maj = 0u32;
    let mut and_maj = 0u32;

    for (src_pos, clean) in query_samples {
        let noisy = if n_noise == 0 {
            clean.clone()
        } else {
            insert_noise(clean, n_noise, rng)
        };
        let qbm = build_bitmap(&noisy);
        let mut or_h = 0u32;
        let mut and_h = 0u32;
        for ot in otrees {
            let pr_or  = route_greedy(&ot.or_tree, &qbm);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm);
            if hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n_corpus) { or_h  += 1; }
            if hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n_corpus) { and_h += 1; }
        }
        if or_h  as usize >= majority { or_maj  += 1; }
        if and_h as usize >= majority { and_maj += 1; }
    }
    (total, or_maj, and_maj)
}

fn main() {
    println!("=== E158-GitHubRust-OUT-START クエリインサートノイズ耐性 1000件 ===\n");

    // ── コーパス読み込み ──
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for r in &repos {
        let t = read_repo(r);
        println!("  {:<12} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total = {}, seg_w = {}, K = {} (対蹠除外 dyadic)", n, seg_w, K_OFFSETS);
    println!("  offsets = {:?}\n", offsets);

    // ── ensemble 構築 ──
    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for &off in &offsets { otrees.push(build_offset_tree_circ(&chars, NSEG, off)); }

    // ── 1000 件クエリサンプリング ──
    let mut rng = Lcg::new(0xdeadbeef42u64);
    let mut samples: Vec<(usize, Vec<char>)> = Vec::with_capacity(N_QUERIES);
    while samples.len() < N_QUERIES {
        let src = rng.next_usize(n.saturating_sub(QLEN));
        let end = (src + QLEN).min(n);
        if end - src < N + 2 { continue; }
        let clean: Vec<char> = chars[src..end].to_vec();
        samples.push((src, clean));
    }
    println!("─── サンプル ───");
    println!("  クエリ数 = {}, qlen = {}", N_QUERIES, QLEN);
    println!("  seed = 0xdeadbeef42 (LCG, 再現性あり)\n");

    // ── ノイズ量別評価 ──
    let noise_levels: &[usize] = &[0, 2, 5, 10, 20];
    println!("─── ノイズ量別 多数決一致率 (OR / AND, 閾値 ≧{}/{}) ───",
        K_OFFSETS / 2 + 1, K_OFFSETS);
    println!("  {:>8} | {:>10} {:>10} | {:>10} {:>10} | {:>6} {:>6}",
        "ノイズ数", "OR hit", "OR%", "AND hit", "AND%", "全金OR", "全金AND");
    println!("  {}", "─".repeat(72));

    let mut results: Vec<(usize, u32, f64, u32, f64)> = Vec::new();
    for &noise in noise_levels {
        let mut rng2 = Lcg::new(0xc0ffee00u64 + noise as u64);
        let (total, or_maj, and_maj) = evaluate(&otrees, &samples, noise, n, &mut rng2);
        let or_pct  = 100.0 * or_maj  as f64 / total as f64;
        let and_pct = 100.0 * and_maj as f64 / total as f64;
        let or_gold  = if (or_pct  - 100.0).abs() < 1e-9 { "✓全金" } else { "×" };
        let and_gold = if (and_pct - 100.0).abs() < 1e-9 { "✓全金" } else { "×" };
        println!("  {:>8} | {:>10} {:>9.1}% | {:>10} {:>9.1}% | {:>6} {:>6}",
            noise, or_maj, or_pct, and_maj, and_pct, or_gold, and_gold);
        results.push((noise, or_maj, or_pct, and_maj, and_pct));
    }

    // ── 詳細: ノイズ 0件の最初の20件をサンプル表示 ──
    println!("\n─── 詳細サンプル (ノイズ 0件, 最初の 20 件) ───");
    let majority = K_OFFSETS / 2 + 1;
    println!("  src_pos  | OR/K AND/K | OR_maj AND_maj | クエリ冒頭");
    println!("  {}", "─".repeat(70));
    for (src_pos, clean) in samples.iter().take(20) {
        let qbm = build_bitmap(clean);
        let mut or_h = 0u32; let mut and_h = 0u32;
        for ot in &otrees {
            let pr_or  = route_greedy(&ot.or_tree, &qbm);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm);
            if hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n) { or_h  += 1; }
            if hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n) { and_h += 1; }
        }
        let preview: String = clean.iter().take(24).collect::<String>().replace('\n', "↵");
        println!("  {:>7}  | {:>2}/{} {:>2}/{} | {} {}       | 「{}」",
            src_pos, or_h, K_OFFSETS, and_h, K_OFFSETS,
            if or_h  as usize >= majority {"✓"} else {"✗"},
            if and_h as usize >= majority {"✓"} else {"✗"},
            preview);
    }

    // ── 劣化ポイント分析 ──
    println!("\n─── 対蹠ノイズ仮説との対応 ───");
    let (n0, or0, and0) = {
        let r = &results[0];
        (r.0, r.2, r.4)
    };
    println!("  ノイズ 0件ベース: OR={:.1}%  AND={:.1}%", or0, and0);
    for r in &results[1..] {
        let or_drop  = or0  - r.2;
        let and_drop = and0 - r.4;
        println!("  ノイズ {:>2}件: OR {:.1}%  AND {:.1}%  (OR劣化 {:.1}pt / AND劣化 {:.1}pt)",
            r.0, r.2, r.4, or_drop, and_drop);
    }

    // ── AND vs OR 耐性比較 ──
    println!("\n─── AND-tree vs OR-tree 耐性比較 ───");
    println!("  AND-tree は n-gram 積集合のため、ノイズ追加 n-gram が既存ビットと");
    println!("  衝突しない限り popcount が増加 → AND 結果は変化しにくい");
    println!("  OR-tree  は n-gram 和集合のため、ノイズ追加 n-gram でビットが立ち");
    println!("  他の leaf への誤誘導が起きやすい → ノイズに対してより脆弱な傾向");

    println!("\n=== E158-GitHubRust-OUT-END ===");
}
