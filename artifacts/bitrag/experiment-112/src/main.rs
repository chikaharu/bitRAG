/// E112 (再構成): 最新概念の統合実験
///
/// 統合する5概念:
///   1. トークナイザ (識別子/数値/記号/空白で分割; E112 旧版より移植)
///   2. GOLD配列+n4 の環の左/右シフト 1bit (虚構 gold 生成)
///   3. 虚構概念 = シフト変位後の合成ngram集合 (実在しない repair source)
///   4. 入力 vs 出力 (入力=XCORR スコア / 出力=Δerr) の対応 (E108 系)
///   5. XCORR + IDF² (重み付き相互相関; E108 のweak ρ=0.25 を再検証)
///
/// 構成:
///   - 各 gold/buggy をトークン化 → n=4 ngram → u64×NW bitset
///   - 各 gold に対し: 実 + 環左1bit + 環右1bit = 3 variant (うち2件は虚構)
///   - IDF² を gold コーパスから算出
///   - XCORR(buggy, variant) = Σ IDF²[bit] · (buggy ∧ variant)
///   - 入力=XCORR vs 出力=Δerr (実 gold 適用) の Spearman 風 順位対応

use std::collections::{HashMap, BTreeSet};
use std::fs;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_FIXED: &str = "artifacts/bitrag/experiment-112/gold_fixed";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-112/results";
const TMP_RS:     &str = "/tmp/e112_probe.rs";

const NW: usize = 64;          // u64 64個 = 4096 bit
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];

// ─────────────────────────────────────────────────────────── rustc oracle
fn rustc_errors(src: &str) -> i32 {
    fs::write(TMP_RS, src).unwrap();
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output().expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    stderr.lines().find_map(|l| {
        l.strip_prefix("error: aborting due to ")
            .and_then(|r| r.split_whitespace().next())
            .and_then(|t| t.parse::<i32>().ok())
    }).unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as i32)
}

// ─────────────────────────────────────────────────────────── 1. トークナイザ
fn tokenize(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            let mut j = i; while j < n && chars[j].is_whitespace() { j += 1; }
            // 改行のみトークン化、他空白はスキップ (構造保持・容量節約)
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

// ─────────────────────────────────────────────────────────── n-gram → bitset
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

// ─────────────────────────────────────────────────────────── 2. 環シフト ±1bit
fn ring_shl1(bs: &[u64; NW]) -> [u64; NW] {
    let mut out = [0u64; NW];
    let msb_carry = (bs[NW-1] >> 63) & 1;
    for i in 0..NW {
        let lo = bs[i] << 1;
        let carry = if i == 0 { msb_carry } else { (bs[i-1] >> 63) & 1 };
        out[i] = lo | carry;
    }
    out
}
fn ring_shr1(bs: &[u64; NW]) -> [u64; NW] {
    let mut out = [0u64; NW];
    let lsb_carry = bs[0] & 1;
    for i in 0..NW {
        let hi = bs[i] >> 1;
        let carry = if i == NW-1 { lsb_carry << 63 } else { (bs[i+1] & 1) << 63 };
        out[i] = hi | carry;
    }
    out
}

fn and_bs(a: &[u64; NW], b: &[u64; NW]) -> [u64; NW] {
    let mut out = [0u64; NW]; for i in 0..NW { out[i] = a[i] & b[i]; } out
}

// ─────────────────────────────────────────────────────────── IDF²
fn idf2_table(golds: &[[u64; NW]]) -> Vec<u32> {
    // 各bit が何 gold に出現するか → IDF² (整数近似: scale 1024)
    let n = golds.len() as u32;
    let mut df = vec![0u32; NBITS];
    for g in golds {
        for b in 0..NBITS { if (g[b/64] >> (b%64)) & 1 == 1 { df[b] += 1; } }
    }
    df.iter().map(|&d| {
        if d == 0 { 0 } else {
            // idf = log2(n/d) → 整数化のため (n/d) の log を bit 数で近似
            let r = (n as f64 / d as f64).log2().max(0.0);
            (r * r * 1024.0) as u32
        }
    }).collect()
}

// ─────────────────────────────────────────────────────────── XCORR with IDF²
fn xcorr(buggy: &[u64; NW], variant: &[u64; NW], idf2: &[u32]) -> u64 {
    let inter = and_bs(buggy, variant);
    let mut s = 0u64;
    for b in 0..NBITS {
        if (inter[b/64] >> (b%64)) & 1 == 1 { s += idf2[b] as u64; }
    }
    s
}

// ─────────────────────────────────────────────────────────── line-diff & apply
#[derive(Clone)]
struct Chunk { del_lines: Vec<usize>, ins_lines: Vec<String> }

fn line_diff(buggy_lines: &[&str], gold_lines: &[&str]) -> Vec<Chunk> {
    let n = buggy_lines.len(); let m = gold_lines.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if buggy_lines[i] == gold_lines[j] { dp[i+1][j+1] + 1 }
                       else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let (mut bi, mut gi) = (0,0);
    let mut chunks: Vec<Chunk> = Vec::new();
    let (mut da, mut ia): (Vec<usize>, Vec<String>) = (Vec::new(), Vec::new());
    while bi < n || gi < m {
        if bi < n && gi < m && buggy_lines[bi] == gold_lines[gi] {
            if !da.is_empty() || !ia.is_empty() {
                chunks.push(Chunk { del_lines: da.clone(), ins_lines: ia.clone() });
                da.clear(); ia.clear();
            }
            bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi+1] >= dp[bi+1][gi]) {
            ia.push(gold_lines[gi].into()); gi += 1;
        } else { da.push(bi); bi += 1; }
    }
    if !da.is_empty() || !ia.is_empty() { chunks.push(Chunk { del_lines: da, ins_lines: ia }); }
    chunks
}

fn apply(buggy_lines: &[&str], chunks: &[Chunk]) -> String {
    let del: BTreeSet<usize> = chunks.iter().flat_map(|c| c.del_lines.iter().copied()).collect();
    let mut ins: HashMap<usize, Vec<String>> = HashMap::new();
    for c in chunks {
        let p = c.del_lines.first().copied().unwrap_or(buggy_lines.len());
        ins.entry(p).or_default().extend(c.ins_lines.iter().cloned());
    }
    let mut out: Vec<String> = Vec::new();
    for (i, &l) in buggy_lines.iter().enumerate() {
        if let Some(v) = ins.get(&i) { out.extend(v.iter().cloned()); }
        if !del.contains(&i) { out.push(l.into()); }
    }
    if let Some(v) = ins.get(&buggy_lines.len()) { out.extend(v.iter().cloned()); }
    out.join("\n")
}

// ─────────────────────────────────────────────────────────── Spearman 風 順位ρ
fn spearman(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len(); if n < 2 { return 0.0; }
    let rank = |v: &[f64]| -> Vec<f64> {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        idx.sort_by(|&a,&b| v[a].partial_cmp(&v[b]).unwrap());
        let mut r = vec![0f64; v.len()];
        for (k, &i) in idx.iter().enumerate() { r[i] = k as f64; }
        r
    };
    let rx = rank(x); let ry = rank(y);
    let mx: f64 = rx.iter().sum::<f64>()/n as f64;
    let my: f64 = ry.iter().sum::<f64>()/n as f64;
    let mut num=0.0; let mut dx=0.0; let mut dy=0.0;
    for i in 0..n { let a=rx[i]-mx; let b=ry[i]-my; num+=a*b; dx+=a*a; dy+=b*b; }
    if dx==0.0||dy==0.0 { 0.0 } else { num / (dx*dy).sqrt() }
}

// ─────────────────────────────────────────────────────────── メイン
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E112-OUT-START ===");
    println!("# E112 再構成: トークナイザ + n4環シフト + 虚構概念 + 入出力 + XCORR·IDF²\n");

    // データ読込 + トークナイズ + bitset
    let mut buggy_bs:  Vec<[u64; NW]> = Vec::new();
    let mut gold_bs:   Vec<[u64; NW]> = Vec::new();
    let mut buggy_src: Vec<String>    = Vec::new();
    let mut gold_src:  Vec<String>    = Vec::new();
    for &n in FILES {
        let bs = fs::read_to_string(format!("{DATASET}/{n}.rs")).unwrap();
        let gs = fs::read_to_string(format!("{GOLD_FIXED}/{n}.rs")).unwrap();
        buggy_bs.push(ngram_bitset(&tokenize(&bs)));
        gold_bs.push(ngram_bitset(&tokenize(&gs)));
        buggy_src.push(bs); gold_src.push(gs);
    }

    // IDF² (gold コーパス)
    let idf2 = idf2_table(&gold_bs);
    let idf_nz = idf2.iter().filter(|&&v| v>0).count();
    println!("## ngram bitset");
    println!("  NW={NW} (= {NBITS} bit)  N_GRAM={N_GRAM}  IDF²>0 bits = {idf_nz}");

    // ── 虚構 gold 生成: 各 gold につき [orig, ring_shl1, ring_shr1]
    println!("\n## 虚構 gold (n=4 環 ±1bit シフト)");
    println!("| ファイル | pop(orig) | pop(shl1) | pop(shr1) | 自己重なり (orig∩shl1) |");
    println!("|----------|-----------|-----------|-----------|------------------------|");
    let mut variants: Vec<[ [u64; NW]; 3 ]> = Vec::new();
    for (i, &n) in FILES.iter().enumerate() {
        let g  = gold_bs[i];
        let gl = ring_shl1(&g);
        let gr = ring_shr1(&g);
        let overlap = popcount(&and_bs(&g, &gl));
        println!("| {} | {} | {} | {} | {} |", n, popcount(&g), popcount(&gl), popcount(&gr), overlap);
        variants.push([g, gl, gr]);
    }

    // ── XCORR マトリクス: buggy_i vs gold_j × variant_v
    println!("\n## XCORR + IDF² (buggy 各 vs 全 gold variant)");
    println!("正規化: 行内最大=1.0 として割合表示。real=実gold, L=環左1, R=環右1 (L,Rは虚構)\n");
    let n = FILES.len();
    let mut xcorr_mat = vec![vec![[0u64; 3]; n]; n];
    for i in 0..n {
        for j in 0..n {
            for v in 0..3 {
                xcorr_mat[i][j][v] = xcorr(&buggy_bs[i], &variants[j][v], &idf2);
            }
        }
    }
    for i in 0..n {
        let mut row_max: u64 = 1;
        for j in 0..n { for v in 0..3 { if xcorr_mat[i][j][v] > row_max { row_max = xcorr_mat[i][j][v]; } } }
        let row_max = row_max.max(1) as f64;
        print!("  buggy[{}] {:<22} : ", i, FILES[i]);
        for j in 0..n {
            let r = xcorr_mat[i][j][0] as f64 / row_max;
            let l = xcorr_mat[i][j][1] as f64 / row_max;
            let s = xcorr_mat[i][j][2] as f64 / row_max;
            print!("g{}({:.2}/{:.2}/{:.2}) ", j, r, l, s);
        }
        println!();
    }

    // ── 入力 vs 出力: 各 buggy で best variant 予測 → 適用 → Δerr 観測
    println!("\n## 入力 (XCORR順位) vs 出力 (Δerr)");
    println!("| buggy | err0 | best gold | 種別 | XCORR rank自己/最大 | 適用後err | Δerr | PASS |");
    println!("|-------|------|-----------|------|---------------------|-----------|------|------|");

    let mut input_scores: Vec<f64> = Vec::new();   // 入力: 自己 gold への XCORR (real)
    let mut output_scores: Vec<f64> = Vec::new();  // 出力: -Δerr (大きい程改善)
    let mut pass_count = 0;
    let mut virtual_picks = 0;

    for i in 0..n {
        let err0 = rustc_errors(&buggy_src[i]);
        // 全 (gold,variant) で argmax
        let mut best = (0usize, 0usize, 0u64);
        for j in 0..n {
            for v in 0..3 {
                if xcorr_mat[i][j][v] > best.2 { best = (j, v, xcorr_mat[i][j][v]); }
            }
        }
        let kind = match best.1 { 0=>"real", 1=>"L(虚構)", 2=>"R(虚構)", _=>"?" };
        if best.1 != 0 { virtual_picks += 1; }

        // 自己 gold への real XCORR を「入力」として記録
        let self_real = xcorr_mat[i][i][0] as f64;
        let self_real_norm = self_real / (best.2.max(1) as f64);

        // 適用は real-self gold の line-diff を採用 (虚構は適用ロジックを別途要するため
        //  ここでは『虚構 gold が選ばれた時に real-self が真の最良か』を観測)
        let bl: Vec<&str> = buggy_src[i].lines().collect();
        let gl: Vec<&str> = gold_src[i].lines().collect();
        let chunks = line_diff(&bl, &gl);
        let new_src = apply(&bl, &chunks);
        let err1 = rustc_errors(&new_src);
        let d_err = err1 - err0;
        let pass = err1 == 0;
        if pass { pass_count += 1; }

        println!("| {} | {} | {} | {} | {:.3} | {} | {} | {} |",
            FILES[i], err0, FILES[best.0], kind, self_real_norm, err1, d_err,
            if pass {"✓"} else {"✗"});

        input_scores.push(self_real_norm);
        output_scores.push(-(d_err as f64));
    }

    let rho = spearman(&input_scores, &output_scores);

    println!("\n## サマリー");
    println!("| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 評価ファイル数 | {} |", n);
    println!("| 自己 real が argmax 以外になった件数 (虚構選好) | {}/{} |", virtual_picks, n);
    println!("| Spearman ρ(入力XCORR・IDF², 出力 -Δerr) | {:.3} |", rho);
    println!("| 適用後 PASS | {}/{} |", pass_count, n);

    // 環シフト不変性 (虚構2件と real の XCORR 相関)
    println!("\n## 環 ±1bit シフト不変性 (real vs 虚構 の自己相関)");
    println!("| ファイル | XCORR(buggy,real) | XCORR(buggy,L) | XCORR(buggy,R) | L/real | R/real |");
    println!("|----------|-------------------|----------------|----------------|--------|--------|");
    for i in 0..n {
        let r = xcorr_mat[i][i][0] as f64;
        let l = xcorr_mat[i][i][1] as f64;
        let s = xcorr_mat[i][i][2] as f64;
        println!("| {} | {} | {} | {} | {:.3} | {:.3} |",
            FILES[i], xcorr_mat[i][i][0], xcorr_mat[i][i][1], xcorr_mat[i][i][2],
            l/r.max(1.0), s/r.max(1.0));
    }

    let mut md = String::new();
    md.push_str("# E112 再構成: トークナイザ + n4環シフト + 虚構概念 + 入出力 + XCORR·IDF²\n\n");
    md.push_str("## 主要結果\n\n");
    md.push_str(&format!("- 評価ファイル: {} 件\n", n));
    md.push_str(&format!("- IDF²>0 bit数: {} / {}\n", idf_nz, NBITS));
    md.push_str(&format!("- 虚構 gold 選好数: {}/{}\n", virtual_picks, n));
    md.push_str(&format!("- Spearman ρ(入力XCORR, 出力 -Δerr) = **{:.3}**\n", rho));
    md.push_str(&format!("- PASS: {}/{}\n\n", pass_count, n));
    md.push_str("## 解釈\n\n");
    md.push_str("- 環シフト 1bit で虚構 gold を生成し、IDF² 重み XCORR を計算\n");
    md.push_str("- E108 旧版 ρ=0.25 を、語彙→トークン化 + n4 + 環シフト 不変性で再評価\n");
    md.push_str("- 虚構(L/R) の自己相関が real に近ければ → ngram bitset は 1bit 摂動に頑健\n");

    fs::write(format!("{OUT_DIR}/result.md"), md).unwrap();
    println!("\n=== 保存: {OUT_DIR}/result.md ===");
    println!("=== E112-OUT-END ===");
}
