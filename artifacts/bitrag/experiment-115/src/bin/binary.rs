/// E115-BINARY: 5 クラス問題を 1-vs-rest の 5 つの二値分類タスクに分解
///
/// 各言語 L について:
///   - positive = L のサンプル
///   - negative = それ以外 4 言語をまとめたサンプル
///   - XCORR baseline (n_gram=1, global IDF² × col-sum) で予測
///   - precision / recall / F1 / accuracy / 混同行列 を報告
///
/// n_gram=1 を採用 (E115-NGRAM-SWEEP で最良 = 46.84%)

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 1;
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];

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

fn col_sum(rows: &[[u64; NW]], idx: &[usize]) -> Vec<u32> {
    let mut s = vec![0u32; NBITS];
    for &i in idx {
        for b in 0..NBITS { if (rows[i][b/64] >> (b%64)) & 1 == 1 { s[b] += 1; } }
    }
    s
}
fn idf2(df: &[u32], n: u32) -> Vec<u32> {
    let mut v = vec![0u32; NBITS];
    for b in 0..NBITS {
        if df[b] == 0 { continue; }
        let r = n.max(1) / df[b].max(1);
        if r <= 1 { continue; }
        let l = 31 - r.leading_zeros();
        v[b] = l * l;
    }
    v
}
fn xcorr(x: &[u64; NW], w: &[u32], agg: &[u32]) -> u128 {
    let mut s: u128 = 0;
    for word in 0..NW {
        let mut wv = x[word];
        while wv != 0 {
            let j = wv.trailing_zeros() as usize;
            let b = word*64 + j;
            s += (w[b] as u128) * (agg[b] as u128);
            wv &= wv - 1;
        }
    }
    s
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-BINARY-OUT-START ===");
    println!("# E115-BINARY: 1-vs-rest 二値分類 (n_gram=1)\n");

    let t0 = Instant::now();
    let (x, y) = load();
    let n = x.len();
    println!("総 {} 件 読込 {} ms\n", n, t0.elapsed().as_millis());

    let (tr, te) = split(n, 4, 5, 0xBEEF);
    println!("train={} test={}\n", tr.len(), te.len());

    println!("## 1-vs-rest 二値分類 (各言語をターゲットに)\n");
    println!("| target | n_pos | n_neg | TP | FP | TN | FN | precision | recall | F1 | accuracy |");
    println!("|--------|-------|-------|----|----|----|----|-----------|--------|----|----|");

    let mut macro_p = 0f64; let mut macro_r = 0f64; let mut macro_f1 = 0f64;
    let mut all_results = Vec::new();

    let global_df = col_sum(&x, &tr);
    let global_idf2 = idf2(&global_df, tr.len() as u32);

    for target in 0..n_class {
        // 二値ラベル: positive = target, negative = それ以外
        let pos_idx: Vec<usize> = tr.iter().copied().filter(|&i| y[i] == target).collect();
        let neg_idx: Vec<usize> = tr.iter().copied().filter(|&i| y[i] != target).collect();
        let n_pos = pos_idx.len();
        let n_neg = neg_idx.len();

        // 学習: pos / neg の col-sum (= df)
        let agg_pos = col_sum(&x, &pos_idx);
        let agg_neg = col_sum(&x, &neg_idx);

        // 予測: score_pos / n_pos vs score_neg / n_neg を整数比較
        // score * 相手の n を比較
        let mut tp = 0u32; let mut fp = 0u32; let mut tn = 0u32; let mut fn_ = 0u32;
        for &i in &te {
            let sp = xcorr(&x[i], &global_idf2, &agg_pos);
            let sn = xcorr(&x[i], &global_idf2, &agg_neg);
            // sp / n_pos vs sn / n_neg  ⇔  sp * n_neg vs sn * n_pos
            let pred_pos = sp * (n_neg as u128) > sn * (n_pos as u128);
            let truth = y[i] == target;
            match (truth, pred_pos) {
                (true,  true)  => tp += 1,
                (false, true)  => fp += 1,
                (false, false) => tn += 1,
                (true,  false) => fn_ += 1,
            }
        }
        let p = if tp + fp > 0 { tp as f64 / (tp + fp) as f64 } else { 0.0 };
        let r = if tp + fn_ > 0 { tp as f64 / (tp + fn_) as f64 } else { 0.0 };
        let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
        let acc = (tp + tn) as f64 / te.len() as f64;
        macro_p += p; macro_r += r; macro_f1 += f1;

        println!("| **{}** | {} | {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |",
            cnames[target], n_pos, n_neg, tp, fp, tn, fn_, p, r, f1, acc);
        all_results.push((cnames[target], n_pos, n_neg, tp, fp, tn, fn_, p, r, f1, acc));
    }

    macro_p /= n_class as f64; macro_r /= n_class as f64; macro_f1 /= n_class as f64;
    println!("\n## マクロ平均");
    println!("| precision | recall | F1 |");
    println!("|-----------|--------|-----|");
    println!("| {:.3} | {:.3} | **{:.3}** |", macro_p, macro_r, macro_f1);

    // ─── chance baseline (常に多数派 negative と予測したときの accuracy)
    println!("\n## chance baseline (常に negative を予測)");
    println!("| target | chance acc | F1 改善 |");
    println!("|--------|-----------|---------|");
    for r in &all_results {
        let n_pos = r.1 as f64; let n_neg = r.2 as f64;
        let chance_acc_test = (te.len() as f64 - r.3 as f64 - r.6 as f64) / te.len() as f64; // tn + fp from test = test-pos
        // 単純化: 全 negative 予測の test acc
        let test_pos = te.iter().filter(|&&i| y[i] == LANGS.iter().position(|(l,_)| *l == r.0).unwrap()).count();
        let chance_neg = (te.len() - test_pos) as f64 / te.len() as f64;
        println!("| {} | {:.3} | {:.3} → {:.3} |", r.0, chance_neg, chance_neg, r.10);
        let _ = (n_pos, n_neg, chance_acc_test);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-BINARY — 1-vs-rest 二値分類\n\n");
    md.push_str(&format!("- n_gram = {}\n- データ: {} 件 (train={}, test={})\n\n", N_GRAM, n, tr.len(), te.len()));
    md.push_str("## 結果\n\n| target | n_pos | n_neg | TP | FP | TN | FN | P | R | F1 | acc |\n|--------|-------|-------|----|----|----|----|---|---|----|----|\n");
    for r in &all_results {
        md.push_str(&format!("| **{}** | {} | {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |\n",
            r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10));
    }
    md.push_str(&format!("\n## マクロ平均\n\n- precision: {:.3}\n- recall: {:.3}\n- **F1: {:.3}**\n", macro_p, macro_r, macro_f1));
    fs::write(format!("{OUT_DIR}/binary.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/binary.md");
    println!("=== E115-BINARY-OUT-END ===");
}
