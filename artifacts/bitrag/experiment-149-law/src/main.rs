// E149-法律: dyadic segment tree of bitmaps (位置分割多解像度木)
//
// コーパス = 六法を結合 → char offset で 8 等分 (t1..t8)
// 完全二分木 (深さ3, 内部7, 葉8, 計15ノード) を heap 配列で構築
//   nodes[0]      = root (全コーパス OR)
//   nodes[1..3]   = depth1 (左半 / 右半)
//   nodes[3..7]   = depth2
//   nodes[7..15]  = leaves t1..t8
// 各ノード = 配下葉の bitmap OR
//
// クエリ Q の操作:
//   - greedy descent: 各内部ノードで left vs right の popcount(Q ∩ child) 大きい方へ
//   - BFS profile  : 全 15 ノードに対する popcount(Q ∩ node) を記録
//
// グローバル情報 = 上位ノード (粗い位置)
// ローカル情報   = 下位ノード (細かい位置 1/8)

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1; // 15

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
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

fn build_bitmap(text: &str) -> Bitmap {
    let chars: Vec<char> = text.chars().collect();
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}

fn split_into_segments(text: &str, k: usize) -> (Vec<Bitmap>, Vec<usize>) {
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
            for j in s..=e - N { set_bit(&mut b, nhm_u16(&chars[j..j + N])); }
        }
        bms.push(b);
    }
    (bms, sizes)
}

fn build_tree(segs: &[Bitmap]) -> Vec<Bitmap> {
    let mut nodes: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..NSEG { nodes[NSEG - 1 + i] = segs[i]; }
    for i in (0..NSEG - 1).rev() {
        nodes[i] = bor(&nodes[2 * i + 1], &nodes[2 * i + 2]);
    }
    nodes
}

// 葉のラベル: t1..t8
// 内部ノード: [t_a..t_b] の範囲表記
fn label_node(idx: usize) -> String {
    if idx >= NSEG - 1 {
        format!("t{}", idx - (NSEG - 1) + 1)
    } else {
        let depth = (idx as u32 + 1).ilog2() as usize;
        let level_size = NSEG / (1 << depth);
        let pos = idx + 1 - (1 << depth);
        let first = pos * level_size + 1;
        let last = first + level_size - 1;
        format!("[t{}..t{}]", first, last)
    }
}

fn route_greedy(tree: &[Bitmap], q: &Bitmap) -> Vec<usize> {
    let mut path = vec![0usize];
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1;
        let r = 2 * node + 2;
        let sl = pop_bm(&band(&tree[l], q));
        let sr = pop_bm(&band(&tree[r], q));
        node = if sl >= sr { l } else { r };
        path.push(node);
    }
    path
}

fn main() {
    println!("=== E149-法律-OUT-START dyadic segment tree / 六法結合 8分割 ===\n");

    let laws: Vec<&str> = vec!["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let names: Vec<&str> = vec!["憲法", "民法", "商法", "刑法", "民訴", "刑訴"];

    let mut corpus = String::new();
    println!("─── 入力ドキュメント ───");
    for (id, name) in laws.iter().zip(names.iter()) {
        let path = format!("../experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  {:<8} chars={}", name, t.chars().count());
        corpus.push_str(&t);
        corpus.push('\n');
    }
    println!("  total chars = {}", corpus.chars().count());
    println!();

    let (segs, sizes) = split_into_segments(&corpus, NSEG);

    println!("─── 葉セグメント t1..t8 (位置分割) ───");
    println!("{:<5} | {:>9} | {:>6}", "seg", "chars", "|B|");
    println!("{}", "─".repeat(28));
    for i in 0..NSEG {
        println!("t{:<4} | {:>9} | {:>6}", i + 1, sizes[i], pop_bm(&segs[i]));
    }
    println!();

    let tree = build_tree(&segs);

    println!("─── 全ノード bitmap サイズ ───");
    println!("{:<3} | {:<14} | {:>6} | depth", "idx", "label", "|B|");
    println!("{}", "─".repeat(40));
    for i in 0..TREE_NODES {
        let depth = ((i as u32) + 1).ilog2();
        println!("{:>3} | {:<14} | {:>6} | {}", i, label_node(i), pop_bm(&tree[i]), depth);
    }
    println!();

    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)",   "被告人を懲役三年に処する"),
        ("妥当(民)",   "原告の請求を棄却する"),
        ("妥当(商)",   "本件株主総会の決議を取り消す"),
        ("妥当(憲)",   "国民の権利及び義務"),
        ("妥当(民訴)", "訴訟費用は被告の負担とする"),
        ("妥当(刑訴)", "公訴を棄却する"),
        ("怪しい",     "被告人を懲役カレーに処する"),
        ("OOD",        "今日のラーメンは美味しい"),
    ];

    println!("─── greedy descent (root → 葉) ───");
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let qsize = pop_bm(&q);
        let path = route_greedy(&tree, &q);
        let path_str: Vec<String> = path.iter().map(|&i| {
            let s = pop_bm(&band(&tree[i], &q));
            format!("{}({})", label_node(i), s)
        }).collect();
        let leaf = *path.last().unwrap();
        println!("  [{:<10}] (|Q|={}) {}", label, qsize, text);
        println!("    path: {}", path_str.join(" → "));
        println!("    leaf: {}", label_node(leaf));
    }
    println!();

    println!("─── BFS profile (全15ノードでの popcount(Q ∩ B_v)) ───");
    print!("{:<12}", "label");
    for i in 0..TREE_NODES { print!(" | {:>6}", label_node(i)); }
    println!();
    println!("{}", "─".repeat(12 + TREE_NODES * 9));
    for (label, text) in &queries {
        let q = build_bitmap(text);
        print!("{:<12}", label);
        for i in 0..TREE_NODES {
            print!(" | {:>6}", pop_bm(&band(&tree[i], &q)));
        }
        println!();
    }

    println!("\n=== E149-法律-OUT-END ===");
}
