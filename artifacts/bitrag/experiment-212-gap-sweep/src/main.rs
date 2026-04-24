// E212: K=800 連続0数 (gap) sweep
//
// 目的: K=800 を固定し、set bit 間の連続0数 G をスイープして
//   rustc-pass 到達容易性への影響を測定する
//
// 設計:
//   - gap G = set bit 間に挟まる連続0の個数 (exact, deterministic)
//   - bit i の位置 = i × (G+1)   (0-indexed)
//   - 制約: K × (G+1) ≤ V=65536  →  G ≤ floor(V/K) - 1 = 80
//   - G=0:  bit 0,1,2,...,799 (全て隣接)
//   - G=80: bit 0,81,162,...,64719 (最大等間隔)
//   - G=random: LCG ランダム配置 (E210/E211 と同じ baseline)
//
// 各 G について:
//   1. 初期 bitvec を gap 制約で構築
//   2. NOT空間 IDF-swap hill climb (200 iter, E210 と同設定)
//   3. init_err / final_err / decode_len / 連続0統計を報告
//
// 公理 A0: 整数演算のみ

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const K: usize = 800;         // 固定 popcount
const MAX_ITER: u32 = 200;
const NOT_SAMPLE_N: usize = 16;
const IDF_TOP_FRAC: usize = 8;

// G=random は 9999 をセンチネルとして使う
const SWEEP_GAP: &[usize] = &[0, 1, 2, 4, 8, 16, 32, 48, 64, 80, 9999];

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    println!("=== E212 START gap-sweep (K={K}) ===");
    println!("[config] V={V} K={K} MAX_ITER={MAX_ITER}");
    println!("[config] NOT_SAMPLE_N={NOT_SAMPLE_N} IDF_TOP_FRAC=1/{IDF_TOP_FRAC}");
    println!("[config] SWEEP_GAP={:?}", SWEEP_GAP);
    println!("[rustc] {}", rustc_version());

    let (dict, freq) = build_4gram_dict_with_freq();
    println!("[dict] entries={} freq_entries={}", dict.len(), freq.len());

    let idf_top_mask = build_idf_top_mask(&freq, V / IDF_TOP_FRAC);
    println!("[idf_mask] top-{} bits set\n", popcount(&idf_top_mask));

    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0xDEADBEEF_C0FFEE);

    let mut rows: Vec<Row> = Vec::new();

    for &g in SWEEP_GAP {
        let label = if g == 9999 { "random".to_string() } else { format!("{}", g) };
        println!("━━━ G={} ━━━", label);

        let mut rng = LcgRng::new(seed.wrapping_add(g as u64 * 0x9E3779B97F4A7C15));
        let b_init = if g == 9999 {
            init_random(&mut rng, K)
        } else {
            init_gapped(g)
        };

        // 連続0統計
        let (min_z, max_z, avg_z_x100) = zero_run_stats(&b_init);
        println!("  [zero_runs] min={} max={} avg={}.{:02}", min_z, max_z, avg_z_x100 / 100, avg_z_x100 % 100);

        let s0 = decode_to_string(&b_init, &dict);
        let e0 = rustc_errors(&s0);
        println!("  [init] decoded_len={} errors={}", s0.len(), e0);

        let (best_b, best_err, accepted) = hill_climb(b_init, e0, &dict, &freq, &idf_top_mask, &mut rng);
        let final_s = decode_to_string(&best_b, &dict);

        println!("  G={:<6}  init_err={:>3}  final_err={:>3}  delta={:>3}  decode_len={:>5}  accepted={:>2}",
            label, e0, best_err,
            e0 as i64 - best_err as i64,
            final_s.len(), accepted);
        println!();

        rows.push(Row { g, label, init_err: e0, final_err: best_err, decode_len: final_s.len(), accepted, min_z, max_z, avg_z_x100 });
    }

    // サマリテーブル
    println!("=== gap-sweep summary ===");
    println!("{:>8} {:>5} {:>9} {:>6} {:>11} {:>8} {:>6} {:>6} {:>7} {:>5}",
        "G", "min_z", "max_z", "avg_z", "decode_len", "init_err", "final", "delta", "accept", "pass");
    for r in &rows {
        println!("{:>8} {:>5} {:>9} {:>5}.{:02} {:>11} {:>8} {:>6} {:>6} {:>7} {:>5}",
            r.label, r.min_z, r.max_z, r.avg_z_x100 / 100, r.avg_z_x100 % 100,
            r.decode_len, r.init_err, r.final_err,
            r.init_err as i64 - r.final_err as i64,
            r.accepted,
            if r.final_err == 0 { "YES★" } else { "no" });
    }

    if let Some(best) = rows.iter().min_by_key(|r| r.final_err) {
        println!("\n  最良 G = {} (final_err={})", best.label, best.final_err);
    }

    // ASCII bar: final_err vs G
    println!("\n--- final_err vs G ---");
    let max_e = rows.iter().map(|r| r.final_err).max().unwrap_or(1).max(1);
    for r in &rows {
        let bar_n = (r.final_err as usize * 40 / max_e as usize).min(40);
        println!("  G={:<6} : {:>4} {}", r.label, r.final_err, "#".repeat(bar_n));
    }

    // CSV 保存
    let _ = fs::create_dir_all("results");
    let mut csv = String::from("g,min_z,max_z,avg_z_x100,decode_len,init_err,final_err,delta,accepted,rustc_pass\n");
    for r in &rows {
        csv.push_str(&format!("{},{},{},{},{},{},{},{},{},{}\n",
            r.g, r.min_z, r.max_z, r.avg_z_x100, r.decode_len, r.init_err, r.final_err,
            r.init_err as i64 - r.final_err as i64, r.accepted,
            if r.final_err == 0 { 1 } else { 0 }));
    }
    let _ = fs::write("results/gap_sweep.csv", &csv);
    println!("\n  CSV saved → results/gap_sweep.csv");
    println!("=== E212 END ===");
}

struct Row {
    g: usize,
    label: String,
    init_err: u32,
    final_err: u32,
    decode_len: usize,
    accepted: u32,
    min_z: usize,
    max_z: usize,
    avg_z_x100: usize,
}

// ── 初期化 ──

/// bit i を位置 i×(G+1) に配置 (G=連続0数、deterministic)
fn init_gapped(g: usize) -> Vec<u64> {
    let mut b = vec![0u64; V_WORDS];
    for i in 0..K {
        let pos = i * (g + 1);
        if pos < V {
            b[pos / 64] |= 1u64 << (pos % 64);
        }
    }
    b
}

/// LCG ランダム配置 (E210 と同一)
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

/// 連続0ランの統計: (min, max, avg×100)
fn zero_run_stats(b: &[u64]) -> (usize, usize, usize) {
    let bits: Vec<usize> = set_bits(b);
    if bits.is_empty() { return (0, 0, 0); }
    let mut runs: Vec<usize> = Vec::new();
    // 先頭の 0 ラン
    if bits[0] > 0 { runs.push(bits[0]); }
    for w in bits.windows(2) {
        runs.push(w[1] - w[0] - 1);
    }
    // 末尾の 0 ラン
    let tail = V - 1 - bits[bits.len() - 1];
    if tail > 0 { runs.push(tail); }
    let min_z = *runs.iter().min().unwrap_or(&0);
    let max_z = *runs.iter().max().unwrap_or(&0);
    let sum: usize = runs.iter().sum();
    let avg_x100 = if runs.is_empty() { 0 } else { sum * 100 / runs.len() };
    (min_z, max_z, avg_x100)
}

// ── hill climb (E210 と同一ロジック) ──

fn hill_climb(
    init_b: Vec<u64>,
    e0: u32,
    dict: &HashMap<u16, [u8; 4]>,
    freq: &HashMap<u16, u32>,
    idf_top_mask: &[u64],
    rng: &mut LcgRng,
) -> (Vec<u64>, u32, u32) {
    let mut b = init_b;
    let mut best_err = e0;
    let mut best_b = b.clone();
    let mut accepted: u32 = 0;

    for _ in 1..=MAX_ITER {
        let not_masked = compute_not_masked(&b, idf_top_mask);
        let not_cands = set_bits(&not_masked);
        if not_cands.is_empty() { break; }

        let cur_bits = set_bits(&b);
        let worst = cur_bits.iter()
            .max_by_key(|&&bit| freq.get(&(bit as u16)).copied().unwrap_or(0))
            .copied();
        let Some(rm) = worst else { break };

        for _ in 0..NOT_SAMPLE_N {
            let add = not_cands[(rng.next() as usize) % not_cands.len()];
            let b2 = clear_bit(&set_bit(&b, add), rm);
            if popcount(&b2) != K { continue; }
            let e = rustc_errors(&decode_to_string(&b2, dict));
            if e < best_err {
                best_err = e;
                best_b = b2.clone();
                b = b2;
                accepted += 1;
                break;
            }
        }
        if best_err == 0 { break; }
    }
    (best_b, best_err, accepted)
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
    let root = match find_corpus_root() { Some(r) => r, None => return (HashMap::new(), HashMap::new()) };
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
    let mut indexed: Vec<(u32, usize)> = (0..V).map(|i| (freq.get(&(i as u16)).copied().unwrap_or(0), i)).collect();
    indexed.sort_unstable();
    let mut mask = vec![0u64; V_WORDS];
    for &(_, bit) in indexed.iter().take(top_k) { mask[bit / 64] |= 1u64 << (bit % 64); }
    mask
}

// ── bitvec ──

fn popcount(b: &[u64]) -> usize { b.iter().map(|x| x.count_ones() as usize).sum() }

fn set_bit(b: &[u64], i: usize) -> Vec<u64> {
    let mut nb = b.to_vec(); nb[i / 64] |= 1u64 << (i % 64); nb
}

fn clear_bit(b: &[u64], i: usize) -> Vec<u64> {
    let mut nb = b.to_vec(); nb[i / 64] &= !(1u64 << (i % 64)); nb
}

fn set_bits(b: &[u64]) -> Vec<usize> {
    let mut out = Vec::new();
    for (wi, &w) in b.iter().enumerate() {
        let mut x = w;
        while x != 0 { let lb = x.trailing_zeros() as usize; out.push(wi * 64 + lb); x &= x - 1; }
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
        if let Some(bytes) = dict.get(&h) { out.extend_from_slice(bytes); }
        else { out.push(((bit >> 8) & 0xFF) as u8); out.push((bit & 0xFF) as u8); }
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
    let in_path = dir.join(format!("e212_in_{}.rs", pid));
    let out_path = dir.join(format!("e212_out_{}.rmeta", pid));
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

// ── LCG ──

struct LcgRng { state: u64 }
impl LcgRng {
    fn new(seed: u64) -> Self { Self { state: seed.max(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
}
