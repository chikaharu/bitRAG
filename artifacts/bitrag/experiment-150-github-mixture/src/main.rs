// E150-GitHubMixture: 逆向 (AND) segment tree
// 法律6 + Rust5 結合 → 8等分 → AND tree
// 期待: root = 法律と Rust の共通基盤 (ASCII 記号など) → 極小 or 0
//      上位ノードほど領域横断的、下位ノードほど領域固有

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

fn build_and_tree(segs: &[Bitmap]) -> Vec<Bitmap> {
    let mut nodes: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..NSEG { nodes[NSEG - 1 + i] = segs[i]; }
    for i in (0..NSEG - 1).rev() {
        nodes[i] = band(&nodes[2 * i + 1], &nodes[2 * i + 2]);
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
        format!("[t{}∩..∩t{}]", first, last)
    }
}

fn ascend_from(leaf_idx: usize) -> Vec<usize> {
    let mut path = vec![leaf_idx];
    let mut node = leaf_idx;
    while node > 0 {
        node = (node - 1) / 2;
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
    println!("=== E150-GitHubMixture-OUT-START 逆向 (AND) segment tree / 法律6 + Rust5 結合 8分割 ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];

    let mut corpus = String::new();
    println!("─── 入力ドキュメント (順序: 法律 → Rust) ───");
    for (id, name) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  法律 {:<8} chars={}", name, t.chars().count());
        corpus.push_str(&t);
        corpus.push('\n');
    }
    let law_end = corpus.chars().count();
    for r in &repos {
        let t = read_repo(r);
        println!("  Rust {:<10} chars={}", r, t.chars().count());
        corpus.push_str(&t);
        corpus.push('\n');
    }
    let total = corpus.chars().count();
    println!("  total chars = {} (法律 = {}, Rust = {})", total, law_end, total - law_end);
    println!();

    let (segs, sizes) = split_into_segments(&corpus, NSEG);
    let tree = build_and_tree(&segs);

    println!("─── 葉セグメント domain ───");
    let mut cum = 0usize;
    let mut domains = Vec::new();
    for i in 0..NSEG {
        let mid = cum + sizes[i] / 2;
        let domain = if mid < law_end { "法律" } else { "Rust" };
        domains.push(domain);
        println!("  t{} chars={} domain={}", i + 1, sizes[i], domain);
        cum += sizes[i];
    }
    println!();

    println!("─── 全ノード bitmap サイズ (AND-tree) ───");
    println!("{:<3} | {:<22} | {:>6} | depth", "idx", "label", "|B|");
    println!("{}", "─".repeat(50));
    for i in 0..TREE_NODES {
        let depth = ((i as u32) + 1).ilog2();
        println!("{:>3} | {:<22} | {:>6} | {}", i, label_node(i), pop_bm(&tree[i]), depth);
    }
    println!();

    let queries: Vec<(&str, &str, &str)> = vec![
        ("法律", "妥当(刑)",       "被告人を懲役三年に処する"),
        ("法律", "妥当(民)",       "原告の請求を棄却する"),
        ("法律", "妥当(商)",       "本件株主総会の決議を取り消す"),
        ("法律", "妥当(憲)",       "国民の権利及び義務"),
        ("Rust", "bore-like",     "fn local_proxy_connect(stream: TcpStream) -> Result<()>"),
        ("Rust", "absorb-like",   "fn rebase_commit(repo: &Repository, commit: &Commit)"),
        ("Rust", "htmlq-like",    "fn select(html: &str, selector: &str) -> Vec<Node>"),
        ("Rust", "starship-like", "fn render_module(context: &Context) -> Option<String>"),
        ("Rust", "xh-like",       "fn build_request(method: Method, url: Url) -> Request"),
        ("OOD",  "ramen",         "今日のラーメンは美味しい"),
        ("OOD",  "english",       "the quick brown fox jumps over the lazy dog"),
    ];

    println!("─── 葉スコア + ascending path (best_leaf → root) ───");
    for (domain, label, text) in &queries {
        let q = build_bitmap(text);
        let qsize = pop_bm(&q);
        let leaf_scores: Vec<(usize, u32)> = (0..NSEG).map(|i| {
            let idx = NSEG - 1 + i;
            (idx, pop_bm(&band(&tree[idx], &q)))
        }).collect();
        let &(best_idx, best_score) = leaf_scores.iter().max_by_key(|x| x.1).unwrap();
        let leaf_pos = best_idx - (NSEG - 1);
        let path = ascend_from(best_idx);
        let path_str: Vec<String> = path.iter().map(|&i| {
            let s = pop_bm(&band(&tree[i], &q));
            format!("{}({})", label_node(i), s)
        }).collect();
        let s_root = pop_bm(&band(&tree[0], &q));
        let rho = if s_root > 0 { best_score as f64 / s_root as f64 } else { f64::INFINITY };
        println!("  [{}/{:<14}] (|Q|={}) {}", domain, label, qsize, text);
        println!("    leaves: {}", leaf_scores.iter().enumerate()
            .map(|(k, (_, s))| format!("t{}({})={}", k+1, domains[k], s))
            .collect::<Vec<_>>().join(" "));
        println!("    best_leaf = {} ({}) score={}", label_node(best_idx), domains[leaf_pos], best_score);
        println!("    ascent: {}", path_str.join(" ↑ "));
        println!("    特異性比 ρ = s_leaf / s_root = {}/{} = {}",
                 best_score, s_root,
                 if rho.is_finite() { format!("{:.3}", rho) } else { "∞".to_string() });
    }
    println!();

    println!("─── BFS profile (全15ノードでの popcount(Q ∩ B_v)) ───");
    print!("{:<16}", "label");
    for i in 0..TREE_NODES { print!(" | {:>6}", label_node(i)); }
    println!();
    println!("{}", "─".repeat(16 + TREE_NODES * 9));
    for (domain, label, text) in &queries {
        let q = build_bitmap(text);
        let lab = format!("{}/{}", domain, label);
        print!("{:<16}", lab);
        for i in 0..TREE_NODES {
            print!(" | {:>6}", pop_bm(&band(&tree[i], &q)));
        }
        println!();
    }

    println!("\n=== E150-GitHubMixture-OUT-END ===");
}
