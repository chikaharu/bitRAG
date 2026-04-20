// E148-法律: bit-IG 決定木で六法を分割統治
//
// アルゴリズム:
//   各 hash bit k について「class_mask を bit k 保有/非保有で二分」したときの
//   情報利得 IG(k) = n·log2(n) - l·log2(l) - r·log2(r)  (一様クラス事前分布)
//   を計算。最大 IG の bit を選びその bit で再帰的に分割。
//
// 葉に1クラス残るまで再帰 (六法なら最大深さ 5)。
// クエリ Q は build_bitmap で 65536 bit に潰し、
// 各内部ノードで bit テスト → 葉到達でクラス判定。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const UNIVERSE: u32 = 65536;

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
#[inline] fn get_bit(b: &Bitmap, h: u16) -> bool { (b[(h >> 6) as usize] >> (h & 63)) & 1 == 1 }

fn build_bitmap(text: &str) -> Bitmap {
    let chars: Vec<char> = text.chars().collect();
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}

fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }

fn log2_ppm(x: u32) -> u64 {
    if x == 0 { return 0; }
    ((x as f64).log2() * 1_000_000.0) as u64
}

enum Node {
    Leaf(u32),
    Inner { bit: u16, ig_ppm: u64, left: Box<Node>, right: Box<Node> },
}

fn build_tree(class_mask: u32, has_class: &[u32], depth: usize) -> Node {
    let n = class_mask.count_ones();
    if n <= 1 { return Node::Leaf(class_mask); }
    if depth >= 32 { return Node::Leaf(class_mask); }
    let parent_score = (n as u64) * log2_ppm(n);
    let mut best_bit: i32 = -1;
    let mut best_ig: u64 = 0;
    for k in 0..UNIVERSE { let k = k as u16;
        let h = has_class[k as usize] & class_mask;
        let l = h.count_ones();
        let r = n - l;
        if l == 0 || r == 0 { continue; }
        let child_score = (l as u64) * log2_ppm(l) + (r as u64) * log2_ppm(r);
        let ig = parent_score.saturating_sub(child_score);
        if best_bit < 0 || ig > best_ig {
            best_bit = k as i32;
            best_ig = ig;
        }
    }
    if best_bit < 0 { return Node::Leaf(class_mask); }
    let k = best_bit as u16;
    let left_mask = class_mask & has_class[k as usize];
    let right_mask = class_mask & !has_class[k as usize];
    Node::Inner {
        bit: k,
        ig_ppm: best_ig,
        left: Box::new(build_tree(left_mask, has_class, depth + 1)),
        right: Box::new(build_tree(right_mask, has_class, depth + 1)),
    }
}

fn print_tree(node: &Node, names: &[String], prefix: &str, branch: &str) {
    match node {
        Node::Leaf(mask) => {
            let cs: Vec<&str> = (0..32).filter(|i| mask & (1 << i) != 0)
                .map(|i| names[i].as_str()).collect();
            println!("{}{}Leaf [{}]", prefix, branch, cs.join(", "));
        }
        Node::Inner { bit, ig_ppm, left, right } => {
            println!("{}{}bit={:5}  IG={:.4}", prefix, branch, bit, *ig_ppm as f64 / 1_000_000.0);
            let new_prefix = format!("{}{}", prefix,
                if branch.is_empty() { "" }
                else if branch.contains("├") { "│   " } else { "    " });
            print_tree(left,  names, &new_prefix, "├T─ ");
            print_tree(right, names, &new_prefix, "└F─ ");
        }
    }
}

fn route(node: &Node, q: &Bitmap) -> u32 {
    match node {
        Node::Leaf(mask) => *mask,
        Node::Inner { bit, left, right, .. } => {
            if get_bit(q, *bit) { route(left, q) } else { route(right, q) }
        }
    }
}

fn route_path(node: &Node, q: &Bitmap) -> String {
    match node {
        Node::Leaf(_) => "leaf".to_string(),
        Node::Inner { bit, left, right, .. } => {
            if get_bit(q, *bit) {
                format!("[{}=T] → {}", bit, route_path(left, q))
            } else {
                format!("[{}=F] → {}", bit, route_path(right, q))
            }
        }
    }
}

fn count_inner(node: &Node) -> usize {
    match node {
        Node::Leaf(_) => 0,
        Node::Inner { left, right, .. } => 1 + count_inner(left) + count_inner(right),
    }
}

fn max_depth(node: &Node) -> usize {
    match node {
        Node::Leaf(_) => 0,
        Node::Inner { left, right, .. } => 1 + max_depth(left).max(max_depth(right)),
    }
}

fn main() {
    println!("=== E148-法律-OUT-START bit-IG 決定木 / 六法 ===\n");

    let classes: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];
    let names: Vec<String> = classes.iter().map(|(_, n)| n.to_string()).collect();
    let bitmaps: Vec<Bitmap> = classes.iter().map(|(id, _)| {
        let path = format!("../experiment-135/data/{}.txt", id);
        build_bitmap(&fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path)))
    }).collect();

    println!("─── クラス bitmap サイズ ───");
    println!("{:<8} | {:>6}", "クラス", "|L|");
    println!("{}", "─".repeat(20));
    for (i, (_, n)) in classes.iter().enumerate() {
        println!("{:<8} | {:>6}", n, pop_bm(&bitmaps[i]));
    }
    println!();

    let mut has_class = vec![0u32; UNIVERSE as usize];
    for k in 0..UNIVERSE as usize {
        for (i, b) in bitmaps.iter().enumerate() {
            if get_bit(b, k as u16) { has_class[k] |= 1u32 << i; }
        }
    }

    let class_mask = (1u32 << classes.len()) - 1;
    let tree = build_tree(class_mask, &has_class, 0);

    println!("─── bit-IG 決定木 ───");
    print_tree(&tree, &names, "", "");
    println!();
    println!("  内部ノード数 = {}, 最大深さ = {} (理論下界 ⌈log2 6⌉ = 3)",
             count_inner(&tree), max_depth(&tree));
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

    println!("─── クエリルーティング (root → 葉) ───");
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let path = route_path(&tree, &q);
        let leaf = route(&tree, &q);
        let leaf_names: Vec<&str> = (0..names.len())
            .filter(|i| leaf & (1u32 << i) != 0)
            .map(|i| names[i].as_str()).collect();
        println!("  [{:<10}] {}", label, text);
        println!("    path: {}", path);
        println!("    leaf: [{}]", leaf_names.join(", "));
    }

    println!("\n=== E148-法律-OUT-END ===");
}
