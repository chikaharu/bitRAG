/// E115-CIRCULANT: 4n=1024 環状 CW を 1bit ずつ shift → 循環行列
///
/// 入力: 既存 (n_gram=4 / NBITS=1024) の cyclic コンテキストウィンドウ
/// 操作: CW サイズ w = 2^n (n=0..10) 毎に、1024 行 × w 列 の循環行列を生成
///        row[s] = bs を s bit 環状右シフトしたうち下位 w bit
///        (skip = 1, つまり連続 1bit shift)
///
/// 計測 (per file):
///   - distinct_rows : 循環行列内ユニーク行数 (情報量)
///   - mean_pop     : 行 popcount の平均
///   - all_one_rows : popcount==w の行数
///   - all_zero_rows: popcount==0 の行数
///   - min_pop, max_pop
///
/// 出力: 各クラス avg を tabulate
///
/// 純整数演算 (シフト, popcount, ハッシュは集合化のみ)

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

// ─── tokenizer + bitset (E115 と同等)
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

/// 環状右シフト: bs を s bit シフト
fn cyclic_shift(bs: &[u64; NW], s: usize) -> [u64; NW] {
    let s = s % NBITS;
    let word_off = s / 64;
    let bit_off  = s % 64;
    let mut out = [0u64; NW];
    if bit_off == 0 {
        for i in 0..NW {
            // out[i] = bs[(i + word_off) % NW]  (右シフトは src 側が +word_off)
            out[i] = bs[(i + word_off) % NW];
        }
    } else {
        for i in 0..NW {
            let lo = bs[(i + word_off) % NW];
            let hi = bs[(i + word_off + 1) % NW];
            out[i] = (lo >> bit_off) | (hi << (64 - bit_off));
        }
    }
    out
}

/// 下位 w bit を取り出して row フィンガープリント (Vec<u64>) に
fn extract_low_bits(bs: &[u64; NW], w: usize) -> Vec<u64> {
    let words = (w + 63) / 64;
    let mut row = vec![0u64; words];
    for i in 0..words {
        if i + 1 < words {
            row[i] = bs[i];
        } else {
            // 末尾語: 残り bit のみマスク
            let rem = w - i*64;
            let mask = if rem == 64 { u64::MAX } else { (1u64 << rem) - 1 };
            row[i] = bs[i] & mask;
        }
    }
    row
}

fn popcount_row(row: &[u64]) -> u32 {
    row.iter().map(|w| w.count_ones()).sum()
}

#[derive(Default, Clone, Copy)]
struct Stats {
    distinct: u32,
    mean_pop: f64,
    min_pop: u32,
    max_pop: u32,
    all_zero: u32,
    all_one: u32,
}

/// CW サイズ w で循環行列 (1024 行 × w 列) を構築し統計量を返す
fn analyze(bs: &[u64; NW], w: usize) -> Stats {
    let mut set: HashSet<Vec<u64>> = HashSet::new();
    let mut sum_pop: u64 = 0;
    let mut min_pop = u32::MAX;
    let mut max_pop = 0u32;
    let mut all_zero = 0u32;
    let mut all_one = 0u32;

    for s in 0..NBITS {
        let shifted = cyclic_shift(bs, s);
        let row = extract_low_bits(&shifted, w);
        let p = popcount_row(&row);
        sum_pop += p as u64;
        if p < min_pop { min_pop = p; }
        if p > max_pop { max_pop = p; }
        if p == 0 { all_zero += 1; }
        if p == w as u32 { all_one += 1; }
        set.insert(row);
    }

    Stats {
        distinct: set.len() as u32,
        mean_pop: sum_pop as f64 / NBITS as f64,
        min_pop, max_pop, all_zero, all_one,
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

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-CIRCULANT-OUT-START ===");
    println!("# E115-CIRCULANT: 4n=1024 環状CW を 1bit shift → 循環行列");
    println!("# CW size w = 2^n (n=0..10) = 1,2,4,...,1024");
    println!("# skip=1, rows=1024 (= NBITS)\n");

    let t0 = Instant::now();
    let (x, y) = load();
    let n = x.len();
    println!("総 {} 件 読込 {} ms\n", n, t0.elapsed().as_millis());

    // クラスごとに stats を集計 (mean over files in class)
    // n=0..10 → CW=1..1024
    let widths: Vec<usize> = (0..=10).map(|n| 1usize << n).collect();

    // accum[class][n_idx] = (distinct_sum, mean_pop_sum, all_zero_sum, all_one_sum, min_min, max_max, count)
    let mut accum: Vec<Vec<(u64, f64, u64, u64, u32, u32, u32)>> =
        vec![vec![(0,0.0,0,0,u32::MAX,0,0); widths.len()]; n_class];

    let comp_t0 = Instant::now();
    for (i, bs) in x.iter().enumerate() {
        let c = y[i];
        for (wi, &w) in widths.iter().enumerate() {
            let st = analyze(bs, w);
            let a = &mut accum[c][wi];
            a.0 += st.distinct as u64;
            a.1 += st.mean_pop;
            a.2 += st.all_zero as u64;
            a.3 += st.all_one as u64;
            if st.min_pop < a.4 { a.4 = st.min_pop; }
            if st.max_pop > a.5 { a.5 = st.max_pop; }
            a.6 += 1;
        }
    }
    let comp_ms = comp_t0.elapsed().as_millis();
    println!("循環行列生成 + 統計算出: {} ms ({} 件 × {} CW = {} matrix)\n",
        comp_ms, n, widths.len(), n * widths.len());

    // ─── 表 (per-class)
    for c in 0..n_class {
        println!("## クラス: {} ({} 件)", cnames[c], accum[c][0].6);
        println!("| n | CW=2^n | distinct/1024 | mean_pop | min_pop | max_pop | all_zero rows | all_one rows |");
        println!("|---|--------|---------------|----------|---------|---------|---------------|--------------|");
        for (wi, &w) in widths.iter().enumerate() {
            let a = &accum[c][wi];
            let cnt = a.6 as f64;
            let dist = a.0 as f64 / cnt;
            let mp   = a.1 / cnt;
            let az   = a.2 as f64 / cnt;
            let ao   = a.3 as f64 / cnt;
            println!("| {} | {} | {:.1}/{} | {:.2}/{} | {} | {} | {:.1} | {:.1} |",
                wi, w, dist, NBITS, mp, w, a.4, a.5, az, ao);
        }
        println!();
    }

    // ─── 全クラス横並び比較 (distinct rows per CW)
    println!("## クラス間比較: distinct rows per CW (大=情報多)");
    print!("| n | CW |");
    for c in 0..n_class { print!(" {} |", cnames[c]); }
    println!();
    print!("|---|---|");
    for _ in 0..n_class { print!("---|"); }
    println!();
    for (wi, &w) in widths.iter().enumerate() {
        print!("| {} | {} |", wi, w);
        for c in 0..n_class {
            let a = &accum[c][wi];
            print!(" {:.1} |", a.0 as f64 / a.6 as f64);
        }
        println!();
    }

    println!("\n## クラス間比較: mean_pop / CW (= bit 占有率)");
    print!("| n | CW |");
    for c in 0..n_class { print!(" {} |", cnames[c]); }
    println!();
    print!("|---|---|");
    for _ in 0..n_class { print!("---|"); }
    println!();
    for (wi, &w) in widths.iter().enumerate() {
        print!("| {} | {} |", wi, w);
        for c in 0..n_class {
            let a = &accum[c][wi];
            let mp = a.1 / a.6 as f64;
            print!(" {:.4} |", mp / w as f64);
        }
        println!();
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-CIRCULANT — 4n=1024 環状CW × 1bit shift × 循環行列\n\n");
    md.push_str("- 入力: n_gram=4 / NBITS=1024 の cyclic context window bitset\n");
    md.push_str("- 各 CW サイズ w = 2^n (n=0..10) で 1024 行 × w 列 の循環行列を生成\n");
    md.push_str("- skip=1 (連続 1bit shift)\n");
    md.push_str(&format!("- 全 {} 件 × 11 CW = {} matrix を {} ms で計算\n\n", n, n * widths.len(), comp_ms));
    md.push_str("## クラス間 distinct rows 比較\n\n| n | CW |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str("\n|---|---|");
    for _ in 0..n_class { md.push_str("---|"); }
    md.push('\n');
    for (wi, &w) in widths.iter().enumerate() {
        md.push_str(&format!("| {} | {} |", wi, w));
        for c in 0..n_class {
            let a = &accum[c][wi];
            md.push_str(&format!(" {:.1} |", a.0 as f64 / a.6 as f64));
        }
        md.push('\n');
    }
    md.push_str("\n## クラス間 mean_pop / CW (bit 占有率)\n\n| n | CW |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str("\n|---|---|");
    for _ in 0..n_class { md.push_str("---|"); }
    md.push('\n');
    for (wi, &w) in widths.iter().enumerate() {
        md.push_str(&format!("| {} | {} |", wi, w));
        for c in 0..n_class {
            let a = &accum[c][wi];
            md.push_str(&format!(" {:.4} |", a.1 / a.6 as f64 / w as f64));
        }
        md.push('\n');
    }
    fs::write(format!("{OUT_DIR}/circulant.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/circulant.md");
    println!("=== E115-CIRCULANT-OUT-END ===");
}
