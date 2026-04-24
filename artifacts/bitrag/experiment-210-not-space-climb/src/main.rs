// E210: NOT空間 hill climb (NOT空間から IDF重み付きで候補を引く)
//
// E209 との差異:
//   1. flip 候補を NOT(b) & idf_top_mask から陽に列挙 (追加候補に特化)
//   2. swap 操作: NOT空間から bit を 1 つ追加 + current から最低 IDF bit を削除
//      → popcount を TARGET_POP に完全固定
//   3. IDF重み: corpus 4-gram 頻度の逆数で NOT空間ビットを優先 (整数 = A0 準拠)
//      weight(bit) ∝ 1 / (freq[bit] + 1) を IDF 上位 1/IDF_TOP_FRAC に絞る
//   4. 削除候補: current set bits の中で freq が最高 (= IDF 最低 = 最冗長) を削除
//
// 公理 A0: 整数演算のみ (浮動小数 0 件)
// 受理基準: errors strict 減少のみ (< のみ、タイ不受理)

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const TARGET_POP: usize = 100;
const MAX_ITER: u32 = 400;
const TREND_EVERY: u32 = 20;
const NOT_SAMPLE_K: usize = 16; // NOT空間から引く候補数 / step
const IDF_TOP_FRAC: usize = 8;  // NOT空間を IDF 上位 1/IDF_TOP_FRAC に絞ってからサンプリング

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    println!("=== E210 START not-space-climb ===");
    println!("[config] V={V} TARGET_POP={TARGET_POP} MAX_ITER={MAX_ITER}");
    println!("[config] NOT_SAMPLE_K={NOT_SAMPLE_K} IDF_TOP_FRAC=1/{IDF_TOP_FRAC}");
    println!("[rustc] {}", rustc_version());

    let (dict, freq) = build_4gram_dict_with_freq();
    println!("[dict] 4-gram entries={} freq entries={}", dict.len(), freq.len());

    // IDF 上位 V/IDF_TOP_FRAC ビットのマスクを作成 (低 freq = 高 IDF)
    let idf_top_mask = build_idf_top_mask(&freq, V / IDF_TOP_FRAC);
    let mask_pop: usize = popcount(&idf_top_mask);
    println!("[idf_mask] top-{} bits set", mask_pop);

    let seed: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0xDEADBEEF_C0FFEE);
    let mut rng = LcgRng::new(seed);
    let mut b = init_bitvec(&mut rng, TARGET_POP);
    let pop0 = popcount(&b);
    println!("[init] popcount={} seed={:#x}", pop0, seed);

    let s0 = decode_to_string(&b, &dict);
    let e0 = rustc_errors(&s0);
    println!("[init] decoded len={}, errors={}", s0.len(), e0);

    let mut best_err: u32 = e0;
    let mut best_b = b.clone();
    let mut trend: Vec<(u32, u32)> = vec![(0, e0)];
    let mut accept_count: u32 = 0;
    let mut reject_count: u32 = 0;

    for step in 1..=MAX_ITER {
        // NOT空間 = unset bits, IDF top mask との AND で絞る
        let not_b_masked = compute_not_masked(&b, &idf_top_mask);
        let not_candidates = set_bits(&not_b_masked);

        if not_candidates.is_empty() {
            println!("[step {:>3}] NOT空間(IDF masked)が空 — terminate", step);
            break;
        }

        // current set bits の中で最も freq が高い (IDF 最低 = 最冗長) ビットを削除候補とする
        let cur_bits = set_bits(&b);
        let worst_remove = cur_bits.iter()
            .max_by_key(|&&bit| freq.get(&(bit as u16)).copied().unwrap_or(0))
            .copied();
        let Some(remove_bit) = worst_remove else { break };

        let mut step_accepted = false;
        for _ in 0..NOT_SAMPLE_K {
            // NOT空間(IDF上位)からランダムに 1 つ引く
            let add_bit = not_candidates[(rng.next() as usize) % not_candidates.len()];

            // swap: add_bit を追加, remove_bit を削除 → popcount = TARGET_POP に固定
            let b_added = set_bit(&b, add_bit);
            let b_swap  = clear_bit(&b_added, remove_bit);

            // サニティチェック (add_bit が既に set なら skip)
            if popcount(&b_swap) != TARGET_POP {
                continue;
            }

            let s = decode_to_string(&b_swap, &dict);
            let e = rustc_errors(&s);
            if e < best_err {
                best_err = e;
                best_b = b_swap.clone();
                b = b_swap;
                accept_count += 1;
                step_accepted = true;
                break;
            } else {
                reject_count += 1;
            }
        }

        if step % TREND_EVERY == 0 || step_accepted {
            trend.push((step, best_err));
        }
        if step % TREND_EVERY == 0 {
            println!("[step {:>3}] best_errors={} accepted={} rejected={} (popcount={})",
                step, best_err, accept_count, reject_count, popcount(&b));
        }
        if step_accepted {
            println!("[step {:>3}] ACCEPT errors→{}", step, best_err);
        }
        if best_err == 0 {
            println!("[step {}] ★ rustc-pass=true 達成", step);
            break;
        }
    }

    println!("\n--- summary ---");
    let final_s = decode_to_string(&best_b, &dict);
    let final_err = rustc_errors(&final_s);
    println!("  final errors      : {}", final_err);
    println!("  initial errors    : {}", e0);
    println!("  delta (init→final): {} ({})",
        e0 as i64 - final_err as i64,
        if final_err < e0 { "改善" } else if final_err == e0 { "同値" } else { "悪化" });
    println!("  accepted moves    : {}", accept_count);
    println!("  rejected moves    : {}", reject_count);
    println!("  accept rate       : {}/{} = {}%",
        accept_count, accept_count + reject_count,
        if accept_count + reject_count > 0 {
            100 * accept_count / (accept_count + reject_count)
        } else { 0 });
    println!("  popcount fixed at : {} (target {})", popcount(&best_b), TARGET_POP);

    println!("\n--- errors trend (step, best) ---");
    for (st, er) in trend.iter() {
        let bar_n = ((*er as usize) * 40 / e0.max(1) as usize).min(40);
        let bar: String = "#".repeat(bar_n);
        println!("  step {:>3} : {:>4} {}", st, er, bar);
    }

    let mut mono = true;
    for w in trend.windows(2) { if w[1].1 > w[0].1 { mono = false; break; } }
    println!("\n  monotone non-increasing : {}", mono);
    println!("  rustc-pass achieved     : {}", final_err == 0);

    let _ = fs::create_dir_all("results");
    let _ = fs::write("results/final_snippet.rs", &final_s);
    println!("  best snippet saved → results/final_snippet.rs (len={})", final_s.len());

    println!("=== E210 END ===");
}

// ── corpus 4-gram dict + freq ──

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

/// IDF 上位 top_k ビット (低 freq 順) のマスクを構築
fn build_idf_top_mask(freq: &HashMap<u16, u32>, top_k: usize) -> Vec<u64> {
    let mut indexed: Vec<(u32, usize)> = (0..V)
        .map(|i| {
            let f = freq.get(&(i as u16)).copied().unwrap_or(0);
            (f, i)
        })
        .collect();
    // 低 freq 順 (freq 同値時は index 昇順で決定論的)
    indexed.sort_unstable();

    let mut mask = vec![0u64; V_WORDS];
    for &(_, bit) in indexed.iter().take(top_k) {
        mask[bit / 64] |= 1u64 << (bit % 64);
    }
    mask
}

// ── bitvec utilities ──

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

/// NOT(b) AND mask → b の中で 0 かつ mask が 1 のビット集合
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

// ── rustc gate (E209 と同一 I/F) ──

fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "rustc unavailable".to_string(),
    }
}

fn rustc_errors(src: &str) -> u32 {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let in_path = dir.join(format!("e210_in_{}.rs", pid));
    let out_path = dir.join(format!("e210_out_{}.rmeta", pid));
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
            let mut n: u32 = 0;
            for line in stderr.lines() {
                if line.contains("error[E") || line.contains("error: ") || line.contains(": error:") {
                    n += 1;
                }
            }
            n
        }
        Err(_) => 9999,
    }
}

// ── LCG random ──

struct LcgRng { state: u64 }
impl LcgRng {
    fn new(seed: u64) -> Self { Self { state: seed.max(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
}
