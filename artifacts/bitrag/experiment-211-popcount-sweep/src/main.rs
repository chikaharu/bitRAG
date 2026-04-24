// E211: popcount スイープ — NOT空間 IDF-swap hill climb を K ∈ SWEEP_K で走らせる
//
// 目的: popcount K が rustc-pass 到達容易性に与える影響を測定
//   - K が小さい: decode 文字列が短い → 構造が薄い → エラーが多い?
//   - K が大きい: decode 文字列が長い → 冗長 → エラーが多い?
//   - 最適な K が存在するはずで、その位置を特定する
//
// 設計:
//   - SWEEP_K の各 K に対して E210 と同じ NOT空間 IDF-swap hill climb を実行
//   - MAX_ITER_PER_K 回 hill climb → best_errors を記録
//   - 全 K 完了後にサマリテーブルを出力
//
// 公理 A0: 整数演算のみ (浮動小数 0 件)

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const MAX_ITER_PER_K: u32 = 200;
const NOT_SAMPLE_K: usize = 16;
const IDF_TOP_FRAC: usize = 8; // NOT空間を IDF 上位 1/8 に絞る

// スイープ対象の popcount 値
const SWEEP_K: &[usize] = &[25, 50, 75, 100, 150, 200, 300, 500, 800, 1200, 2000];

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    println!("=== E211 START popcount-sweep ===");
    println!("[config] V={V} MAX_ITER_PER_K={MAX_ITER_PER_K} NOT_SAMPLE_K={NOT_SAMPLE_K}");
    println!("[config] SWEEP_K={:?}", SWEEP_K);
    println!("[config] IDF_TOP_FRAC=1/{IDF_TOP_FRAC}");
    println!("[rustc] {}", rustc_version());

    let (dict, freq) = build_4gram_dict_with_freq();
    println!("[dict] 4-gram entries={} freq entries={}", dict.len(), freq.len());

    let idf_top_mask = build_idf_top_mask(&freq, V / IDF_TOP_FRAC);
    let mask_pop = popcount(&idf_top_mask);
    println!("[idf_mask] top-{} bits set", mask_pop);

    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0xDEADBEEF_C0FFEE);
    println!("[seed] {:#x}\n", seed);

    let mut results: Vec<SweepRow> = Vec::new();

    for &k in SWEEP_K {
        println!("━━━ K={} ━━━", k);
        let row = run_one(k, seed, &dict, &freq, &idf_top_mask);
        println!("  K={:>5}  init_err={:>3}  final_err={:>3}  delta={:>3}  decode_len={:>5}  accepted={:>2}  steps={}",
            k, row.init_err, row.final_err,
            row.init_err as i64 - row.final_err as i64,
            row.decode_len, row.accepted, MAX_ITER_PER_K);
        results.push(row);
        println!();
    }

    // サマリテーブル
    println!("=== sweep summary ===");
    println!("{:>6} {:>8} {:>9} {:>6} {:>11} {:>8} {:>7}",
        "K", "init_err", "final_err", "delta", "decode_len", "accepted", "pass");
    for r in &results {
        println!("{:>6} {:>8} {:>9} {:>6} {:>11} {:>8} {:>7}",
            r.k, r.init_err, r.final_err,
            r.init_err as i64 - r.final_err as i64,
            r.decode_len, r.accepted,
            if r.final_err == 0 { "YES★" } else { "no" });
    }

    // 最良 K
    if let Some(best) = results.iter().min_by_key(|r| r.final_err) {
        println!("\n  最良 K = {} (final_err={})", best.k, best.final_err);
    }

    // ASCII グラフ: final_err vs K
    println!("\n--- final_err vs K (ASCII bar) ---");
    let max_err = results.iter().map(|r| r.final_err).max().unwrap_or(1).max(1);
    for r in &results {
        let bar_n = (r.final_err as usize * 40 / max_err as usize).min(40);
        let bar: String = "#".repeat(bar_n);
        println!("  K={:>5} : {:>3} {}", r.k, r.final_err, bar);
    }

    // decode_len vs K
    println!("\n--- decode_len vs K ---");
    for r in &results {
        let bar_n = (r.decode_len * 40 / results.iter().map(|x| x.decode_len).max().unwrap_or(1).max(1)).min(40);
        let bar: String = "=".repeat(bar_n);
        println!("  K={:>5} : {:>6} bytes {}", r.k, r.decode_len, bar);
    }

    let _ = fs::create_dir_all("results");
    // 結果を JSON 風に保存
    let mut out = String::new();
    out.push_str("k,init_err,final_err,delta,decode_len,accepted,rustc_pass\n");
    for r in &results {
        out.push_str(&format!("{},{},{},{},{},{},{}\n",
            r.k, r.init_err, r.final_err,
            r.init_err as i64 - r.final_err as i64,
            r.decode_len, r.accepted,
            if r.final_err == 0 { 1 } else { 0 }));
    }
    let _ = fs::write("results/sweep.csv", &out);
    println!("\n  CSV saved → results/sweep.csv");
    println!("=== E211 END ===");
}

struct SweepRow {
    k: usize,
    init_err: u32,
    final_err: u32,
    decode_len: usize,
    accepted: u32,
}

fn run_one(
    k: usize,
    seed: u64,
    dict: &HashMap<u16, [u8; 4]>,
    freq: &HashMap<u16, u32>,
    idf_top_mask: &[u64],
) -> SweepRow {
    let mut rng = LcgRng::new(seed.wrapping_add(k as u64 * 0x9E3779B97F4A7C15));
    let mut b = init_bitvec(&mut rng, k);

    let s0 = decode_to_string(&b, dict);
    let e0 = rustc_errors(&s0);
    let decode_len0 = s0.len();
    println!("  [init] popcount={} decoded_len={} errors={}", k, decode_len0, e0);

    let mut best_err = e0;
    let mut best_b = b.clone();
    let mut accepted: u32 = 0;

    for _step in 1..=MAX_ITER_PER_K {
        let not_b_masked = compute_not_masked(&b, idf_top_mask);
        let not_candidates = set_bits(&not_b_masked);
        if not_candidates.is_empty() { break; }

        // 削除候補: current set bits の中で freq 最高 (IDF 最低 = 最冗長)
        let cur_bits = set_bits(&b);
        let worst_remove = cur_bits.iter()
            .max_by_key(|&&bit| freq.get(&(bit as u16)).copied().unwrap_or(0))
            .copied();
        let Some(remove_bit) = worst_remove else { break };

        for _ in 0..NOT_SAMPLE_K {
            let add_bit = not_candidates[(rng.next() as usize) % not_candidates.len()];
            let b_added = set_bit(&b, add_bit);
            let b_swap  = clear_bit(&b_added, remove_bit);
            if popcount(&b_swap) != k { continue; }

            let s = decode_to_string(&b_swap, dict);
            let e = rustc_errors(&s);
            if e < best_err {
                best_err = e;
                best_b = b_swap.clone();
                b = b_swap;
                accepted += 1;
                break;
            }
        }

        if best_err == 0 { break; }
    }

    let final_s = decode_to_string(&best_b, dict);
    SweepRow {
        k,
        init_err: e0,
        final_err: best_err,
        decode_len: final_s.len(),
        accepted,
    }
}

// ── corpus ──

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
    let root = match find_corpus_root() {
        Some(r) => r,
        None => return (HashMap::new(), HashMap::new()),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for repo in REPOS { collect_rs(&root.join(repo), &mut files); }
    let mut dict: HashMap<u16, [u8; 4]> = HashMap::new();
    let mut freq: HashMap<u16, u32> = HashMap::new();
    for f in files.iter().take(40) {
        let bytes = match fs::read(f) { Ok(b) => b, Err(_) => continue };
        for w in bytes.windows(4) {
            let v = ((w[0] as u32) << 24) | ((w[1] as u32) << 16) | ((w[2] as u32) << 8) | (w[3] as u32);
            let h = ((v >> 16) ^ (v & 0xFFFF)) as u16;
            dict.entry(h).or_insert([w[0], w[1], w[2], w[3]]);
            *freq.entry(h).or_insert(0) += 1;
        }
    }
    (dict, freq)
}

fn build_idf_top_mask(freq: &HashMap<u16, u32>, top_k: usize) -> Vec<u64> {
    let mut indexed: Vec<(u32, usize)> = (0..V)
        .map(|i| (freq.get(&(i as u16)).copied().unwrap_or(0), i))
        .collect();
    indexed.sort_unstable();
    let mut mask = vec![0u64; V_WORDS];
    for &(_, bit) in indexed.iter().take(top_k) {
        mask[bit / 64] |= 1u64 << (bit % 64);
    }
    mask
}

// ── bitvec ──

fn init_bitvec(rng: &mut LcgRng, k: usize) -> Vec<u64> {
    let mut b = vec![0u64; V_WORDS];
    let mut set = 0;
    while set < k {
        let i = (rng.next() as usize) % V;
        let w = i / 64;
        let m = 1u64 << (i % 64);
        if b[w] & m == 0 { b[w] |= m; set += 1; }
    }
    b
}

fn popcount(b: &[u64]) -> usize {
    b.iter().map(|x| x.count_ones() as usize).sum()
}

fn set_bit(b: &[u64], i: usize) -> Vec<u64> {
    let mut nb = b.to_vec();
    nb[i / 64] |= 1u64 << (i % 64);
    nb
}

fn clear_bit(b: &[u64], i: usize) -> Vec<u64> {
    let mut nb = b.to_vec();
    nb[i / 64] &= !(1u64 << (i % 64));
    nb
}

fn set_bits(b: &[u64]) -> Vec<usize> {
    let mut out = Vec::new();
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

fn compute_not_masked(b: &[u64], mask: &[u64]) -> Vec<u64> {
    b.iter().zip(mask.iter()).map(|(&bw, &mw)| (!bw) & mw).collect()
}

// ── decode ──

fn decode_to_string(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let bits = set_bits(b);
    let mut out: Vec<u8> = Vec::with_capacity(bits.len() * 4);
    for bit in bits.iter() {
        let h = *bit as u16;
        if let Some(bytes) = dict.get(&h) {
            out.extend_from_slice(bytes);
        } else {
            out.push(((bit >> 8) & 0xFF) as u8);
            out.push((bit & 0xFF) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ── rustc gate ──

fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => "n/a".to_string() }
}

fn rustc_errors(src: &str) -> u32 {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let in_path = dir.join(format!("e211_in_{}.rs", pid));
    let out_path = dir.join(format!("e211_out_{}.rmeta", pid));
    {
        let mut f = match fs::File::create(&in_path) { Ok(f) => f, Err(_) => return 9999 };
        let _ = f.write_all(src.as_bytes());
    }
    let result = Command::new("rustc")
        .arg("--edition").arg("2021")
        .arg("--crate-type").arg("lib")
        .arg("--emit").arg("metadata")
        .arg("--error-format").arg("short")
        .arg("-A").arg("warnings")
        .arg("-o").arg(&out_path)
        .arg(&in_path)
        .output();
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    match result {
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            stderr.lines().filter(|l| l.contains("error[E") || l.contains("error: ") || l.contains(": error:")).count() as u32
        }
        Err(_) => 9999,
    }
}

// ── LCG ──

struct LcgRng { state: u64 }
impl LcgRng {
    fn new(seed: u64) -> Self { Self { state: seed.max(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
}
