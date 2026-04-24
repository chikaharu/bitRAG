// E213: SIMD + popcount bit score hill climb
//
// 目的: rustc gate (外部プロセス, ~30ms/call) を内側ループから除去し、
//   AVX2 + POPCNT による bit score (ns/call) に置換して速度差を測定。
//
// スコア関数:
//   bit_score(b) = popcount(b AND corpus_bitvec)
//     corpus_bitvec: 全コーパスに登場した 4-gram hash ビットを OR したもの
//     → 最大化 = 選んだ K ビットがより多くコーパス語彙をカバーしている
//
// NOT空間:
//   not_score(b, mask) = popcount(ANDNOT(b, mask))  ← _mm256_andnot_si256 一命令
//   これで NOT(b) AND mask のカバレッジを直接計算できる
//
// SIMD 実装 (stable Rust + AVX2):
//   _mm256_and_si256    : 256bit AND (4×u64 同時)
//   _mm256_andnot_si256 : 256bit ANDNOT = NOT(a) AND b (NOT空間を一命令)
//   _mm256_storeu_si256 : 256bit store
//   + scalar popcnt (count_ones)
//
// フェーズ:
//   Phase-A : スカラー vs AVX2 速度ベンチ (bench_n 回計時)
//   Phase-B : bit score hill climb (MAX_ITER_BIT 回, rustc なし)
//   Phase-C : rustc 検証 (最終 best_b のみ)
//
// 公理 A0: 整数演算のみ (浮動小数 0 件)

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::Instant;

const V: usize = 65536;
const V_WORDS: usize = V / 64;   // 1024 (= 256 × 4 words: AVX2 の倍数)
const K: usize = 800;
const MAX_ITER_BIT: u64 = 100_000;
const NOT_SAMPLE_N: usize = 16;
const IDF_TOP_FRAC: usize = 8;
const BENCH_N: u64 = 2000;

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    println!("=== E213 START simd-popcount ===");
    println!("[config] V={V} K={K} V_WORDS={V_WORDS}");
    println!("[config] MAX_ITER_BIT={MAX_ITER_BIT} NOT_SAMPLE_N={NOT_SAMPLE_N}");
    println!("[rustc] {}", rustc_version());

    let (dict, freq) = build_4gram_dict_with_freq();
    let corpus_bv = build_corpus_bitvec(&freq);
    let idf_mask  = build_idf_top_mask(&freq, V / IDF_TOP_FRAC);

    println!("[corpus_bitvec] pop = {}  (dict entries = {})",
        popcount_scalar(&corpus_bv), freq.len());
    println!("[idf_mask]      pop = {}", popcount_scalar(&idf_mask));
    println!("[avx2_detected] {}",
        { #[cfg(target_arch = "x86_64")] { is_x86_feature_detected!("avx2") }
          #[cfg(not(target_arch = "x86_64"))] { false } });

    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0xDEADBEEF_C0FFEE);
    let mut rng = LcgRng::new(seed);

    // ━━━ Phase-A: 速度ベンチ ━━━
    println!("\n--- Phase-A: score speed benchmark (n={BENCH_N}) ---");
    let b_bench = init_random(&mut rng, K);

    // スカラー AND + popcount
    let t0 = Instant::now();
    let mut chk_s: u64 = 0;
    for _ in 0..BENCH_N { chk_s ^= bit_score_scalar(&b_bench, &corpus_bv); }
    let ns_scalar = t0.elapsed().as_nanos() as u64 / BENCH_N;

    // AVX2 AND + store + popcount
    let t1 = Instant::now();
    let mut chk_a: u64 = 0;
    for _ in 0..BENCH_N { chk_a ^= bit_score_avx2(&b_bench, &corpus_bv); }
    let ns_avx2 = t1.elapsed().as_nanos() as u64 / BENCH_N;

    // AVX2 ANDNOT (NOT空間) popcount
    let t2 = Instant::now();
    let mut chk_n: u64 = 0;
    for _ in 0..BENCH_N { chk_n ^= not_score_avx2(&b_bench, &idf_mask); }
    let ns_not = t2.elapsed().as_nanos() as u64 / BENCH_N;

    println!("  scalar AND+popcnt : {:>6} ns/call  (chk={chk_s})", ns_scalar);
    println!("  AVX2   AND+popcnt : {:>6} ns/call  (chk={chk_a})", ns_avx2);
    println!("  AVX2   ANDNOT(NOT): {:>6} ns/call  (chk={chk_n})", ns_not);
    println!("  scalar/AVX2 ratio : {:.1}x",
        ns_scalar as f64 / ns_avx2.max(1) as f64);
    let v_s = bit_score_scalar(&b_bench, &corpus_bv);
    let v_a = bit_score_avx2(&b_bench, &corpus_bv);
    println!("  正確性確認: scalar={v_s}  avx2={v_a}  match={}", v_s == v_a);
    let projected_ms = ns_avx2 * MAX_ITER_BIT * NOT_SAMPLE_N as u64 / 1_000_000;
    println!("  {MAX_ITER_BIT} iter × {NOT_SAMPLE_N} sample projected ≈ {projected_ms} ms (avx2)");

    // ━━━ Phase-B: bit hill climb ━━━
    println!("\n--- Phase-B: bit hill climb ({MAX_ITER_BIT} iter, no rustc) ---");
    let b0 = init_random(&mut rng, K);
    let s0 = bit_score_avx2(&b0, &corpus_bv);
    println!("[init] popcount={K}  bit_score={s0}  not_score={}",
        not_score_avx2(&b0, &idf_mask));

    let t3 = Instant::now();
    let (best_b, best_score, accept, reject) =
        hill_climb_bit(b0, s0, &corpus_bv, &idf_mask, &freq, &mut rng);
    let elapsed_b = t3.elapsed();
    let ips = MAX_ITER_BIT * 1000 / elapsed_b.as_millis().max(1) as u64;

    println!("[done]  best_score={best_score}  accepted={accept}  rejected={reject}");
    println!("[time]  {:.3}s  →  ~{ips} iter/s", elapsed_b.as_secs_f64());

    // ━━━ Phase-C: rustc 検証 ━━━
    println!("\n--- Phase-C: rustc validation ---");
    let final_s = decode_to_string(&best_b, &dict);
    println!("  decoded len = {} bytes", final_s.len());
    let t4 = Instant::now();
    let rustc_err = rustc_errors(&final_s);
    println!("  rustc_errors = {rustc_err}  ({:.0}ms)",
        t4.elapsed().as_secs_f64() * 1000.0);
    println!("  rustc-pass   = {}", rustc_err == 0);

    // ━━━ 比較サマリ ━━━
    println!("\n=== comparison summary ===");
    println!("  E210 (rustc × 200 iter) : ~6000ms 推定");
    println!("  E213 (AVX2  × {}  iter) : {:.0}ms 実測",
        MAX_ITER_BIT, elapsed_b.as_secs_f64() * 1000.0);
    println!("  speedup : ~{:.0}x",
        6000.0 / (elapsed_b.as_secs_f64() * 1000.0).max(0.001));
    println!("  final rustc_errors : {rustc_err}");

    let _ = fs::create_dir_all("results");
    let _ = fs::write("results/final_snippet.rs", &final_s);
    println!("  snippet → results/final_snippet.rs");
    println!("=== E213 END ===");
}

// ══════════════════════════════════════════════
// スコア関数
// ══════════════════════════════════════════════

/// スカラー: popcount(a AND b) 合計
fn bit_score_scalar(a: &[u64], b: &[u64]) -> u64 {
    a.iter().zip(b.iter()).map(|(&x, &y)| (x & y).count_ones() as u64).sum()
}

/// AVX2: _mm256_and_si256 + store + count_ones
/// 4×u64 = 256bit を一度にロード・AND、store して scalar popcount
fn bit_score_avx2(a: &[u64], b: &[u64]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { bit_score_avx2_impl(a, b) };
    }
    bit_score_scalar(a, b)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn bit_score_avx2_impl(a: &[u64], b: &[u64]) -> u64 {
    use std::arch::x86_64::*;
    let n = a.len();
    let chunks = n / 4;
    let mut sum: u64 = 0;
    let mut tmp = [0u64; 4];
    for i in 0..chunks {
        let av = _mm256_loadu_si256(a.as_ptr().add(i * 4) as *const __m256i);
        let bv = _mm256_loadu_si256(b.as_ptr().add(i * 4) as *const __m256i);
        let r  = _mm256_and_si256(av, bv);
        _mm256_storeu_si256(tmp.as_mut_ptr() as *mut __m256i, r);
        sum += tmp[0].count_ones() as u64 + tmp[1].count_ones() as u64
             + tmp[2].count_ones() as u64 + tmp[3].count_ones() as u64;
    }
    for i in chunks * 4..n {
        sum += (a[i] & b[i]).count_ones() as u64;
    }
    sum
}

/// AVX2 ANDNOT: _mm256_andnot_si256 = NOT(a) AND mask
/// NOT空間 (b のゼロかつ mask の 1) のカバレッジを一命令で計算
fn not_score_avx2(a: &[u64], mask: &[u64]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { not_score_avx2_impl(a, mask) };
    }
    a.iter().zip(mask.iter()).map(|(&x, &m)| ((!x) & m).count_ones() as u64).sum()
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn not_score_avx2_impl(a: &[u64], mask: &[u64]) -> u64 {
    use std::arch::x86_64::*;
    let n = a.len();
    let chunks = n / 4;
    let mut sum: u64 = 0;
    let mut tmp = [0u64; 4];
    for i in 0..chunks {
        let av = _mm256_loadu_si256(a.as_ptr().add(i * 4) as *const __m256i);
        let mv = _mm256_loadu_si256(mask.as_ptr().add(i * 4) as *const __m256i);
        // VPANDN: NOT(av) AND mv — NOT空間を直接計算
        let r  = _mm256_andnot_si256(av, mv);
        _mm256_storeu_si256(tmp.as_mut_ptr() as *mut __m256i, r);
        sum += tmp[0].count_ones() as u64 + tmp[1].count_ones() as u64
             + tmp[2].count_ones() as u64 + tmp[3].count_ones() as u64;
    }
    for i in chunks * 4..n {
        sum += ((!a[i]) & mask[i]).count_ones() as u64;
    }
    sum
}

// ══════════════════════════════════════════════
// hill climb (bit score 版)
// ══════════════════════════════════════════════

fn hill_climb_bit(
    init_b: Vec<u64>,
    init_score: u64,
    corpus: &[u64],
    idf_mask: &[u64],
    freq: &HashMap<u16, u32>,
    rng: &mut LcgRng,
) -> (Vec<u64>, u64, u64, u64) {
    let mut b = init_b;
    let mut best_score = init_score;
    let mut best_b = b.clone();
    let mut accept: u64 = 0;
    let mut reject: u64 = 0;

    // NOT空間候補と cur_bits をキャッシュ (accept 時のみ再計算)
    let mut not_cands = not_masked_bits(&b, idf_mask);
    let mut cur_bits  = set_bits_vec(&b);

    for step in 0..MAX_ITER_BIT {
        if not_cands.is_empty() { break; }

        let worst = cur_bits.iter()
            .max_by_key(|&&bit| freq.get(&(bit as u16)).copied().unwrap_or(0))
            .copied();
        let Some(rm) = worst else { break };

        for _ in 0..NOT_SAMPLE_N {
            let add = not_cands[(rng.next() as usize) % not_cands.len()];
            let b2 = swap_bits(&b, add, rm);
            if popcount_scalar(&b2) as usize != K { continue; }
            let sc = bit_score_avx2(&b2, corpus);
            if sc > best_score {
                best_score = sc;
                best_b = b2.clone();
                b = b2;
                accept += 1;
                not_cands = not_masked_bits(&b, idf_mask);
                cur_bits  = set_bits_vec(&b);
                break;
            } else {
                reject += 1;
            }
        }

        if step % 20_000 == 0 {
            println!("  [step {:>7}] best_score={best_score}  accept={accept}  reject={reject}", step);
        }
    }
    (best_b, best_score, accept, reject)
}

// ══════════════════════════════════════════════
// bitvec utilities
// ══════════════════════════════════════════════

fn popcount_scalar(b: &[u64]) -> u64 {
    b.iter().map(|x| x.count_ones() as u64).sum()
}

fn set_bits_vec(b: &[u64]) -> Vec<usize> {
    let mut out = Vec::with_capacity(K + 32);
    for (wi, &w) in b.iter().enumerate() {
        let mut x = w;
        while x != 0 {
            let lb = x.trailing_zeros() as usize;
            out.push(wi * 64 + lb);
            x &= x - 1;
        }
    }
    out
}

fn not_masked_bits(b: &[u64], mask: &[u64]) -> Vec<usize> {
    let masked: Vec<u64> = b.iter().zip(mask.iter()).map(|(&bw, &mw)| (!bw) & mw).collect();
    set_bits_vec(&masked)
}

fn swap_bits(b: &[u64], add: usize, rm: usize) -> Vec<u64> {
    let mut nb = b.to_vec();
    nb[add / 64] |= 1u64 << (add % 64);
    nb[rm  / 64] &= !(1u64 << (rm  % 64));
    nb
}

fn init_random(rng: &mut LcgRng, k: usize) -> Vec<u64> {
    let mut b = vec![0u64; V_WORDS];
    let mut set = 0;
    while set < k {
        let i = (rng.next() as usize) % V;
        let w = i / 64; let m = 1u64 << (i % 64);
        if b[w] & m == 0 { b[w] |= m; set += 1; }
    }
    b
}

// ══════════════════════════════════════════════
// corpus / dict / idf
// ══════════════════════════════════════════════

fn find_corpus_root() -> Option<PathBuf> {
    for b in CORPUS_BASES { let p = PathBuf::from(b); if p.is_dir() { return Some(p); } }
    None
}

fn collect_rs(dir: &PathBuf, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            if p.is_dir() { collect_rs(&p, out); }
            else if p.extension().map(|e| e == "rs").unwrap_or(false) { out.push(p); }
        }
    }
}

fn build_4gram_dict_with_freq() -> (HashMap<u16, [u8; 4]>, HashMap<u16, u32>) {
    let root = match find_corpus_root() { Some(r) => r, None => return (HashMap::new(), HashMap::new()) };
    let mut files: Vec<PathBuf> = Vec::new();
    for repo in REPOS { collect_rs(&root.join(repo), &mut files); }
    let mut dict: HashMap<u16, [u8; 4]> = HashMap::new();
    let mut freq: HashMap<u16, u32> = HashMap::new();
    for f in files.iter().take(40) {
        let bytes = match fs::read(f) { Ok(b) => b, Err(_) => continue };
        for w in bytes.windows(4) {
            let v = ((w[0] as u32)<<24)|((w[1] as u32)<<16)|((w[2] as u32)<<8)|(w[3] as u32);
            let h = ((v >> 16) ^ (v & 0xFFFF)) as u16;
            dict.entry(h).or_insert([w[0], w[1], w[2], w[3]]);
            *freq.entry(h).or_insert(0) += 1;
        }
    }
    (dict, freq)
}

fn build_corpus_bitvec(freq: &HashMap<u16, u32>) -> Vec<u64> {
    let mut bv = vec![0u64; V_WORDS];
    for &h in freq.keys() {
        let h = h as usize;
        bv[h / 64] |= 1u64 << (h % 64);
    }
    bv
}

fn build_idf_top_mask(freq: &HashMap<u16, u32>, top_k: usize) -> Vec<u64> {
    let mut indexed: Vec<(u32, usize)> = (0..V)
        .map(|i| (freq.get(&(i as u16)).copied().unwrap_or(0), i))
        .collect();
    indexed.sort_unstable();
    let mut mask = vec![0u64; V_WORDS];
    for &(_, bit) in indexed.iter().take(top_k) { mask[bit / 64] |= 1u64 << (bit % 64); }
    mask
}

// ══════════════════════════════════════════════
// decode
// ══════════════════════════════════════════════

fn decode_to_string(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let bits = set_bits_vec(b);
    let mut out: Vec<u8> = Vec::with_capacity(bits.len() * 4);
    for &bit in &bits {
        let h = bit as u16;
        if let Some(bytes) = dict.get(&h) { out.extend_from_slice(bytes); }
        else { out.push(((bit >> 8) & 0xFF) as u8); out.push((bit & 0xFF) as u8); }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ══════════════════════════════════════════════
// rustc gate
// ══════════════════════════════════════════════

fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => "n/a".to_string() }
}

fn rustc_errors(src: &str) -> u32 {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let in_path  = dir.join(format!("e213_in_{pid}.rs"));
    let out_path = dir.join(format!("e213_out_{pid}.rmeta"));
    { let mut f = match fs::File::create(&in_path) { Ok(f) => f, Err(_) => return 9999 }; let _ = f.write_all(src.as_bytes()); }
    let result = Command::new("rustc")
        .arg("--edition").arg("2021").arg("--crate-type").arg("lib")
        .arg("--emit").arg("metadata").arg("--error-format").arg("short")
        .arg("-A").arg("warnings").arg("-o").arg(&out_path).arg(&in_path)
        .output();
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    match result {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stderr);
            s.lines().filter(|l| l.contains("error[E") || l.contains("error: ") || l.contains(": error:")).count() as u32
        }
        Err(_) => 9999,
    }
}

// ══════════════════════════════════════════════
// LCG
// ══════════════════════════════════════════════

struct LcgRng { state: u64 }
impl LcgRng {
    fn new(seed: u64) -> Self { Self { state: seed.max(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
}
