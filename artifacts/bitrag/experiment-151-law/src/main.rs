// E151-法律: 動的クエリ生成 + 分割統治シフト混合ハッシュ
//
// 目的:
//   (1) ハードコードクエリ廃止: コーパス各セグメント中央付近からスライディング窓抽出
//   (2) ハッシュ衝突緩和: nhm_u16 出力に多階層 rotate を適用 (奇素数 3,5,1,1)
//   (3) 比較: 生 nhm vs 混合 nhm で領域分類一致率
//
// シフト混合 mix_diffuse_u16:
//   d=0, L=16, s=3   (16bit 全体 rotate)
//   d=1, L= 8, s=5   (上下 8bit 内で個別 rotate)
//   d=2, L= 4, s=1   (4bit ブロック内 rotate)
//   d=3, L= 2, s=1   (隣接 bit swap)
// 全工程は可逆置換 → bijection、popcount 不変、衝突数同じだが
// 入力分布の偏りを bit 全域へ拡散させる

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;

type Bitmap = [u64; WORDS];

// --- ハッシュ ---
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

// 16bit を block_size 単位の小ブロックに分け各ブロックを shift bit rotate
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

// --- bitmap ops ---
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

fn split_into_segments_with(text: &str, k: usize, hash: fn(&[char]) -> u16) -> Vec<Bitmap> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut bms = Vec::with_capacity(k);
    for i in 0..k {
        let s = i * n / k;
        let e = ((i + 1) * n / k).min(n);
        let mut b = [0u64; WORDS];
        if e > s + N - 1 {
            for j in s..=e - N { set_bit(&mut b, hash(&chars[j..j + N])); }
        }
        bms.push(b);
    }
    bms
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

// --- 動的クエリ抽出 ---
// 各セグメントの中央付近から qlen 文字のスライディング窓を k_per_seg 個取得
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

fn main() {
    println!("=== E151-法律-OUT-START 動的クエリ + シフト混合ハッシュ / 六法 8分割 ===\n");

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
    println!("  total chars = {}\n", corpus.chars().count());

    // --- シフト混合の自己診断 ---
    println!("─── シフト混合 mix_diffuse_u16 自己診断 ───");
    let samples: Vec<u16> = vec![0x0000, 0x0001, 0x00ff, 0xff00, 0x5555, 0xaaaa, 0xffff, 0x1234];
    println!("  {:<8} → {:<8}", "input", "mixed");
    for &s in &samples {
        println!("  0x{:04x}   → 0x{:04x}", s, mix_diffuse_u16(s));
    }
    // bijection 確認
    let mut seen = vec![false; 65536];
    let mut dup = 0;
    for x in 0u32..=0xffff {
        let y = mix_diffuse_u16(x as u16) as usize;
        if seen[y] { dup += 1; } else { seen[y] = true; }
    }
    println!("  bijection check: 全65536入力中 重複={}, 全射={}\n", dup, seen.iter().filter(|&&b| b).count());

    // --- 両ハッシュで segments + tree 構築 ---
    let segs_raw = split_into_segments_with(&corpus, NSEG, nhm_u16);
    let segs_mix = split_into_segments_with(&corpus, NSEG, nhm_mixed);
    let or_raw = build_or_tree(&segs_raw);
    let or_mix = build_or_tree(&segs_mix);
    let and_raw = build_and_tree(&segs_raw);
    let and_mix = build_and_tree(&segs_mix);

    println!("─── ノードサイズ比較 (raw vs mixed) ───");
    println!("{:<3} | {:>8} {:>8} | {:>8} {:>8}", "idx", "OR.raw", "OR.mix", "AND.raw", "AND.mix");
    println!("{}", "─".repeat(48));
    for i in 0..TREE_NODES {
        println!("{:>3} | {:>8} {:>8} | {:>8} {:>8}",
            i, pop_bm(&or_raw[i]), pop_bm(&or_mix[i]),
            pop_bm(&and_raw[i]), pop_bm(&and_mix[i]));
    }
    println!();

    // --- 動的クエリ抽出 ---
    let queries = extract_queries(&corpus, NSEG, 2, 40);
    println!("─── 動的抽出クエリ ({} 件、各セグメント中央付近 ±オフセット) ───", queries.len());
    for (gold_seg, q) in &queries {
        let preview: String = q.chars().take(30).collect();
        println!("  正解=t{}  「{}…」", gold_seg + 1, preview);
    }
    println!();

    // --- 評価 ---
    println!("─── 評価: OR-tree greedy descent + AND-tree best_leaf ───");
    println!("{:<5} | {:>6} | {:>6} {:>6} | {:>6} {:>6}",
        "gold", "len", "OR.raw", "OR.mix", "AND.raw", "AND.mix");
    println!("{}", "─".repeat(48));
    let mut acc = [0u32; 4]; // OR.raw, OR.mix, AND.raw, AND.mix
    let total = queries.len() as u32;
    for (gold, q) in &queries {
        let q_raw = build_bitmap_with(q, nhm_u16);
        let q_mix = build_bitmap_with(q, nhm_mixed);
        let or_r = route_greedy(&or_raw, &q_raw);
        let or_m = route_greedy(&or_mix, &q_mix);
        let (and_r, _, _) = best_leaf_and(&and_raw, &q_raw);
        let (and_m, _, _) = best_leaf_and(&and_mix, &q_mix);
        if or_r == *gold { acc[0] += 1; }
        if or_m == *gold { acc[1] += 1; }
        if and_r == *gold { acc[2] += 1; }
        if and_m == *gold { acc[3] += 1; }
        println!("  t{}  | {:>6} | t{}({}) t{}({}) | t{}({}) t{}({})",
            gold + 1, q.chars().count(),
            or_r + 1, if or_r == *gold {"✓"} else {"✗"},
            or_m + 1, if or_m == *gold {"✓"} else {"✗"},
            and_r + 1, if and_r == *gold {"✓"} else {"✗"},
            and_m + 1, if and_m == *gold {"✓"} else {"✗"});
    }
    println!();
    println!("─── 領域分類一致率 (best_leaf == 抽出元セグメント) ───");
    println!("  OR-tree  raw : {:>2}/{} = {:.1}%", acc[0], total, 100.0 * acc[0] as f64 / total as f64);
    println!("  OR-tree  mix : {:>2}/{} = {:.1}%", acc[1], total, 100.0 * acc[1] as f64 / total as f64);
    println!("  AND-tree raw : {:>2}/{} = {:.1}%", acc[2], total, 100.0 * acc[2] as f64 / total as f64);
    println!("  AND-tree mix : {:>2}/{} = {:.1}%", acc[3], total, 100.0 * acc[3] as f64 / total as f64);

    // --- AND-tree 特異性比 ρ も raw/mix で比較 ---
    println!("\n─── AND-tree 特異性比 ρ = s_leaf / s_root ───");
    println!("{:<5} | {:>10} | {:>10}", "gold", "raw ρ", "mix ρ");
    let mut sum_rho_raw = 0.0; let mut sum_rho_mix = 0.0; let mut cnt = 0;
    for (gold, q) in &queries {
        let q_raw = build_bitmap_with(q, nhm_u16);
        let q_mix = build_bitmap_with(q, nhm_mixed);
        let (_, sl_r, sr_r) = best_leaf_and(&and_raw, &q_raw);
        let (_, sl_m, sr_m) = best_leaf_and(&and_mix, &q_mix);
        let rho_r = if sr_r > 0 { sl_r as f64 / sr_r as f64 } else { f64::INFINITY };
        let rho_m = if sr_m > 0 { sl_m as f64 / sr_m as f64 } else { f64::INFINITY };
        let f = |x: f64| if x.is_finite() { format!("{:.2}", x) } else { "∞".to_string() };
        println!("  t{}  | {:>10} | {:>10}", gold + 1, f(rho_r), f(rho_m));
        if rho_r.is_finite() { sum_rho_raw += rho_r; cnt += 1; }
        if rho_m.is_finite() { sum_rho_mix += rho_m; }
    }
    if cnt > 0 {
        println!("  平均(有限) raw={:.2}  mix={:.2}", sum_rho_raw / cnt as f64, sum_rho_mix / cnt as f64);
    }

    println!("\n=== E151-法律-OUT-END ===");
}
