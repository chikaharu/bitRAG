/// E113: bitRAG CLI バッチアプリ
///
/// 用途:
///   experiment-38 の 5 buggy ファイルから、ランダム位置で n=4 環シフト ±k bit
///   による合成摂動を 10000 件生成し、XCORR+IDF² で source 分類精度を測定。
///
/// 入出力:
///   入力: artifacts/bitrag/experiment-38/rust_ui_dataset/*.rs (5件)
///         artifacts/bitrag/experiment-112/gold_fixed/*.rs       (4件: real gold)
///   出力: artifacts/bitrag/experiment-113/results/{report.md,confusion.csv}
///
/// CLI 引数:
///   e113_batch [N]   -- N = 生成数 (default 10000)
///   e113_batch 10000 --seed 42

use std::collections::HashMap;
use std::env;
use std::fs;
use std::time::Instant;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_FIXED: &str = "artifacts/bitrag/experiment-112/gold_fixed";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-113/results";

const NW: usize    = 64;          // u64 64個 = 4096 bit
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];

// ─────────────────────────────────────── トークナイザ + ngram bitset (E112 移植)

fn tokenize(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            let mut j = i; while j < n && chars[j].is_whitespace() { j += 1; }
            if chars[i..j].contains(&'\n') { toks.push("\n".into()); }
            i = j;
        } else if c.is_alphabetic() || c == '_' {
            let mut j = i; while j < n && (chars[j].is_alphanumeric() || chars[j]=='_') { j += 1; }
            toks.push(chars[i..j].iter().collect()); i = j;
        } else if c.is_ascii_digit() {
            let mut j = i; while j < n && (chars[j].is_ascii_digit() || chars[j]=='.') { j += 1; }
            toks.push(chars[i..j].iter().collect()); i = j;
        } else {
            toks.push(c.to_string()); i += 1;
        }
    }
    toks
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

fn ngram_bitset(toks: &[String]) -> [u64; NW] {
    let mut bs = [0u64; NW];
    if toks.len() < N_GRAM { return bs; }
    for w in toks.windows(N_GRAM) {
        let mut buf = Vec::new();
        for t in w { buf.extend_from_slice(t.as_bytes()); buf.push(0); }
        let bit = (fnv64(&buf) as usize) % NBITS;
        bs[bit / 64] |= 1u64 << (bit % 64);
    }
    bs
}

fn popcount(bs: &[u64; NW]) -> u32 { bs.iter().map(|w| w.count_ones()).sum() }

fn and_bs(a: &[u64; NW], b: &[u64; NW]) -> [u64; NW] {
    let mut o = [0u64; NW]; for i in 0..NW { o[i] = a[i] & b[i]; } o
}

// ─────────────────────────────────────── ランダム位置 × n=4 環シフト ±k

/// xorshift64* 純整数 RNG
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self { Self(seed.max(1)) }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

/// pos∈[0,NBITS) を中心に幅 width の窓を取り出し、k bit 環シフトして書き戻す。
/// 4096-bit 全体を巡回シフトするのではなく、局所窓のみシフト = ランダム位置摂動。
fn perturb(bs: &[u64; NW], pos: usize, width: usize, k: i32) -> [u64; NW] {
    let mut out = *bs;
    if width == 0 { return out; }
    let w = width.min(NBITS);
    // 窓の bit を vec<bool> に取り出し
    let mut window = Vec::with_capacity(w);
    for i in 0..w {
        let p = (pos + i) % NBITS;
        window.push((bs[p/64] >> (p%64)) & 1 == 1);
    }
    // 巡回シフト
    let kk = ((k.rem_euclid(w as i32)) as usize) % w;
    let mut rotated = vec![false; w];
    for i in 0..w { rotated[(i + kk) % w] = window[i]; }
    // 書き戻し
    for i in 0..w {
        let p = (pos + i) % NBITS;
        if rotated[i] { out[p/64] |=  1u64 << (p%64); }
        else          { out[p/64] &= !(1u64 << (p%64)); }
    }
    out
}

// ─────────────────────────────────────── IDF² + XCORR

fn idf2_table(golds: &[[u64; NW]]) -> Vec<u32> {
    let n = golds.len() as u32;
    let mut df = vec![0u32; NBITS];
    for g in golds {
        for b in 0..NBITS { if (g[b/64] >> (b%64)) & 1 == 1 { df[b] += 1; } }
    }
    df.iter().map(|&d| if d == 0 { 0 } else {
        let r = (n as f64 / d as f64).log2().max(0.0);
        (r * r * 1024.0) as u32
    }).collect()
}

fn xcorr(buggy: &[u64; NW], variant: &[u64; NW], idf2: &[u32]) -> u64 {
    let inter = and_bs(buggy, variant);
    let mut s = 0u64;
    for b in 0..NBITS {
        if (inter[b/64] >> (b%64)) & 1 == 1 { s += idf2[b] as u64; }
    }
    s
}

// ─────────────────────────────────────── メイン

fn parse_args() -> (usize, u64) {
    let args: Vec<String> = env::args().collect();
    let mut n: usize = 10000;
    let mut seed: u64 = 0xC0FFEE;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => { seed = args.get(i+1).and_then(|s| s.parse().ok()).unwrap_or(seed); i += 2; }
            s => { if let Ok(v) = s.parse::<usize>() { n = v; } i += 1; }
        }
    }
    (n, seed)
}

fn main() {
    let (n_total, seed) = parse_args();
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("=== E113-OUT-START ===");
    println!("# E113 bitRAG CLI: 10000 件 ランダム位置 × n=4 環シフト ±k bit");
    println!("  N = {}  seed = 0x{:X}", n_total, seed);

    // ── 5 buggy + 4 gold をロード, bitset 化
    let buggy_files: Vec<&str> = FILES.iter().copied().chain(["typeid-consistency"]).collect();
    let mut buggy_bs: Vec<[u64; NW]> = Vec::new();
    for n in &buggy_files {
        let s = fs::read_to_string(format!("{DATASET}/{n}.rs")).unwrap();
        buggy_bs.push(ngram_bitset(&tokenize(&s)));
    }
    let mut gold_bs: Vec<[u64; NW]> = Vec::new();
    for n in FILES {
        let s = fs::read_to_string(format!("{GOLD_FIXED}/{n}.rs")).unwrap();
        gold_bs.push(ngram_bitset(&tokenize(&s)));
    }
    let n_src = buggy_bs.len(); // 5
    let n_gold = gold_bs.len(); // 4

    let idf2 = idf2_table(&gold_bs);
    let idf_nz = idf2.iter().filter(|&&v| v>0).count();
    println!("\n## 設定");
    println!("  source 数:        {} (buggy)", n_src);
    println!("  gold 数:          {}",        n_gold);
    println!("  bitset:           {} u64 = {} bit", NW, NBITS);
    println!("  N_GRAM:           {}",        N_GRAM);
    println!("  IDF² > 0 bit数:   {}",        idf_nz);

    // ── 摂動生成 + 分類
    println!("\n## バッチ実行");
    let t0 = Instant::now();
    let mut rng = Rng::new(seed);

    // 集計: confusion[true_src][predicted_gold]
    let mut confusion: Vec<Vec<u32>> = vec![vec![0; n_gold + 1]; n_src]; // +1 = 「該当 gold 無し (typeid-consistency)」
    let mut hits  = 0u32;
    let mut misses = 0u32;
    let mut total_xcorr_self = 0u64;
    let mut total_xcorr_top  = 0u64;

    let per_src = n_total / n_src;
    let mut counts_per_src = vec![0u32; n_src];

    for i in 0..n_total {
        let src = (i % n_src) as usize;
        counts_per_src[src] += 1;

        // ランダム位置 + ランダム幅 [4..256] + 振幅 k∈{-3,-2,-1,1,2,3}
        let pos    = (rng.next() as usize) % NBITS;
        let width  = 4 + (rng.range(253) as usize);              // 4..256
        let k_idx  = rng.range(6) as i32;                         // 0..5
        let k = match k_idx { 0=>-3, 1=>-2, 2=>-1, 3=>1, 4=>2, _=>3 };

        let perturbed = perturb(&buggy_bs[src], pos, width, k);

        // 全 gold に XCORR → argmax
        let mut best = (0usize, 0u64);
        for g in 0..n_gold {
            let s = xcorr(&perturbed, &gold_bs[g], &idf2);
            if s > best.1 { best = (g, s); }
        }

        // 真の正解: source が FILES の何番目か (FILES と同名 gold が正解)
        // typeid-consistency (src=4) は gold 無し → 該当 idx = n_gold
        let true_gold = if src < n_gold { src } else { n_gold };

        // self-XCORR (摂動なし source × 該当 gold)
        if src < n_gold {
            total_xcorr_self += xcorr(&buggy_bs[src], &gold_bs[src], &idf2);
        }
        total_xcorr_top += best.1;

        confusion[src][best.0] += 1;
        if true_gold == best.0 { hits += 1; } else { misses += 1; }

        if (i + 1) % 1000 == 0 {
            let elapsed = t0.elapsed().as_secs_f64();
            let rate = (i + 1) as f64 / elapsed;
            println!("  [{:>5}/{}] hits={} misses={} elapsed={:.2}s rate={:.0}/s",
                i+1, n_total, hits, misses, elapsed, rate);
        }
    }
    let elapsed = t0.elapsed().as_secs_f64();
    let acc = hits as f64 / n_total as f64;

    println!("\n## 結果総括");
    println!("| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 生成件数 | {} |", n_total);
    println!("| 命中 (best gold == true source) | {} |", hits);
    println!("| 誤分類 | {} |", misses);
    println!("| **分類精度** | **{:.4}** |", acc);
    println!("| 経過 | {:.2} s |", elapsed);
    println!("| スループット | {:.0} 件/s |", n_total as f64 / elapsed);
    println!("| 平均 XCORR(top) | {} |", total_xcorr_top / n_total as u64);

    // confusion matrix
    println!("\n## 混同行列 (true source × predicted gold)");
    print!("| true \\ pred |");
    for g in FILES { print!(" {} |", g); }
    println!(" 件数 |");
    print!("|");
    for _ in 0..(n_gold + 2) { print!("---|"); }
    println!();
    for src in 0..n_src {
        print!("| {} |", buggy_files[src]);
        for g in 0..n_gold {
            let mark = if src < n_gold && src == g { "★" } else { "" };
            print!(" {}{} |", confusion[src][g], mark);
        }
        println!(" {} |", counts_per_src[src]);
    }
    println!("\n注: ★ = 真の対応 gold (対角)。typeid-consistency は gold 除外のため任意 gold が選ばれる。");

    // ファイル保存
    let mut md = String::new();
    md.push_str("# E113 bitRAG CLI バッチ結果\n\n");
    md.push_str(&format!("- N = {}, seed = 0x{:X}\n", n_total, seed));
    md.push_str(&format!("- bitset = {} bit, N_GRAM = {}\n", NBITS, N_GRAM));
    md.push_str(&format!("- 摂動 = ランダム位置 × 幅 [4..256] × 環シフト ±[1,2,3] bit\n\n"));
    md.push_str("## 結果\n\n");
    md.push_str(&format!("- 命中 / 件数 = **{}/{} = {:.4}**\n", hits, n_total, acc));
    md.push_str(&format!("- 経過 {:.2} s, スループット {:.0} 件/s\n\n", elapsed, n_total as f64 / elapsed));
    md.push_str("## 混同行列\n\n| true \\ pred |");
    for g in FILES { md.push_str(&format!(" {} |", g)); }
    md.push_str(" 件数 |\n|");
    for _ in 0..(n_gold + 2) { md.push_str("---|"); }
    md.push('\n');
    for src in 0..n_src {
        md.push_str(&format!("| {} |", buggy_files[src]));
        for g in 0..n_gold {
            let mark = if src < n_gold && src == g { "★" } else { "" };
            md.push_str(&format!(" {}{} |", confusion[src][g], mark));
        }
        md.push_str(&format!(" {} |\n", counts_per_src[src]));
    }
    fs::write(format!("{OUT_DIR}/report.md"), md).unwrap();

    let mut csv = String::from("true_source,");
    csv.push_str(&FILES.join(","));
    csv.push_str(",total\n");
    for src in 0..n_src {
        csv.push_str(buggy_files[src]); csv.push(',');
        for g in 0..n_gold { csv.push_str(&format!("{},", confusion[src][g])); }
        csv.push_str(&format!("{}\n", counts_per_src[src]));
    }
    fs::write(format!("{OUT_DIR}/confusion.csv"), csv).unwrap();

    let _ = total_xcorr_self;
    let _: HashMap<u8,u8> = HashMap::new(); // (no-op, retained for future use)

    println!("\n保存: {}/report.md, confusion.csv", OUT_DIR);
    println!("=== E113-OUT-END ===");
}
