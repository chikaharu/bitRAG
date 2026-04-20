// E148-GitHubMixture: bit-IG 決定木で「六法 (6) + Rust リポ (5) = 11 クラス」を分割統治
//
// 関心: root bit が 1 本で「日本語法律」と「Rust コード」の言語境界を割れるか?
// 文字分布が完全に異なるため、ほぼ自明に分離されることを定量検証する。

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
    println!("=== E148-GitHubMixture-OUT-START bit-IG 決定木 / 法律6 + Rust5 = 11 クラス ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];
    let repos: Vec<&str> = vec!["bore", "git-absorb", "htmlq", "starship", "xh"];

    let mut names: Vec<String> = laws.iter().map(|(_, n)| n.to_string()).collect();
    let mut domains: Vec<&str> = vec!["法律"; laws.len()];
    let mut bitmaps: Vec<Bitmap> = laws.iter().map(|(id, _)| {
        let path = format!("../experiment-135/data/{}.txt", id);
        build_bitmap(&fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path)))
    }).collect();
    for r in &repos {
        names.push(r.to_string());
        domains.push("Rust");
        bitmaps.push(build_bitmap(&read_repo(r)));
    }

    let n_classes = names.len();
    let n_laws = laws.len();

    println!("─── クラス bitmap サイズ ───");
    println!("{:<12} | {:<6} | {:>6}", "クラス", "domain", "|L|");
    println!("{}", "─".repeat(32));
    for i in 0..n_classes {
        println!("{:<12} | {:<6} | {:>6}", names[i], domains[i], pop_bm(&bitmaps[i]));
    }
    println!();

    let mut has_class = vec![0u32; UNIVERSE as usize];
    for k in 0..UNIVERSE as usize {
        for (i, b) in bitmaps.iter().enumerate() {
            if get_bit(b, k as u16) { has_class[k] |= 1u32 << i; }
        }
    }

    let class_mask = (1u32 << n_classes) - 1;
    let tree = build_tree(class_mask, &has_class, 0);

    println!("─── bit-IG 決定木 ───");
    print_tree(&tree, &names, "", "");
    println!();
    println!("  内部ノード数 = {}, 最大深さ = {} (理論下界 ⌈log2 11⌉ = 4)",
             count_inner(&tree), max_depth(&tree));
    println!();

    if let Node::Inner { bit, .. } = &tree {
        let h = has_class[*bit as usize];
        let mut law_t = 0; let mut law_f = 0;
        let mut rust_t = 0; let mut rust_f = 0;
        for i in 0..n_classes {
            let in_t = (h >> i) & 1 == 1;
            if i < n_laws {
                if in_t { law_t += 1; } else { law_f += 1; }
            } else {
                if in_t { rust_t += 1; } else { rust_f += 1; }
            }
        }
        let perfect = (law_t == n_laws as u32 && rust_t == 0)
                   || (law_t == 0 && rust_t == repos.len() as u32);
        println!("─── root 分割解析 (言語境界判定) ───");
        println!("  root bit = {}", bit);
        println!("    法律: T={} F={}", law_t, law_f);
        println!("    Rust: T={} F={}", rust_t, rust_f);
        println!("    → 言語境界完全分離: {}",
                 if perfect { "✓ root の 1 bit で日本語/Rust が完全に割れる" } else { "✗ 不完全 (mixed leaf あり)" });
        println!();
    }

    let queries: Vec<(&str, &str, &str)> = vec![
        ("法律", "妥当(刑)",   "被告人を懲役三年に処する"),
        ("法律", "妥当(民)",   "原告の請求を棄却する"),
        ("法律", "妥当(商)",   "本件株主総会の決議を取り消す"),
        ("法律", "妥当(憲)",   "国民の権利及び義務"),
        ("法律", "妥当(民訴)", "訴訟費用は被告の負担とする"),
        ("法律", "妥当(刑訴)", "公訴を棄却する"),
        ("Rust", "bore-like",     "fn local_proxy_connect(stream: TcpStream) -> Result<()>"),
        ("Rust", "absorb-like",   "fn rebase_commit(repo: &Repository, commit: &Commit)"),
        ("Rust", "htmlq-like",    "fn select(html: &str, selector: &str) -> Vec<Node>"),
        ("Rust", "starship-like", "fn render_module(context: &Context) -> Option<String>"),
        ("Rust", "xh-like",       "fn build_request(method: Method, url: Url) -> Request"),
        ("OOD",  "ramen",         "今日のラーメンは美味しい"),
        ("OOD",  "english",       "the quick brown fox jumps over the lazy dog"),
    ];

    println!("─── クエリルーティング (root → 葉) ───");
    let mut domain_correct = 0;
    let mut domain_total = 0;
    for (domain, label, text) in &queries {
        let q = build_bitmap(text);
        let path = route_path(&tree, &q);
        let leaf = route(&tree, &q);
        let leaf_names: Vec<String> = (0..n_classes)
            .filter(|i| leaf & (1u32 << i) != 0)
            .map(|i| format!("{}({})", names[i], domains[i])).collect();
        println!("  [{}/{:<14}] {}", domain, label, text);
        println!("    path: {}", path);
        println!("    leaf: [{}]", leaf_names.join(", "));

        if *domain == "法律" || *domain == "Rust" {
            domain_total += 1;
            let leaf_domains: Vec<&str> = (0..n_classes)
                .filter(|i| leaf & (1u32 << i) != 0)
                .map(|i| domains[i]).collect();
            if leaf_domains.iter().all(|d| d == domain) { domain_correct += 1; }
        }
    }
    println!();
    println!("─── ドメイン正答率 (葉が全て同ドメインなら正解) ───");
    println!("  {}/{} = {:.1}%", domain_correct, domain_total,
             100.0 * domain_correct as f64 / domain_total as f64);

    println!("\n=== E148-GitHubMixture-OUT-END ===");
}
