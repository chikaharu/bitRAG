/// E115-NGRAM-SWEEP: n_gram = 1..32 で baseline XCORR を全掃引
///
/// 各 n_gram で:
///   - tokenize → bitset (NBITS=1024)
///   - train: global IDF² × col-sum (E115-XCORR-BLOCK 同等)
///   - test: 80/20 split, テスト精度 + 予測分布
///   - クラス別占有率 (mean popcount / NBITS)

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

const NW: usize = 16;
const NBITS: usize = NW * 64;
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

/// 全トークンを一度抽出 (n_gram は使うときだけ可変窓で hash)
fn tokenize_all(src: &str) -> Vec<String> {
    let mut tok = IncTokenizer::new();
    let mut out = Vec::new();
    for c in src.chars() { for t in tok.feed(c) { out.push(t); } }
    for t in tok.flush() { out.push(t); }
    out
}

/// n_gram サイズ ng で bitset 構築 (skip=1)
fn build_bitset(tokens: &[String], ng: usize) -> [u64; NW] {
    let mut bs = [0u64; NW];
    if tokens.len() < ng { return bs; }
    for i in 0..=tokens.len().saturating_sub(ng) {
        let mut buf = Vec::new();
        for j in 0..ng {
            buf.extend_from_slice(tokens[i+j].as_bytes());
            buf.push(0);
        }
        let bit = (fnv64(&buf) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
    }
    bs
}

fn load_tokens() -> (Vec<Vec<String>>, Vec<usize>) {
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
                x.push(tokenize_all(&s)); y.push(li);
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

fn df_table(rows: &[[u64; NW]], idx: &[usize]) -> Vec<u32> {
    let mut df = vec![0u32; NBITS];
    for &i in idx {
        for b in 0..NBITS { if (rows[i][b/64] >> (b%64)) & 1 == 1 { df[b] += 1; } }
    }
    df
}
fn idf2_from_df(df: &[u32], n: u32) -> Vec<u32> {
    let mut idf2 = vec![0u32; NBITS];
    for b in 0..NBITS {
        if df[b] == 0 { continue; }
        let r = n.max(1) / df[b].max(1);
        if r <= 1 { continue; }
        let l = 31 - r.leading_zeros();
        idf2[b] = l * l;
    }
    idf2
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

    println!("=== E115-NGRAM-SWEEP-OUT-START ===");
    println!("# E115-NGRAM-SWEEP: n_gram=1..32 で XCORR baseline\n");

    let t0 = Instant::now();
    let (toks, y) = load_tokens();
    let n = toks.len();
    println!("総 {} 件 tokenize {} ms\n", n, t0.elapsed().as_millis());

    let (tr, te) = split(n, 4, 5, 0xBEEF);
    let totals_per_c: Vec<u32> = (0..n_class).map(|c| tr.iter().filter(|&&i| y[i]==c).count() as u32).collect();
    let prod: u128 = totals_per_c.iter().map(|&t| t.max(1) as u128).product();

    println!("train={} test={}", tr.len(), te.len());
    println!("クラス分布 (train): {:?}\n", cnames.iter().zip(totals_per_c.iter()).collect::<Vec<_>>());

    println!("## 全体結果");
    println!("| n | bitset_ms | テスト精度 | 占有率 mean | 予測分布 (rust/c/go/js/py) | per-class accuracy |");
    println!("|---|-----------|-----------|------------|---------------------------|--------------------|");

    let mut all = Vec::new();
    for ng in 1..=32 {
        let t1 = Instant::now();
        let bsets: Vec<[u64; NW]> = toks.iter().map(|t| build_bitset(t, ng)).collect();
        let bs_ms = t1.elapsed().as_millis();

        // global IDF² + per-class agg (= per-class df)
        let mut aggs: Vec<Vec<u32>> = vec![vec![0u32; NBITS]; n_class];
        for &i in &tr {
            for b in 0..NBITS {
                if (bsets[i][b/64] >> (b%64)) & 1 == 1 { aggs[y[i]][b] += 1; }
            }
        }
        let global_df: Vec<u32> = (0..NBITS).map(|b| (0..n_class).map(|c| aggs[c][b]).sum()).collect();
        let idf2 = idf2_from_df(&global_df, tr.len() as u32);

        // 占有率 = mean popcount / NBITS (across all train samples)
        let pop_total: u64 = tr.iter().map(|&i| bsets[i].iter().map(|w| w.count_ones() as u64).sum::<u64>()).sum();
        let occ_mean = pop_total as f64 / tr.len() as f64 / NBITS as f64;

        // 予測
        let mut conf = vec![vec![0u32; n_class]; n_class];
        let mut pred_cnt = vec![0u32; n_class];
        let mut ok = 0usize;
        for &i in &te {
            let mut best = 0usize; let mut best_num: u128 = 0;
            for c in 0..n_class {
                let raw = xcorr(&bsets[i], &idf2, &aggs[c]);
                let t = totals_per_c[c].max(1) as u128;
                let num = raw * (prod / t);
                if num > best_num { best_num = num; best = c; }
            }
            conf[y[i]][best] += 1;
            pred_cnt[best] += 1;
            if best == y[i] { ok += 1; }
        }
        let acc = ok as f64 / te.len() as f64;

        // per-class accuracy
        let pc_acc: Vec<f64> = (0..n_class).map(|c| {
            let t: u32 = conf[c].iter().sum();
            if t == 0 { 0.0 } else { conf[c][c] as f64 / t as f64 }
        }).collect();

        let pred_str: Vec<String> = pred_cnt.iter().map(|v| v.to_string()).collect();
        let pc_str: Vec<String> = pc_acc.iter().map(|v| format!("{:.2}", v)).collect();

        println!("| {} | {} | **{:.4}** | {:.3} | [{}] | [{}] |",
            ng, bs_ms, acc, occ_mean, pred_str.join("/"), pc_str.join("/"));

        all.push((ng, acc, occ_mean, pred_cnt, pc_acc));
    }

    // ─── ハイライト
    let best = all.iter().max_by(|a,b| a.1.partial_cmp(&b.1).unwrap()).unwrap();
    let worst = all.iter().min_by(|a,b| a.1.partial_cmp(&b.1).unwrap()).unwrap();
    println!("\n## ハイライト");
    println!("- 最良: n={} acc={:.4}", best.0, best.1);
    println!("- 最悪: n={} acc={:.4}", worst.0, worst.1);

    // バランスの良い予測分布 (max - min が小さい)
    let mut bal: Vec<(usize, u32, f64)> = all.iter().map(|(n, acc, _, pc, _)| {
        let mx = *pc.iter().max().unwrap();
        let mn = *pc.iter().min().unwrap();
        (*n, mx - mn, *acc)
    }).collect();
    bal.sort_by_key(|t| t.1);
    println!("\n## 予測分布バランス Top-5 (max-min が小さい = 偏り少)");
    println!("| n | spread (max-min) | acc |");
    println!("|---|-----------------|-----|");
    for (n, sp, acc) in bal.iter().take(5) {
        println!("| {} | {} | {:.4} |", n, sp, acc);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-NGRAM-SWEEP — n_gram 1..32 baseline XCORR\n\n");
    md.push_str("| n | テスト精度 | 占有率 mean | 予測分布 (rust/c/go/js/py) | per-class acc |\n|---|-----------|-------------|----------------------------|----------------|\n");
    for (n, acc, occ, pc, pca) in &all {
        let ps: Vec<String> = pc.iter().map(|v| v.to_string()).collect();
        let pas: Vec<String> = pca.iter().map(|v| format!("{:.2}", v)).collect();
        md.push_str(&format!("| {} | **{:.4}** | {:.3} | [{}] | [{}] |\n", n, acc, occ, ps.join("/"), pas.join("/")));
    }
    md.push_str(&format!("\n## ハイライト\n- 最良: n={} acc={:.4}\n- 最悪: n={} acc={:.4}\n", best.0, best.1, worst.0, worst.1));
    fs::write(format!("{OUT_DIR}/ngram_sweep.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/ngram_sweep.md");
    println!("=== E115-NGRAM-SWEEP-OUT-END ===");
}
