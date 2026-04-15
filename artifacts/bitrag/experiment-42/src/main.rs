// experiment-42: XNOR Gram行列の二乗解析
//
// 型ビットセット行列 V (n × 1024) から:
//   V·Vᵀ  (n×n)       型×型 Gram行列
//   Vᵀ·V  (1024×1024) bit×bit 共起行列
// それぞれを二乗し、GD前後でシャノンエントロピー・フロベニウスノルム・
// トレース・最大固有値を比較する。

use std::env;
use std::fs;
use serde::{Deserialize, Serialize};

const BITS: usize = 1024;
const WORDS: usize = BITS / 32;

type Bitset = [u32; WORDS];

// ── nibble gram 1024-bit bitset ───────────────────────────────────────────────
fn build_nibble_gram(src: &str) -> Bitset {
    let mut bits = [0u32; WORDS];
    for (i, b) in src.bytes().enumerate() {
        let hi = ((b >> 4) & 0xF) as usize;
        let lo = (b & 0xF) as usize;
        let seg = i % 4;
        let bit_idx = seg * 256 + hi * 16 + lo;
        bits[bit_idx / 32] |= 1u32 << (bit_idx % 32);
    }
    bits
}

// ── AND popcount (dot product of bitsets) ─────────────────────────────────────
fn and_count(a: &Bitset, b: &Bitset) -> u32 {
    a.iter().zip(b.iter()).map(|(x, y)| (x & y).count_ones()).sum()
}

// ── 型名抽出 (大文字始まり識別子) ────────────────────────────────────────────
fn extract_types(src: &str) -> Vec<String> {
    // コメント除去
    let no_comments = remove_comments(src);
    let mut types = Vec::new();
    let bytes = no_comments.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_uppercase() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &no_comments[start..i];
            if word.len() >= 2 {
                types.push(word.to_string());
            }
        } else {
            i += 1;
        }
    }
    // dedup
    types.sort();
    types.dedup();
    types
}

fn remove_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' {
            match chars.peek() {
                Some('/') => {
                    chars.next();
                    while let Some(&nc) = chars.peek() {
                        chars.next();
                        if nc == '\n' { break; }
                    }
                    out.push(' ');
                }
                Some('*') => {
                    chars.next();
                    loop {
                        match chars.next() {
                            Some('*') if chars.peek() == Some(&'/') => { chars.next(); break; }
                            None => break,
                            _ => {}
                        }
                    }
                    out.push(' ');
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ── V 行列構築: Vec<Bitset> (各行 = 型の nibble-gram bitset) ─────────────────
fn build_v(types: &[String]) -> Vec<Bitset> {
    types.iter().map(|t| build_nibble_gram(t)).collect()
}

// ── V·Vᵀ (n×n) ────────────────────────────────────────────────────────────────
fn compute_vvt(v: &[Bitset]) -> Vec<Vec<f64>> {
    let n = v.len();
    let mut m = vec![vec![0f64; n]; n];
    for i in 0..n {
        for j in i..n {
            let val = and_count(&v[i], &v[j]) as f64;
            m[i][j] = val;
            m[j][i] = val;
        }
    }
    m
}

// ── Vᵀ·V (1024×1024) ──────────────────────────────────────────────────────────
// entry (b1, b2) = 型のうち bit b1 かつ bit b2 がセットされているものの数
fn compute_vtv(v: &[Bitset]) -> Vec<Vec<f32>> {
    // b1列とb2列の内積 = 各型でその bit が立っているかのベクトルの内積
    // 効率化: 各 bit列を u64 bitvector で持ち、AND popcount
    let n = v.len();
    // col[b] = n-bit vector (as Vec<u64> chunks) of bit b across types
    let words64 = (n + 63) / 64;
    let mut cols: Vec<Vec<u64>> = vec![vec![0u64; words64]; BITS];
    for (ti, bitset) in v.iter().enumerate() {
        for b in 0..BITS {
            if (bitset[b / 32] >> (b % 32)) & 1 == 1 {
                cols[b][ti / 64] |= 1u64 << (ti % 64);
            }
        }
    }

    let mut m = vec![vec![0f32; BITS]; BITS];
    for b1 in 0..BITS {
        for b2 in b1..BITS {
            let cnt: u32 = cols[b1].iter().zip(cols[b2].iter())
                .map(|(x, y)| (x & y).count_ones()).sum();
            let val = cnt as f32;
            m[b1][b2] = val;
            m[b2][b1] = val;
        }
    }
    m
}

// ── 行列の二乗 (float) ────────────────────────────────────────────────────────
fn mat_sq_f64(a: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = a.len();
    let mut r = vec![vec![0f64; n]; n];
    for i in 0..n {
        for k in 0..n {
            if a[i][k] == 0.0 { continue; }
            for j in 0..n {
                r[i][j] += a[i][k] * a[k][j];
            }
        }
    }
    r
}

fn mat_sq_f32(a: &[Vec<f32>]) -> Vec<Vec<f32>> {
    let n = a.len();
    let mut r = vec![vec![0f32; n]; n];
    for i in 0..n {
        for k in 0..n {
            if a[i][k] == 0.0 { continue; }
            for j in 0..n {
                r[i][j] += a[i][k] * a[k][j];
            }
        }
    }
    r
}

// ── 指標計算 ──────────────────────────────────────────────────────────────────

fn frobenius_f64(m: &[Vec<f64>]) -> f64 {
    m.iter().flat_map(|r| r.iter()).map(|&x| x * x).sum::<f64>().sqrt()
}

fn frobenius_f32(m: &[Vec<f32>]) -> f64 {
    m.iter().flat_map(|r| r.iter()).map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt()
}

fn trace_f64(m: &[Vec<f64>]) -> f64 {
    m.iter().enumerate().map(|(i, row)| row[i]).sum()
}

fn trace_f32(m: &[Vec<f32>]) -> f64 {
    m.iter().enumerate().map(|(i, row)| row[i] as f64).sum()
}

fn shannon_entropy_f64(m: &[Vec<f64>]) -> f64 {
    let vals: Vec<f64> = m.iter().flat_map(|r| r.iter().copied()).collect();
    let tot: f64 = vals.iter().sum();
    if tot == 0.0 { return 0.0; }
    vals.iter()
        .filter(|&&v| v > 0.0)
        .map(|&v| { let p = v / tot; -p * p.log2() })
        .sum()
}

fn shannon_entropy_f32(m: &[Vec<f32>]) -> f64 {
    let tot: f64 = m.iter().flat_map(|r| r.iter()).map(|&x| x as f64).sum();
    if tot == 0.0 { return 0.0; }
    m.iter().flat_map(|r| r.iter())
        .filter(|&&v| v > 0.0)
        .map(|&v| { let p = v as f64 / tot; -p * p.log2() })
        .sum()
}

// べき乗法による最大固有値推定
fn max_eigenvalue_f64(m: &[Vec<f64>], iters: usize) -> f64 {
    let n = m.len();
    if n == 0 { return 0.0; }
    let mut v: Vec<f64> = vec![1.0 / (n as f64).sqrt(); n];
    let mut lambda = 0.0;
    for _ in 0..iters {
        // w = M * v
        let mut w: Vec<f64> = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                w[i] += m[i][j] * v[j];
            }
        }
        let norm: f64 = w.iter().map(|&x| x * x).sum::<f64>().sqrt();
        if norm < 1e-12 { break; }
        lambda = norm;
        for i in 0..n { v[i] = w[i] / norm; }
    }
    lambda
}

fn max_eigenvalue_f32(m: &[Vec<f32>], iters: usize) -> f64 {
    let n = m.len();
    if n == 0 { return 0.0; }
    let mut v: Vec<f64> = vec![1.0 / (n as f64).sqrt(); n];
    let mut lambda = 0.0;
    for _ in 0..iters {
        let mut w: Vec<f64> = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                w[i] += m[i][j] as f64 * v[j];
            }
        }
        let norm: f64 = w.iter().map(|&x| x * x).sum::<f64>().sqrt();
        if norm < 1e-12 { break; }
        lambda = norm;
        for i in 0..n { v[i] = w[i] / norm; }
    }
    lambda
}

// ── 指標まとめ ────────────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize)]
struct MatrixMetrics {
    entropy: f64,
    frobenius: f64,
    trace: f64,
    max_eigenvalue: f64,
    size: usize,
}

fn metrics_f64(m: &[Vec<f64>], power_iters: usize) -> MatrixMetrics {
    MatrixMetrics {
        entropy: shannon_entropy_f64(m),
        frobenius: frobenius_f64(m),
        trace: trace_f64(m),
        max_eigenvalue: max_eigenvalue_f64(m, power_iters),
        size: m.len(),
    }
}

fn metrics_f32(m: &[Vec<f32>], power_iters: usize) -> MatrixMetrics {
    MatrixMetrics {
        entropy: shannon_entropy_f32(m),
        frobenius: frobenius_f32(m),
        trace: trace_f32(m),
        max_eigenvalue: max_eigenvalue_f32(m, power_iters),
        size: m.len(),
    }
}

// ── ソース解析 ────────────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize)]
struct SourceAnalysis {
    n_types: usize,
    vvt: MatrixMetrics,
    vvt_sq: MatrixMetrics,
    vtv: MatrixMetrics,
    vtv_sq: MatrixMetrics,
}

fn analyse(src: &str) -> SourceAnalysis {
    let types = extract_types(src);
    let n = types.len();
    eprintln!("  types: {n}");

    if n == 0 {
        let empty_f64: Vec<Vec<f64>> = vec![];
        // VᵀV is always 1024×1024, even when there are no types (zero matrix).
        let zero_vtv_metrics = MatrixMetrics { entropy: 0.0, frobenius: 0.0, trace: 0.0, max_eigenvalue: 0.0, size: BITS };
        return SourceAnalysis {
            n_types: 0,
            vvt: metrics_f64(&empty_f64, 0),
            vvt_sq: metrics_f64(&empty_f64, 0),
            vtv: zero_vtv_metrics,
            vtv_sq: MatrixMetrics { entropy: 0.0, frobenius: 0.0, trace: 0.0, max_eigenvalue: 0.0, size: BITS },
        };
    }

    let v = build_v(&types);

    // V·Vᵀ (n×n)
    eprintln!("  computing V·Vᵀ ({n}×{n})…");
    let vvt = compute_vvt(&v);
    let vvt_sq = mat_sq_f64(&vvt);
    let m_vvt = metrics_f64(&vvt, 50);
    let m_vvt_sq = metrics_f64(&vvt_sq, 50);

    // Vᵀ·V (1024×1024)
    eprintln!("  computing Vᵀ·V (1024×1024)…");
    let vtv = compute_vtv(&v);
    eprintln!("  squaring Vᵀ·V…");
    let vtv_sq = mat_sq_f32(&vtv);
    let m_vtv = metrics_f32(&vtv, 50);
    let m_vtv_sq = metrics_f32(&vtv_sq, 50);

    SourceAnalysis {
        n_types: n,
        vvt: m_vvt,
        vvt_sq: m_vvt_sq,
        vtv: m_vtv,
        vtv_sq: m_vtv_sq,
    }
}

// ── 差分指標 ─────────────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize)]
struct DeltaMetrics {
    entropy: f64,
    frobenius: f64,
    trace: f64,
    max_eigenvalue: f64,
}

fn delta(after: &MatrixMetrics, before: &MatrixMetrics) -> DeltaMetrics {
    DeltaMetrics {
        entropy: after.entropy - before.entropy,
        frobenius: after.frobenius - before.frobenius,
        trace: after.trace - before.trace,
        max_eigenvalue: after.max_eigenvalue - before.max_eigenvalue,
    }
}

// ── 結果 JSON ─────────────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize)]
struct Result {
    broken_file: String,
    fixed_file: String,
    before: SourceAnalysis,
    after: SourceAnalysis,
    delta_vvt: DeltaMetrics,
    delta_vvt_sq: DeltaMetrics,
    delta_vtv: DeltaMetrics,
    delta_vtv_sq: DeltaMetrics,
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // 使い方: xnor_gram_sq <broken_file> <fixed_file> [output_json]
    if args.len() < 3 {
        eprintln!("Usage: {} <broken_file> <fixed_file> [output_json]", args[0]);
        std::process::exit(1);
    }

    let broken_file = &args[1];
    let fixed_file  = &args[2];
    let out_path    = args.get(3).map(|s| s.as_str());

    eprintln!("experiment-42: XNOR Gram行列の二乗解析");
    eprintln!("broken: {broken_file}");
    eprintln!("fixed:  {fixed_file}");

    let broken_src = fs::read_to_string(broken_file)
        .unwrap_or_else(|e| { eprintln!("broken読み込みエラー: {e}"); String::new() });
    let fixed_src  = fs::read_to_string(fixed_file)
        .unwrap_or_else(|e| { eprintln!("fixed読み込みエラー: {e}"); String::new() });

    eprintln!("\n[GD前 / broken]");
    let before = analyse(&broken_src);

    eprintln!("\n[GD後 / fixed]");
    let after = analyse(&fixed_src);

    let result = Result {
        broken_file: broken_file.clone(),
        fixed_file:  fixed_file.clone(),
        delta_vvt:    delta(&after.vvt,    &before.vvt),
        delta_vvt_sq: delta(&after.vvt_sq, &before.vvt_sq),
        delta_vtv:    delta(&after.vtv,    &before.vtv),
        delta_vtv_sq: delta(&after.vtv_sq, &before.vtv_sq),
        before,
        after,
    };

    let json = serde_json::to_string_pretty(&result).expect("JSON変換失敗");

    if let Some(p) = out_path {
        fs::write(p, &json).expect("JSON書き込み失敗");
        eprintln!("\n→ {p}");
    } else {
        println!("{json}");
    }

    // サマリー
    eprintln!("\n── サマリー ──────────────────────────────────────────────────────");
    eprintln!("            {:>12} {:>12} {:>12} {:>12}", "H", "||F||", "tr", "λmax");
    for (label, m) in [
        ("VVᵀ  before", &result.before.vvt),
        ("VVᵀ  after ", &result.after.vvt),
        ("(VVᵀ)² bef ", &result.before.vvt_sq),
        ("(VVᵀ)² aft ", &result.after.vvt_sq),
        ("VᵀV  before", &result.before.vtv),
        ("VᵀV  after ", &result.after.vtv),
        ("(VᵀV)² bef ", &result.before.vtv_sq),
        ("(VᵀV)² aft ", &result.after.vtv_sq),
    ] {
        eprintln!("{label}: {:>12.4} {:>12.2} {:>12.2} {:>12.4}",
            m.entropy, m.frobenius, m.trace, m.max_eigenvalue);
    }
    eprintln!("─────────────────────────────────────────────────────────────────");
    eprintln!("ΔVVᵀ    H={:+.4} ||F||={:+.2} tr={:+.2} λmax={:+.4}",
        result.delta_vvt.entropy, result.delta_vvt.frobenius,
        result.delta_vvt.trace, result.delta_vvt.max_eigenvalue);
    eprintln!("Δ(VVᵀ)² H={:+.4} ||F||={:+.2} tr={:+.2} λmax={:+.4}",
        result.delta_vvt_sq.entropy, result.delta_vvt_sq.frobenius,
        result.delta_vvt_sq.trace, result.delta_vvt_sq.max_eigenvalue);
    eprintln!("ΔVᵀV    H={:+.4} ||F||={:+.2} tr={:+.2} λmax={:+.4}",
        result.delta_vtv.entropy, result.delta_vtv.frobenius,
        result.delta_vtv.trace, result.delta_vtv.max_eigenvalue);
    eprintln!("Δ(VᵀV)² H={:+.4} ||F||={:+.2} tr={:+.2} λmax={:+.4}",
        result.delta_vtv_sq.entropy, result.delta_vtv_sq.frobenius,
        result.delta_vtv_sq.trace, result.delta_vtv_sq.max_eigenvalue);
}
