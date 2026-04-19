/// E115-prequential: テストを1件ずつ学習に追加し、その都度
///   - 決定木を再学習
///   - 追加した1件 (= 直前の予測対象) の予測当否を記録
///
/// プロセス:
///   1. (train_init, test_pool) を 80/20 で分割
///   2. for i in 0..test_pool.len():
///        - 現在の tree で test_pool[i] を予測 → 当否記録
///        - test_pool[i] を train に追加
///        - tree を再学習
///   3. 累積精度 / 移動平均 / per-class を CSV + Markdown 出力
///
/// 出力: results/prequential.{csv, md}

use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use std::io::Write;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];
const F_DIM: usize = NBITS + 4 + 8 + 16 + 32;
const MAX_DEPTH: u32 = 12;
const MIN_SAMPLES: usize = 5;

// ─── tokenizer (E115 と同じ)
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
    for w in 0..NW { for j in 0..64 { f[w*64 + j] = ((bs[w] >> j) & 1) as f32; }}
    let mut o = NBITS;
    for k in [2u32, 3, 4, 5] {
        let h = bitgram_hist(&bs, k);
        let total: u32 = h.iter().sum();
        let denom = total.max(1) as f32;
        for v in &h { f[o] = *v as f32 / denom; o += 1; }
    }
    f
}

// ─── CART
#[derive(Clone)]
enum Node { Leaf(usize), Split { feat: usize, thr: f32, l: Box<Node>, r: Box<Node> } }

fn gini(d: &[u32]) -> f32 {
    let t: u32 = d.iter().sum(); if t == 0 { return 0.0; }
    let mut g = 1.0; for &c in d { let p = c as f32 / t as f32; g -= p*p; } g
}
fn cdist(y: &[usize], idx: &[usize], n: usize) -> Vec<u32> { let mut d = vec![0u32;n]; for &i in idx { d[y[i]] += 1; } d }
fn maj(d: &[u32]) -> usize { d.iter().enumerate().max_by_key(|(_,c)| *c).map(|(i,_)| i).unwrap_or(0) }

fn build(x: &[Box<[f32; F_DIM]>], y: &[usize], idx: &[usize], n_class: usize, depth: u32) -> Node {
    let dist = cdist(y, idx, n_class);
    let total = idx.len();
    if depth >= MAX_DEPTH || total < MIN_SAMPLES * 2 || gini(&dist) < 0.01 { return Node::Leaf(maj(&dist)); }
    let parent = gini(&dist) * total as f32;
    let mut best: Option<(f32, usize, f32, Vec<usize>, Vec<usize>)> = None;
    for feat in 0..F_DIM {
        let mut vals: Vec<f32> = idx.iter().map(|&i| x[i][feat]).collect();
        vals.sort_by(|a,b| a.partial_cmp(b).unwrap());
        vals.dedup_by(|a,b| (*a - *b).abs() < 1e-6);
        if vals.len() < 2 { continue; }
        for q in 0..vals.len()-1 {
            let thr = (vals[q] + vals[q+1]) / 2.0;
            let mut l = Vec::new(); let mut r = Vec::new();
            for &i in idx { if x[i][feat] <= thr { l.push(i); } else { r.push(i); } }
            if l.is_empty() || r.is_empty() { continue; }
            let imp = gini(&cdist(y,&l,n_class)) * l.len() as f32 + gini(&cdist(y,&r,n_class)) * r.len() as f32;
            let gain = parent - imp;
            if best.as_ref().map(|b| gain > b.0).unwrap_or(true) { best = Some((gain, feat, thr, l, r)); }
        }
    }
    if let Some((g, f, t, l, r)) = best {
        if g > 0.0 && l.len() >= MIN_SAMPLES && r.len() >= MIN_SAMPLES {
            return Node::Split { feat: f, thr: t, l: Box::new(build(x,y,&l,n_class,depth+1)), r: Box::new(build(x,y,&r,n_class,depth+1)) };
        }
    }
    Node::Leaf(maj(&dist))
}

fn predict(n: &Node, x: &Box<[f32; F_DIM]>) -> usize {
    match n { Node::Leaf(c) => *c, Node::Split { feat, thr, l, r } => if x[*feat] <= *thr { predict(l,x) } else { predict(r,x) } }
}

// ─── data
fn load() -> (Vec<Box<[f32; F_DIM]>>, Vec<usize>) {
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
                x.push(extract_features(&s)); y.push(li);
            }
        }
    }
    (x, y)
}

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

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-PREQUENTIAL-START ===");
    let t_load = Instant::now();
    let (x, y) = load();
    let n = x.len();
    println!("# E115 prequential — テスト1件追加→再学習→次1件を予測 を繰り返す");
    println!("\n総データ {} 件, 特徴次元 {}, 言語数 {}, データ読込 {} ms", n, F_DIM, n_class, t_load.elapsed().as_millis());

    let (mut tr, te) = split(n, 0.8, 0xBEEF);
    println!("初期 train={}, test_pool={}\n", tr.len(), te.len());
    println!("max_depth={}, min_samples={}\n", MAX_DEPTH, MIN_SAMPLES);

    // 初期木
    let t0 = Instant::now();
    let mut tree = build(&x, &y, &tr, n_class, 0);
    println!("初期学習 {} ms", t0.elapsed().as_millis());

    let mut csv = fs::File::create(format!("{OUT_DIR}/prequential.csv")).unwrap();
    writeln!(csv, "step,train_size,true,pred,correct,cum_acc,window50_acc,retrain_ms").unwrap();

    let mut correct_total = 0usize;
    let mut last50: Vec<u8> = Vec::new();
    let mut per_class_correct = vec![0u32; n_class];
    let mut per_class_total = vec![0u32; n_class];

    let total_t0 = Instant::now();
    for (step, &i) in te.iter().enumerate() {
        // 1) 現在の木で予測
        let pred = predict(&tree, &x[i]);
        let truth = y[i];
        let ok = pred == truth;
        if ok { correct_total += 1; }
        per_class_total[truth] += 1;
        if ok { per_class_correct[truth] += 1; }
        last50.push(if ok {1} else {0});
        if last50.len() > 50 { last50.remove(0); }
        let w50 = last50.iter().map(|&b| b as f32).sum::<f32>() / last50.len() as f32;

        // 2) train に追加 → 再学習
        tr.push(i);
        let rt = Instant::now();
        tree = build(&x, &y, &tr, n_class, 0);
        let rt_ms = rt.elapsed().as_millis();

        let cum = correct_total as f32 / (step + 1) as f32;
        writeln!(csv, "{},{},{},{},{},{:.4},{:.4},{}", step+1, tr.len(), cnames[truth], cnames[pred], if ok {1} else {0}, cum, w50, rt_ms).unwrap();

        if (step+1) % 10 == 0 || step+1 == te.len() {
            println!("step {:3}/{}  train={:3}  true={:10}  pred={:10}  {}  cum_acc={:.4}  w50={:.4}  retrain={}ms",
                step+1, te.len(), tr.len(), cnames[truth], cnames[pred],
                if ok {"✓"} else {"✗"}, cum, w50, rt_ms);
        }
    }
    let total_ms = total_t0.elapsed().as_millis();

    let final_acc = correct_total as f32 / te.len() as f32;
    println!("\n## 最終結果");
    println!("- 総 step:      {}", te.len());
    println!("- 正答数:       {} / {} = {:.4}", correct_total, te.len(), final_acc);
    println!("- 総処理時間:   {} ms ({} ms/step)", total_ms, total_ms / te.len() as u128);

    println!("\n## 言語別 (累計)");
    println!("| lang | acc | hits |");
    println!("|------|-----|------|");
    for c in 0..n_class {
        let t = per_class_total[c]; let h = per_class_correct[c];
        let a = if t > 0 { h as f32 / t as f32 } else { 0.0 };
        println!("| {} | {:.4} | {}/{} |", cnames[c], a, h, t);
    }

    // Markdown
    let mut md = String::new();
    md.push_str("# E115 prequential — オンライン追加再学習\n\n");
    md.push_str(&format!("- 初期 train: {} 件\n", te.len() + tr.len() - te.len() - 0)); // doh
    md.push_str(&format!("- step 数 (= test pool): {} 件\n", te.len()));
    md.push_str(&format!("- 各 step: 予測→正解確認→学習に追加→決定木再学習\n"));
    md.push_str(&format!("- max_depth={MAX_DEPTH}, min_samples={MIN_SAMPLES}\n\n"));
    md.push_str(&format!("## 累計精度: **{:.4}** ({}/{})\n\n", final_acc, correct_total, te.len()));
    md.push_str(&format!("- 総処理時間: {} ms (平均 {} ms/step)\n\n", total_ms, total_ms / te.len() as u128));
    md.push_str("## 言語別累計\n\n| lang | acc | hits |\n|------|-----|------|\n");
    for c in 0..n_class {
        let t = per_class_total[c]; let h = per_class_correct[c];
        let a = if t > 0 { h as f32 / t as f32 } else { 0.0 };
        md.push_str(&format!("| {} | {:.4} | {}/{} |\n", cnames[c], a, h, t));
    }
    md.push_str(&format!("\n## CSV: `prequential.csv`\n\n列: step, train_size, true, pred, correct, cum_acc, window50_acc, retrain_ms\n"));
    fs::write(format!("{OUT_DIR}/prequential.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/prequential.{{csv, md}}");
    println!("=== E115-PREQUENTIAL-END ===");
}
