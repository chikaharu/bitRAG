/// E115-CIRC-MODELS: 循環行列特徴量で 決定木 vs ロジスティック回帰
///
/// 特徴量 (12 次元 / file):
///   feat[0..11] = distinct rows at CW = 2^n (n=0..10)
///   feat[11]    = popcount(bs) / NBITS (占有率)
///
/// モデル:
///   (A) CART 決定木 (Gini, max_depth=10)
///   (B) 多クラス ロジスティック回帰 (softmax, バッチ勾配降下)
///         W[K×(D+1)] (bias 込み), lr=0.1, epochs=2000

use std::fs;
use std::path::PathBuf;
use std::collections::HashSet;
use std::time::Instant;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];
const F_DIM: usize = 12;
const K: usize = 5;

// ─── tokenizer / bitset (E115 同等)
#[derive(PartialEq)]
enum TokState { Start, Ident, Num, NewlineSeen }
struct IncTokenizer { buf: String, state: TokState }
impl IncTokenizer {
    fn new() -> Self { Self { buf: String::new(), state: TokState::Start } }
    fn feed(&mut self, c: char) -> Vec<String> {
        let mut emit = Vec::new();
        match self.state {
            TokState::Start => self.handle(c, &mut emit),
            TokState::Ident => if c.is_alphanumeric() || c == '_' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::Num => if c.is_ascii_digit() || c == '.' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::NewlineSeen => if c.is_whitespace() { } else { emit.push("\n".into()); self.state = TokState::Start; self.handle(c, &mut emit); }
        }
        emit
    }
    fn handle(&mut self, c: char, emit: &mut Vec<String>) {
        if c == '\n' { self.state = TokState::NewlineSeen; }
        else if c.is_whitespace() { }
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
fn fnv64(bytes: &[u8]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } h }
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

// ─── 環状シフト + 循環行列 distinct rows
fn cyclic_shift(bs: &[u64; NW], s: usize) -> [u64; NW] {
    let s = s % NBITS;
    let word_off = s / 64; let bit_off = s % 64;
    let mut out = [0u64; NW];
    if bit_off == 0 {
        for i in 0..NW { out[i] = bs[(i + word_off) % NW]; }
    } else {
        for i in 0..NW {
            let lo = bs[(i + word_off) % NW];
            let hi = bs[(i + word_off + 1) % NW];
            out[i] = (lo >> bit_off) | (hi << (64 - bit_off));
        }
    }
    out
}
fn extract_low(bs: &[u64; NW], w: usize) -> Vec<u64> {
    let words = (w + 63) / 64;
    let mut row = vec![0u64; words];
    for i in 0..words {
        if i + 1 < words { row[i] = bs[i]; }
        else {
            let rem = w - i*64;
            let mask = if rem == 64 { u64::MAX } else { (1u64 << rem) - 1 };
            row[i] = bs[i] & mask;
        }
    }
    row
}
fn distinct_rows(bs: &[u64; NW], w: usize) -> u32 {
    let mut set: HashSet<Vec<u64>> = HashSet::new();
    for s in 0..NBITS { set.insert(extract_low(&cyclic_shift(bs, s), w)); }
    set.len() as u32
}

fn extract_features(bs: &[u64; NW]) -> [f64; F_DIM] {
    let mut f = [0f64; F_DIM];
    for n in 0..=10 {
        let w = 1usize << n;
        f[n] = distinct_rows(bs, w) as f64 / NBITS as f64; // [0,1] に正規化
    }
    let pop: u32 = bs.iter().map(|w| w.count_ones()).sum();
    f[11] = pop as f64 / NBITS as f64;
    f
}

// ─── CART 決定木 (Gini, all-split)
#[derive(Clone)]
enum Node { Leaf(usize), Split { feat: usize, thr: f64, l: Box<Node>, r: Box<Node> } }
fn gini(d: &[u32]) -> f64 {
    let t: u32 = d.iter().sum(); if t == 0 { return 0.0; }
    let mut g = 1.0; for &c in d { let p = c as f64 / t as f64; g -= p*p; } g
}
fn cdist(y: &[usize], idx: &[usize]) -> Vec<u32> { let mut d = vec![0u32; K]; for &i in idx { d[y[i]] += 1; } d }
fn maj(d: &[u32]) -> usize { d.iter().enumerate().max_by_key(|(_,c)| *c).map(|(i,_)| i).unwrap_or(0) }
fn build_tree(x: &[[f64; F_DIM]], y: &[usize], idx: &[usize], depth: u32, max_depth: u32, min_samples: usize) -> Node {
    let dist = cdist(y, idx); let total = idx.len();
    if depth >= max_depth || total < min_samples * 2 || gini(&dist) < 0.01 { return Node::Leaf(maj(&dist)); }
    let parent = gini(&dist) * total as f64;
    let mut best: Option<(f64, usize, f64, Vec<usize>, Vec<usize>)> = None;
    for feat in 0..F_DIM {
        let mut vals: Vec<f64> = idx.iter().map(|&i| x[i][feat]).collect();
        vals.sort_by(|a,b| a.partial_cmp(b).unwrap());
        vals.dedup_by(|a,b| (*a - *b).abs() < 1e-9);
        if vals.len() < 2 { continue; }
        for q in 0..vals.len()-1 {
            let thr = (vals[q] + vals[q+1]) / 2.0;
            let mut l = Vec::new(); let mut r = Vec::new();
            for &i in idx { if x[i][feat] <= thr { l.push(i); } else { r.push(i); } }
            if l.is_empty() || r.is_empty() { continue; }
            let imp = gini(&cdist(y,&l)) * l.len() as f64 + gini(&cdist(y,&r)) * r.len() as f64;
            let gain = parent - imp;
            if best.as_ref().map(|b| gain > b.0).unwrap_or(true) { best = Some((gain, feat, thr, l, r)); }
        }
    }
    if let Some((g, f, t, l, r)) = best {
        if g > 0.0 && l.len() >= min_samples && r.len() >= min_samples {
            return Node::Split { feat: f, thr: t, l: Box::new(build_tree(x,y,&l,depth+1,max_depth,min_samples)), r: Box::new(build_tree(x,y,&r,depth+1,max_depth,min_samples)) };
        }
    }
    Node::Leaf(maj(&dist))
}
fn predict_tree(n: &Node, x: &[f64; F_DIM]) -> usize {
    match n { Node::Leaf(c) => *c, Node::Split { feat, thr, l, r } => if x[*feat] <= *thr { predict_tree(l,x) } else { predict_tree(r,x) } }
}

// ─── 多クラス ロジスティック回帰 (softmax + 全サンプル勾配降下)
struct LogReg { w: Vec<Vec<f64>> } // [K][F_DIM+1] (末尾 = bias)
impl LogReg {
    fn new() -> Self { Self { w: vec![vec![0.0; F_DIM+1]; K] } }
    fn forward(&self, x: &[f64; F_DIM]) -> [f64; K] {
        let mut z = [0f64; K];
        for k in 0..K {
            let mut s = self.w[k][F_DIM]; // bias
            for d in 0..F_DIM { s += self.w[k][d] * x[d]; }
            z[k] = s;
        }
        // softmax
        let m = z.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let mut sum = 0.0;
        let mut p = [0f64; K];
        for k in 0..K { p[k] = (z[k] - m).exp(); sum += p[k]; }
        for k in 0..K { p[k] /= sum; }
        p
    }
    fn predict(&self, x: &[f64; F_DIM]) -> usize {
        let p = self.forward(x);
        p.iter().enumerate().max_by(|a,b| a.1.partial_cmp(b.1).unwrap()).unwrap().0
    }
    fn fit(&mut self, x: &[[f64; F_DIM]], y: &[usize], idx: &[usize], lr: f64, epochs: usize) -> Vec<f64> {
        let n = idx.len() as f64;
        let mut losses = Vec::new();
        for ep in 0..epochs {
            let mut grad = vec![vec![0f64; F_DIM+1]; K];
            let mut loss = 0f64;
            for &i in idx {
                let p = self.forward(&x[i]);
                let t = y[i];
                loss += -p[t].max(1e-12).ln();
                for k in 0..K {
                    let err = p[k] - if k == t { 1.0 } else { 0.0 };
                    for d in 0..F_DIM { grad[k][d] += err * x[i][d]; }
                    grad[k][F_DIM] += err;
                }
            }
            for k in 0..K { for d in 0..F_DIM+1 { self.w[k][d] -= lr * grad[k][d] / n; } }
            if (ep+1) % 200 == 0 || ep == 0 { losses.push(loss / n); }
        }
        losses
    }
}

fn load() -> (Vec<[u64; NW]>, Vec<usize>) {
    let mut x = Vec::new(); let mut y = Vec::new();
    for (li, (lang, ext)) in LANGS.iter().enumerate() {
        let dir = format!("{DATASET}/{lang}");
        let mut entries: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(it) => it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|s| s == *ext).unwrap_or(false)).collect(),
            Err(_) => continue,
        };
        entries.sort();
        for p in entries {
            if let Ok(s) = fs::read_to_string(&p) {
                if s.len() < 100 { continue; }
                x.push(build_bitset(&s)); y.push(li);
            }
        }
    }
    (x, y)
}
fn split(n: usize, num: usize, den: usize, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed.max(1);
    for i in (1..n).rev() {
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        let j = (s.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % (i + 1);
        idx.swap(i, j);
    }
    let cut = n * num / den;
    (idx[..cut].to_vec(), idx[cut..].to_vec())
}

fn confusion(y: &[usize], idx: &[usize], preds: &[usize]) -> Vec<Vec<u32>> {
    let mut c = vec![vec![0u32; K]; K];
    for (k, &i) in idx.iter().enumerate() { c[y[i]][preds[k]] += 1; }
    c
}
fn acc(y: &[usize], idx: &[usize], preds: &[usize]) -> f64 {
    let ok = idx.iter().zip(preds.iter()).filter(|(i, p)| y[**i] == **p).count();
    ok as f64 / idx.len() as f64
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();

    println!("=== E115-CIRC-MODELS-OUT-START ===");
    println!("# E115-CIRC-MODELS: 循環行列特徴量 (12次元) で 決定木 vs ロジ回帰\n");

    // ─── feature
    let t0 = Instant::now();
    let (bsets, y) = load();
    let n = bsets.len();
    println!("総 {} 件 読込 + bitset {} ms", n, t0.elapsed().as_millis());
    let t1 = Instant::now();
    let x: Vec<[f64; F_DIM]> = bsets.iter().map(|b| extract_features(b)).collect();
    let feat_ms = t1.elapsed().as_millis();
    println!("特徴量抽出 (12 dim/file) : {} ms ({} ms/file)\n", feat_ms, feat_ms / n as u128);

    let (tr, te) = split(n, 4, 5, 0xBEEF);
    println!("train={} test={}\n", tr.len(), te.len());

    // ─── (A) 決定木
    println!("## (A) CART 決定木 (max_depth=10, min_samples=5)");
    let t = Instant::now();
    let tree = build_tree(&x, &y, &tr, 0, 10, 5);
    let tree_ms = t.elapsed().as_millis();
    let tr_pred: Vec<usize> = tr.iter().map(|&i| predict_tree(&tree, &x[i])).collect();
    let te_pred: Vec<usize> = te.iter().map(|&i| predict_tree(&tree, &x[i])).collect();
    let tree_tr_acc = acc(&y, &tr, &tr_pred);
    let tree_te_acc = acc(&y, &te, &te_pred);
    let tree_conf = confusion(&y, &te, &te_pred);
    println!("学習 {} ms,  学習精度 {:.4}, **テスト精度 {:.4}**", tree_ms, tree_tr_acc, tree_te_acc);

    println!("\n### 決定木 混同行列 (true \\ pred)");
    print!("|  true \\ pred  |");
    for c in &cnames { print!(" {} |", c); }
    println!(" total |");
    print!("|");
    for _ in 0..(K + 2) { print!("---|"); }
    println!();
    for i in 0..K {
        print!("| **{}** |", cnames[i]);
        let total: u32 = tree_conf[i].iter().sum();
        for j in 0..K {
            let mark = if i == j { "★" } else { "" };
            print!(" {}{} |", tree_conf[i][j], mark);
        }
        println!(" {} |", total);
    }

    // ─── (B) ロジ回帰
    println!("\n## (B) 多クラス ロジスティック回帰 (softmax, lr=0.1, epochs=2000)");
    let t = Instant::now();
    let mut lr = LogReg::new();
    let losses = lr.fit(&x, &y, &tr, 0.1, 2000);
    let lr_ms = t.elapsed().as_millis();
    let tr_pred: Vec<usize> = tr.iter().map(|&i| lr.predict(&x[i])).collect();
    let te_pred: Vec<usize> = te.iter().map(|&i| lr.predict(&x[i])).collect();
    let lr_tr_acc = acc(&y, &tr, &tr_pred);
    let lr_te_acc = acc(&y, &te, &te_pred);
    let lr_conf = confusion(&y, &te, &te_pred);
    println!("学習 {} ms,  学習精度 {:.4}, **テスト精度 {:.4}**", lr_ms, lr_tr_acc, lr_te_acc);

    println!("\n### Loss 推移 (epoch 1, 200, 400, ...)");
    println!("| epoch | loss |");
    println!("|------|------|");
    let stride = 2000 / losses.len().max(1);
    for (k, l) in losses.iter().enumerate() {
        let ep = if k == 0 { 1 } else { k * stride };
        println!("| {} | {:.4} |", ep, l);
    }

    println!("\n### ロジ回帰 混同行列 (true \\ pred)");
    print!("|  true \\ pred  |");
    for c in &cnames { print!(" {} |", c); }
    println!(" total |");
    print!("|");
    for _ in 0..(K + 2) { print!("---|"); }
    println!();
    for i in 0..K {
        print!("| **{}** |", cnames[i]);
        let total: u32 = lr_conf[i].iter().sum();
        for j in 0..K {
            let mark = if i == j { "★" } else { "" };
            print!(" {}{} |", lr_conf[i][j], mark);
        }
        println!(" {} |", total);
    }

    // ─── 学習済み係数 (絶対値で feature 重要度確認)
    println!("\n### ロジ回帰 重み (|w| 行クラス, 列特徴量)");
    print!("| class |");
    for n in 0..=10 { print!(" CW={} |", 1usize<<n); }
    println!(" pop | bias |");
    print!("|---|");
    for _ in 0..F_DIM+1 { print!("---|"); }
    println!();
    for k in 0..K {
        print!("| {} |", cnames[k]);
        for d in 0..F_DIM+1 { print!(" {:+.2} |", lr.w[k][d]); }
        println!();
    }

    // ─── 比較表
    println!("\n## モデル比較");
    println!("| モデル | 学習時間 | 学習精度 | テスト精度 |");
    println!("|--------|----------|----------|------------|");
    println!("| 決定木  | {} ms | {:.4} | **{:.4}** |", tree_ms, tree_tr_acc, tree_te_acc);
    println!("| ロジ回帰 | {} ms | {:.4} | **{:.4}** |", lr_ms, lr_tr_acc, lr_te_acc);

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-CIRC-MODELS — 循環行列特徴量 × 決定木 / ロジ回帰\n\n");
    md.push_str("**特徴量 (12 dim/file)**:\n");
    md.push_str("- `feat[0..11]` = distinct rows / 1024 at CW = 2^n (n=0..10)\n");
    md.push_str("- `feat[11]` = popcount(bs) / NBITS\n\n");
    md.push_str(&format!("- データ: {} 件 (train={}, test={})\n", n, tr.len(), te.len()));
    md.push_str(&format!("- 特徴量抽出: {} ms ({} ms/file)\n\n", feat_ms, feat_ms / n as u128));
    md.push_str("## モデル比較\n\n| モデル | 学習時間 | 学習精度 | テスト精度 |\n|--------|----------|----------|------------|\n");
    md.push_str(&format!("| CART 決定木 (max_depth=10) | {} ms | {:.4} | **{:.4}** |\n", tree_ms, tree_tr_acc, tree_te_acc));
    md.push_str(&format!("| ロジ回帰 (softmax, 2000 epoch) | {} ms | {:.4} | **{:.4}** |\n\n", lr_ms, lr_tr_acc, lr_te_acc));
    md.push_str("## 決定木 混同行列\n\n| true \\ pred |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str(" total |\n|");
    for _ in 0..(K + 2) { md.push_str("---|"); }
    md.push('\n');
    for i in 0..K {
        md.push_str(&format!("| **{}** |", cnames[i]));
        let total: u32 = tree_conf[i].iter().sum();
        for j in 0..K {
            let mark = if i == j { "★" } else { "" };
            md.push_str(&format!(" {}{} |", tree_conf[i][j], mark));
        }
        md.push_str(&format!(" {} |\n", total));
    }
    md.push_str("\n## ロジ回帰 混同行列\n\n| true \\ pred |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str(" total |\n|");
    for _ in 0..(K + 2) { md.push_str("---|"); }
    md.push('\n');
    for i in 0..K {
        md.push_str(&format!("| **{}** |", cnames[i]));
        let total: u32 = lr_conf[i].iter().sum();
        for j in 0..K {
            let mark = if i == j { "★" } else { "" };
            md.push_str(&format!(" {}{} |", lr_conf[i][j], mark));
        }
        md.push_str(&format!(" {} |\n", total));
    }
    md.push_str("\n## ロジ回帰 重み\n\n| class |");
    for n in 0..=10 { md.push_str(&format!(" CW={} |", 1usize<<n)); }
    md.push_str(" pop | bias |\n|---|");
    for _ in 0..F_DIM+1 { md.push_str("---|"); }
    md.push('\n');
    for k in 0..K {
        md.push_str(&format!("| {} |", cnames[k]));
        for d in 0..F_DIM+1 { md.push_str(&format!(" {:+.2} |", lr.w[k][d])); }
        md.push('\n');
    }
    fs::write(format!("{OUT_DIR}/circ_models.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/circ_models.md");
    println!("=== E115-CIRC-MODELS-OUT-END ===");
}
