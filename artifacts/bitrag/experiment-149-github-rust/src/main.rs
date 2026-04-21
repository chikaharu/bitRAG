// E149-GitHubRust: dyadic segment tree of bitmaps
//
// コーパス = 5 Rust リポジトリの全 .rs を結合 → char offset で 8 等分

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;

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

fn label_node(idx: usize) -> String {
    if idx >= NSEG - 1 { format!("t{}", idx - (NSEG - 1) + 1) }
    else {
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

fn main() {
    println!("=== E149-GitHubRust-OUT-START dyadic segment tree / 5 repo 結合 8分割 ===\n");

    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut corpus = String::new();
    println!("─── 入力リポジトリ ───");
    for r in &repos {
        let t = read_repo(r);
        println!("  {:<12} chars={}", r, t.chars().count());
        corpus.push_str(&t);
        corpus.push('\n');
    }
    println!("  total chars = {}", corpus.chars().count());
    println!();

    let (segs, sizes) = split_into_segments(&corpus, NSEG);

    println!("─── 葉セグメント t1..t8 ───");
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
        ("bore-like",     "fn local_proxy_connect(stream: TcpStream) -> Result<()>"),
        ("absorb-like",   "fn rebase_commit(repo: &Repository, commit: &Commit) -> Result<()>"),
        ("htmlq-like",    "fn select(html: &str, selector: &str) -> Vec<Node>"),
        ("starship-like", "fn render_module(context: &Context) -> Option<String>"),
        ("xh-like",       "fn build_request(method: Method, url: Url, body: Body) -> Request"),
        ("OOD-jp",        "被告人を懲役三年に処する"),
        ("generic-rs",    "use std::io; fn main() { println!(\"hello\"); }"),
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
        println!("  [{:<14}] (|Q|={}) {}", label, qsize, text);
        println!("    path: {}", path_str.join(" → "));
        println!("    leaf: {}", label_node(leaf));
    }
    println!();

    println!("─── BFS profile (全15ノードでの popcount(Q ∩ B_v)) ───");
    print!("{:<14}", "label");
    for i in 0..TREE_NODES { print!(" | {:>6}", label_node(i)); }
    println!();
    println!("{}", "─".repeat(14 + TREE_NODES * 9));
    for (label, text) in &queries {
        let q = build_bitmap(text);
        print!("{:<14}", label);
        for i in 0..TREE_NODES {
            print!(" | {:>6}", pop_bm(&band(&tree[i], &q)));
        }
        println!();
    }

    println!("\n=== E149-GitHubRust-OUT-END ===");
}
