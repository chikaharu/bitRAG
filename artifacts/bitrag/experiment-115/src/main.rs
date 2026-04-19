/// E115: 言語分類 — インクリメンタル tokenizer + n=4 + 1024bit + {2,3,4,5}-bit-gram
///                 + CART 決定木 (Gini, max_depth)
///
/// 5 言語: rust / c / go / javascript / python
/// 特徴量: 60 次元 (k=2:4, k=3:8, k=4:16, k=5:32) + popcount = 61
/// データ: artifacts/bitrag/experiment-115/dataset/<lang>/*.<ext>
/// 出力:   results/{report.md, tree.txt}

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];
// 特徴量: 生 1024 bit + 正規化済み {2,3,4,5}-bit-gram = 1024 + 60 = 1084 dim
const F_DIM: usize = NBITS + 4 + 8 + 16 + 32;

// ─────────────────────────── インクリメンタル tokenizer (E114 と同等)
#[derive(PartialEq)]
enum TokState { Start, Ident, Num, NewlineSeen }

struct IncTokenizer { buf: String, state: TokState }

impl IncTokenizer {
    fn new() -> Self { Self { buf: String::new(), state: TokState::Start } }
    fn feed(&mut self, c: char) -> Vec<String> {
        let mut emit = Vec::new();
        match self.state {
            TokState::Start => self.handle(c, &mut emit),
            TokState::Ident => {
                if c.is_alphanumeric() || c == '_' { self.buf.push(c); }
                else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
            TokState::Num => {
                if c.is_ascii_digit() || c == '.' { self.buf.push(c); }
                else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
            TokState::NewlineSeen => {
                if c.is_whitespace() { }
                else { emit.push("\n".into()); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
        }
        emit
    }
    fn handle(&mut self, c: char, emit: &mut Vec<String>) {
        if c == '\n' { self.state = TokState::NewlineSeen; }
        else if c.is_whitespace() { /* skip */ }
        else if c.is_alphabetic() || c == '_' { self.buf.push(c); self.state = TokState::Ident; }
        else if c.is_ascii_digit() { self.buf.push(c); self.state = TokState::Num; }
        else { emit.push(c.to_string()); }
    }
    fn flush(&mut self) -> Vec<String> {
        let mut emit = Vec::new();
        if !self.buf.is_empty() { emit.push(std::mem::take(&mut self.buf)); }
        if matches!(self.state, TokState::NewlineSeen) { emit.push("\n".into()); }
        self.state = TokState::Start; emit
    }
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

fn build_bitset(src: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let mut tok = IncTokenizer::new();
    let mut window: [Option<String>; N_GRAM] = Default::default();
    let mut wlen = 0usize; let mut widx = 0usize;
    let mut consume = |t: String, bs: &mut [u64; NW], w: &mut [Option<String>; N_GRAM], wl: &mut usize, wi: &mut usize| {
        w[*wi] = Some(t); *wi = (*wi + 1) % N_GRAM; if *wl < N_GRAM { *wl += 1; }
        if *wl == N_GRAM {
            let mut buf = Vec::new();
            for i in 0..N_GRAM { let idx = (*wi + i) % N_GRAM; if let Some(s) = &w[idx] { buf.extend_from_slice(s.as_bytes()); buf.push(0); } }
            let bit = (fnv64(&buf) as usize) % NBITS;
            bs[bit/64] |= 1u64 << (bit%64);
        }
    };
    for c in src.chars() { for t in tok.feed(c) { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); } }
    for t in tok.flush() { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); }
    bs
}

fn bitgram_hist(bs: &[u64; NW], k: u32) -> Vec<u32> {
    let mut hist = vec![0u32; 1usize << k];
    let mask = (1u64 << k) - 1;
    let mut win: u64 = 0; let mut filled = 0u32;
    for w in 0..NW { let word = bs[w]; for j in 0..64 {
        let bit = (word >> j) & 1;
        win = ((win << 1) | bit) & ((1u64 << k) - 1);
        filled += 1;
        if filled >= k { hist[(win & mask) as usize] += 1; }
    }}
    hist
}

fn extract_features(src: &str) -> Box<[f32; F_DIM]> {
    let bs = build_bitset(src);
    let mut f = Box::new([0f32; F_DIM]);
    // 生 1024 bit (各 bit を {0.0, 1.0})
    for w in 0..NW { for j in 0..64 {
        let bit = (bs[w] >> j) & 1;
        f[w*64 + j] = bit as f32;
    }}
    let mut o = NBITS;
    for k in [2u32, 3, 4, 5] {
        let h = bitgram_hist(&bs, k);
        let total: u32 = h.iter().sum();
        let denom = total.max(1) as f32;
        for v in &h { f[o] = *v as f32 / denom; o += 1; }
    }
    f
}

// ─────────────────────────── CART 決定木 (Gini)
#[derive(Clone)]
enum Node {
    Leaf { class: usize, samples: usize, dist: Vec<u32> },
    Split { feat: usize, thr: f32, left: Box<Node>, right: Box<Node> },
}

fn gini(dist: &[u32]) -> f32 {
    let total: u32 = dist.iter().sum();
    if total == 0 { return 0.0; }
    let mut g = 1.0f32;
    for &c in dist {
        let p = c as f32 / total as f32;
        g -= p * p;
    }
    g
}

fn class_dist(y: &[usize], idx: &[usize], n_class: usize) -> Vec<u32> {
    let mut d = vec![0u32; n_class];
    for &i in idx { d[y[i]] += 1; }
    d
}

fn majority(dist: &[u32]) -> usize {
    let mut best = 0; let mut bc = 0u32;
    for (i, &c) in dist.iter().enumerate() { if c > bc { bc = c; best = i; } }
    best
}

fn build_tree(x: &[Box<[f32; F_DIM]>], y: &[usize], idx: &[usize], n_class: usize, depth: u32, max_depth: u32, min_samples: usize) -> Node {
    let dist = class_dist(y, idx, n_class);
    let total = idx.len();
    if depth >= max_depth || total < min_samples * 2 || gini(&dist) < 0.01 {
        return Node::Leaf { class: majority(&dist), samples: total, dist };
    }
    let parent_imp = gini(&dist) * total as f32;
    let mut best: Option<(f32, usize, f32, Vec<usize>, Vec<usize>)> = None; // (gain, feat, thr, left, right)
    for feat in 0..F_DIM {
        // candidate thresholds = midpoints of sorted unique values (sample 8 split-points を高速化のため)
        let mut vals: Vec<f32> = idx.iter().map(|&i| x[i][feat]).collect();
        vals.sort_by(|a,b| a.partial_cmp(b).unwrap());
        vals.dedup_by(|a,b| (*a - *b).abs() < 1e-6);
        if vals.len() < 2 { continue; }
        // 全 split candidate を試す (正規化済み 61 dim × 平均 ~100 値 = 余裕)
        let step = 1usize;
        let mut q = 0;
        while q + 1 < vals.len() {
            let thr = (vals[q] + vals[q+1]) / 2.0;
            let mut l = Vec::new(); let mut r = Vec::new();
            for &i in idx { if x[i][feat] <= thr { l.push(i); } else { r.push(i); } }
            if l.is_empty() || r.is_empty() { q += step; continue; }
            let dl = class_dist(y, &l, n_class);
            let dr = class_dist(y, &r, n_class);
            let imp = gini(&dl) * l.len() as f32 + gini(&dr) * r.len() as f32;
            let gain = parent_imp - imp;
            if best.as_ref().map(|b| gain > b.0).unwrap_or(true) {
                best = Some((gain, feat, thr, l, r));
            }
            q += step;
        }
    }
    if let Some((gain, feat, thr, l, r)) = best {
        if gain > 0.0 && l.len() >= min_samples && r.len() >= min_samples {
            let left = Box::new(build_tree(x, y, &l, n_class, depth+1, max_depth, min_samples));
            let right = Box::new(build_tree(x, y, &r, n_class, depth+1, max_depth, min_samples));
            return Node::Split { feat, thr, left, right };
        }
    }
    Node::Leaf { class: majority(&dist), samples: total, dist }
}

fn predict(node: &Node, x: &Box<[f32; F_DIM]>) -> usize {
    match node {
        Node::Leaf { class, .. } => *class,
        Node::Split { feat, thr, left, right } => if x[*feat] <= *thr { predict(left, x) } else { predict(right, x) },
    }
}

fn print_tree(node: &Node, depth: usize, fnames: &[String], cnames: &[&str], out: &mut String) {
    let pad = "  ".repeat(depth);
    match node {
        Node::Leaf { class, samples, dist } => {
            out.push_str(&format!("{}[Leaf] class={} samples={} dist={:?}\n", pad, cnames[*class], samples, dist));
        }
        Node::Split { feat, thr, left, right } => {
            out.push_str(&format!("{}{} <= {:.2}\n", pad, fnames[*feat], thr));
            print_tree(left, depth + 1, fnames, cnames, out);
            out.push_str(&format!("{}else\n", pad));
            print_tree(right, depth + 1, fnames, cnames, out);
        }
    }
}

// ─────────────────────────── データ読込
fn load_dataset() -> (Vec<Box<[f32; F_DIM]>>, Vec<usize>, Vec<&'static str>) {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut counts = vec![0usize; LANGS.len()];
    for (li, (lang, ext)) in LANGS.iter().enumerate() {
        let dir = format!("{DATASET}/{lang}");
        let entries: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(it) => it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|s| s == *ext).unwrap_or(false)).collect(),
            Err(_) => continue,
        };
        for p in entries {
            if let Ok(s) = fs::read_to_string(&p) {
                if s.len() < 100 { continue; }
                x.push(extract_features(&s));
                y.push(li);
                counts[li] += 1;
            }
        }
    }
    println!("## データ件数 (per lang)");
    for (i, (l, _)) in LANGS.iter().enumerate() { println!("  {} : {}", l, counts[i]); }
    (x, y, LANGS.iter().map(|(l,_)| *l).collect())
}

// ─────────────────────────── train/test split (deterministic shuffle)
fn split(n: usize, ratio: f32, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed.max(1);
    for i in (1..n).rev() {
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        let j = (s.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % (i + 1);
        idx.swap(i, j);
    }
    let cut = (n as f32 * ratio) as usize;
    (idx[..cut].to_vec(), idx[cut..].to_vec())
}

// ─────────────────────────── メイン
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E115-OUT-START ===");
    println!("# E115 言語分類 — bit-gram 特徴量 + CART 決定木\n");

    let (x, y, cnames) = load_dataset();
    let n = x.len();
    let n_class = LANGS.len();
    let (tr, te) = split(n, 0.8, 0xBEEF);
    println!("\n総数={} train={} test={}", n, tr.len(), te.len());

    let t0 = Instant::now();
    let tree = build_tree(&x, &y, &tr, n_class, 0, 12, 5);
    let train_ms = t0.elapsed().as_millis();

    let mut tr_correct = 0;
    for &i in &tr { if predict(&tree, &x[i]) == y[i] { tr_correct += 1; } }
    let mut te_correct = 0;
    let mut conf = vec![vec![0u32; n_class]; n_class];
    for &i in &te { let p = predict(&tree, &x[i]); conf[y[i]][p] += 1; if p == y[i] { te_correct += 1; } }

    let tr_acc = tr_correct as f32 / tr.len() as f32;
    let te_acc = te_correct as f32 / te.len() as f32;

    println!("\n## 学習結果");
    println!("| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 特徴次元 | {} |", F_DIM);
    println!("| 学習時間 | {} ms |", train_ms);
    println!("| 学習精度 | {:.4} ({}/{}) |", tr_acc, tr_correct, tr.len());
    println!("| **テスト精度** | **{:.4} ({}/{})** |", te_acc, te_correct, te.len());

    println!("\n## 混同行列 (true \\ pred)");
    print!("|  true \\ pred  |");
    for c in &cnames { print!(" {} |", c); }
    println!(" total |");
    print!("|");
    for _ in 0..(n_class + 2) { print!("---|"); }
    println!();
    for i in 0..n_class {
        print!("| **{}** |", cnames[i]);
        let total: u32 = conf[i].iter().sum();
        for j in 0..n_class {
            let mark = if i == j { "★" } else { "" };
            print!(" {}{} |", conf[i][j], mark);
        }
        println!(" {} |", total);
    }

    // 特徴名
    let mut fnames: Vec<String> = (0..NBITS).map(|b| format!("bit{}", b)).collect();
    for k in [2,3,4,5] {
        for v in 0..(1 << k) { fnames.push(format!("k{}_{:0width$b}", k, v, width = k)); }
    }
    let mut tree_str = String::new();
    print_tree(&tree, 0, &fnames, &cnames, &mut tree_str);
    fs::write(format!("{OUT_DIR}/tree.txt"), &tree_str).unwrap();

    let mut md = String::new();
    md.push_str("# E115 言語分類 — bit-gram 決定木\n\n");
    md.push_str(&format!("- 言語: {}\n", LANGS.iter().map(|(l,_)| *l).collect::<Vec<_>>().join(", ")));
    md.push_str(&format!("- 特徴次元: {} (popcount + k=2..5 bit-gram)\n", F_DIM));
    md.push_str(&format!("- 総データ: {} 件 (train={}, test={})\n", n, tr.len(), te.len()));
    md.push_str(&format!("- 学習時間: {} ms\n\n", train_ms));
    md.push_str(&format!("## 精度\n\n- **テスト**: {:.4} ({}/{})\n- 学習: {:.4} ({}/{})\n\n", te_acc, te_correct, te.len(), tr_acc, tr_correct, tr.len()));
    md.push_str("## 混同行列\n\n| true \\ pred |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str(" total |\n|");
    for _ in 0..(n_class + 2) { md.push_str("---|"); }
    md.push('\n');
    for i in 0..n_class {
        md.push_str(&format!("| **{}** |", cnames[i]));
        let total: u32 = conf[i].iter().sum();
        for j in 0..n_class {
            let mark = if i == j { "★" } else { "" };
            md.push_str(&format!(" {}{} |", conf[i][j], mark));
        }
        md.push_str(&format!(" {} |\n", total));
    }
    md.push_str(&format!("\n## 決定木 (max_depth=10)\n\n```\n{}```\n", tree_str));
    fs::write(format!("{OUT_DIR}/report.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/{{report.md, tree.txt}}");
    println!("=== E115-OUT-END ===");
}
