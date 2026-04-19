/// E115-MATRIX: カウンタを標準基底完全展開行列で表現
///
/// counter[b] = Σ_i M[i][b] を「潰す前」の M ∈ {0,1}^(n_c × NBITS) として保持
///
/// 各サンプル bitset = Σ_b bit · e_b (標準基底展開)
/// クラス c 行列 M_c = サンプルを行に積んだ完全展開
///
/// 計測 (per-class):
///   - shape (n_c × NBITS)
///   - column-sum = 旧 counter (検証)
///   - row-sum    = popcount per sample (= サンプル毎の bit 立ち数)
///   - distinct rows
///   - GF(2) rank (Z/2 上のランク = 線形独立な行数)
///   - all-1 columns (全件で立つ bit = ubiquitous)
///   - all-0 columns (全件で立たない bit = absent)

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

// ─── tokenizer (同等)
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

/// GF(2) ランク (Gaussian elimination over Z/2)
/// 行: [u64; NW], 列: 1024 bit
fn gf2_rank(rows: &[[u64; NW]]) -> usize {
    let mut m: Vec<[u64; NW]> = rows.to_vec();
    let mut rank = 0;
    let mut pivot_row = 0;
    'outer: for col in 0..NBITS {
        let w = col / 64; let b = col % 64;
        // pivot 探索
        let mut piv = None;
        for r in pivot_row..m.len() {
            if (m[r][w] >> b) & 1 == 1 { piv = Some(r); break; }
        }
        let p = match piv { Some(r) => r, None => continue };
        m.swap(pivot_row, p);
        // 他行を消去
        for r in 0..m.len() {
            if r != pivot_row && (m[r][w] >> b) & 1 == 1 {
                for k in 0..NW { m[r][k] ^= m[pivot_row][k]; }
            }
        }
        rank += 1;
        pivot_row += 1;
        if pivot_row == m.len() { break 'outer; }
    }
    rank
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-MATRIX-OUT-START ===");
    println!("# E115-MATRIX: カウンタを標準基底完全展開行列で\n");

    let t0 = Instant::now();
    let (x, y) = load();
    println!("総 {} 件 読込 + bitset {} ms\n", x.len(), t0.elapsed().as_millis());

    // クラス別に行列 M_c を構築 (Vec<[u64; NW]>, 行数 = n_c)
    let mut mats: Vec<Vec<[u64; NW]>> = vec![Vec::new(); n_class];
    for (i, &c) in y.iter().enumerate() { mats[c].push(x[i]); }

    println!("## クラス別 完全展開行列 M_c ∈ {{0,1}}^(n_c × {})\n", NBITS);
    println!("| lang | n_c | 行列bit | col-sum max | col-sum mean | row-sum max | row-sum mean | distinct rows | GF(2) rank | all-1 列 | all-0 列 |");
    println!("|------|-----|---------|-------------|--------------|-------------|--------------|---------------|------------|---------|---------|");

    for c in 0..n_class {
        let m = &mats[c];
        let n_c = m.len();
        let mat_bits = n_c * NBITS;

        // 列和 (= 旧 counter)
        let mut col = vec![0u32; NBITS];
        for row in m {
            for b in 0..NBITS {
                if (row[b/64] >> (b%64)) & 1 == 1 { col[b] += 1; }
            }
        }
        let col_max  = *col.iter().max().unwrap_or(&0);
        let col_mean = col.iter().sum::<u32>() as f64 / NBITS as f64;
        let all_1    = col.iter().filter(|&&v| v as usize == n_c).count();
        let all_0    = col.iter().filter(|&&v| v == 0).count();

        // 行和 (= popcount per sample)
        let row_pops: Vec<u32> = m.iter().map(|r| r.iter().map(|w| w.count_ones()).sum()).collect();
        let row_max  = *row_pops.iter().max().unwrap_or(&0);
        let row_mean = row_pops.iter().sum::<u32>() as f64 / n_c as f64;

        // distinct rows
        let mut set: HashSet<[u64; NW]> = HashSet::new();
        for r in m { set.insert(*r); }
        let distinct = set.len();

        // GF(2) rank
        let t = Instant::now();
        let rank = gf2_rank(m);
        let rank_ms = t.elapsed().as_millis();

        println!("| {} | {} | {} | {} | {:.1} | {} | {:.1} | {} | **{}** ({}ms) | {} | {} |",
            cnames[c], n_c, mat_bits, col_max, col_mean, row_max, row_mean, distinct, rank, rank_ms, all_1, all_0);
    }

    // ─── サマリ: rank が n_c に届かない場合は線形従属あり (= 重複/類似サンプル)
    println!("\n## 解釈");
    println!("- col-sum = 旧 counter (E115-XCORR-BLOCK と完全一致)");
    println!("- row-sum = サンプル毎の popcount (bit 立ち数)");
    println!("- GF(2) rank: 行ベクトルのうち Z/2 上で線形独立な数");
    println!("    rank = n_c なら 全サンプル独立 (全行が異なる方向)");
    println!("    rank < n_c なら 線形従属 (= 一部サンプルが他の XOR で表現可能)");
    println!("- all-1 列: 全 n_c 件で立つ bit (ubiquitous, IDF²=0)");
    println!("- all-0 列: 全 n_c 件で立たない bit (該クラスで一度も観測なし)");

    // ─── 全データ統合行列 (n=787) のランクも参考に
    println!("\n## 統合行列 M ∈ {{0,1}}^({} × {})", x.len(), NBITS);
    let t = Instant::now();
    let total_rank = gf2_rank(&x);
    println!("- GF(2) rank = **{}** ({}ms)", total_rank, t.elapsed().as_millis());
    println!("  → {} 行のうち線形独立は {} (NBITS={} 上限)", x.len(), total_rank, NBITS);

    println!("\n=== E115-MATRIX-OUT-END ===");
}
