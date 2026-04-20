// E148-GitHubRust: bit-IG 決定木で 5 Rust リポジトリを分割統治
//
// 各リポジトリを 1 クラスとして扱い、リポ内の全 .rs を結合してから
// 4-char n-gram FNV-1a で 65536-bit bitmap 化。E148-法律 と同一アルゴリズム。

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
    if n <= 1 || depth >= 32 { return Node::Leaf(class_mask); }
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
    Node::Inner {
        bit: k,
        ig_ppm: best_ig,
        left:  Box::new(build_tree(class_mask &  has_class[k as usize], has_class, depth + 1)),
        right: Box::new(build_tree(class_mask & !has_class[k as usize], has_class, depth + 1)),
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
        Node::Inner { bit, left, right, .. } =>
            if get_bit(q, *bit) { route(left, q) } else { route(right, q) },
    }
}

fn route_path(node: &Node, q: &Bitmap) -> String {
    match node {
        Node::Leaf(_) => "leaf".to_string(),
        Node::Inner { bit, left, right, .. } => {
            if get_bit(q, *bit) { format!("[{}=T] → {}", bit, route_path(left, q)) }
            else                { format!("[{}=F] → {}", bit, route_path(right, q)) }
        }
    }
}

fn count_inner(node: &Node) -> usize {
    match node { Node::Leaf(_) => 0,
        Node::Inner { left, right, .. } => 1 + count_inner(left) + count_inner(right) }
}
fn max_depth(node: &Node) -> usize {
    match node { Node::Leaf(_) => 0,
        Node::Inner { left, right, .. } => 1 + max_depth(left).max(max_depth(right)) }
}

fn read_repo(repo: &str) -> String {
    let dir = format!("../experiment-36/github_corpus/{}", repo);
    let mut s = String::new();
    let mut entries: Vec<_> = fs::read_dir(&dir).unwrap_or_else(|_| panic!("read_dir {}", dir))
        .filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
        }
    }
    s
}

fn main() {
    println!("=== E148-GitHubRust-OUT-START bit-IG 決定木 / 5 Rust repo ===\n");

    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];
    let names: Vec<String> = repos.iter().map(|r| r.to_string()).collect();
    let bitmaps: Vec<Bitmap> = repos.iter().map(|r| build_bitmap(&read_repo(r))).collect();

    println!("─── repo bitmap サイズ ───");
    println!("{:<12} | {:>6}", "repo", "|L|");
    println!("{}", "─".repeat(24));
    for (i, r) in repos.iter().enumerate() {
        println!("{:<12} | {:>6}", r, pop_bm(&bitmaps[i]));
    }
    println!();

    let mut has_class = vec![0u32; UNIVERSE as usize];
    for k in 0..UNIVERSE as usize {
        for (i, b) in bitmaps.iter().enumerate() {
            if get_bit(b, k as u16) { has_class[k] |= 1u32 << i; }
        }
    }

    let class_mask = (1u32 << repos.len()) - 1;
    let tree = build_tree(class_mask, &has_class, 0);

    println!("─── bit-IG 決定木 ───");
    print_tree(&tree, &names, "", "");
    println!();
    println!("  内部ノード数 = {}, 最大深さ = {} (理論下界 ⌈log2 5⌉ = 3)",
             count_inner(&tree), max_depth(&tree));
    println!();

    let queries: Vec<(&str, &str)> = vec![
        ("bore-like",     "fn local_proxy_connect(stream: TcpStream) -> Result<()>"),
        ("absorb-like",   "fn rebase_commit(repo: &Repository, commit: &Commit) -> Result<()>"),
        ("htmlq-like",    "fn select(html: &str, selector: &str) -> Vec<Node>"),
        ("starship-like", "fn render_module(context: &Context) -> Option<String>"),
        ("xh-like",       "fn build_request(method: Method, url: Url, body: Body) -> Request"),
        ("OOD-jp",        "被告人を懲役三年に処する"),
        ("generic-rs",    "use std::io; fn main() { println!(\"hello\"); }"),
    ];

    println!("─── クエリルーティング (root → 葉) ───");
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let path = route_path(&tree, &q);
        let leaf = route(&tree, &q);
        let leaf_names: Vec<&str> = (0..names.len())
            .filter(|i| leaf & (1u32 << i) != 0)
            .map(|i| names[i].as_str()).collect();
        println!("  [{:<14}] {}", label, text);
        println!("    path: {}", path);
        println!("    leaf: [{}]", leaf_names.join(", "));
    }

    println!("\n=== E148-GitHubRust-OUT-END ===");
}
