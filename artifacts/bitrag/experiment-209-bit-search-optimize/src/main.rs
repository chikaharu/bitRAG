// E209: 入力 bit 探索強化 (rustc-pass を目的関数とする整数 hill climb)
//
// パイプライン位置: 探索強化 (A→B→C→D の上流 = 「どんな input bit を選べば
//   最終的に rustc-pass する Rust が生成できるか」を整数で最適化する段)
//
// 公理 A0: 整数演算のみ
// 受理基準: errors の整数 strict 減少 (タイ受理は無し、停滞時は restart)
//
// 設計:
//   - 入力 b ∈ {0,1}^V (V=65536), popcount=K (LCG random で初期化)
//   - decode(b) = b の set bit を index に持ち、各 16bit 値を corpus 4-gram lookup で
//     ASCII バイトに decode する簡易 forward デコーダ。
//     corpus 4-gram → 4 byte 文字列の dict は corpus 全体を 1 回スキャンして構築。
//     b の set bit を昇順に並べ、それぞれの 16bit を 4-gram → 4 byte 連結 → 文字列。
//   - score(b) = E207 と同じ rustc gate で n_errors を取り、`-n_errors` を最大化
//   - 1 step = 1 bit flip (set→unset または unset→set 両方試行)
//     - popcount が K ± 5 の範囲を保つようガード
//   - max_iter = 200, accepted は strict 減少のみ
//   - 平均 errors trend を 10 step ごとに ASCII で出力

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const TARGET_POP: usize = 100;       // 初期 popcount
const MAX_ITER: u32 = 200;
const TREND_EVERY: u32 = 10;
const SAMPLE_FLIPS_PER_STEP: usize = 8; // 1 step あたり試行する flip 候補数

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "run".to_string());
    println!("=== E209 START bit-search-optimize ===");
    println!("[config] V={V} TARGET_POP={TARGET_POP} MAX_ITER={MAX_ITER} mode={mode}");
    println!("[rustc] {}", rustc_version());

    let dict = build_4gram_dict();
    println!("[dict] 4-gram → 4byte entries: {}", dict.len());

    let seed: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0xDEADBEEF_C0FFEE);
    let mut rng = LcgRng::new(seed);
    let mut b = init_bitvec(&mut rng, TARGET_POP);
    let pop0 = popcount(&b);
    println!("[init] popcount={} seed={:#x}", pop0, seed);

    // 初期 score
    let s0 = decode_to_string(&b, &dict);
    let e0 = rustc_errors(&s0);
    println!("[init] decoded len={}, errors={}", s0.len(), e0);
    let mut best_err: u32 = e0;
    let mut best_b = b.clone();

    let mut trend: Vec<(u32, u32)> = vec![(0, e0)];
    let mut accept_count: u32 = 0;
    let mut reject_count: u32 = 0;

    for step in 1..=MAX_ITER {
        let mut step_accepted = false;
        for _ in 0..SAMPLE_FLIPS_PER_STEP {
            let bit = (rng.next() as usize) % V;
            let new_b = flip_bit(&b, bit);
            let pop_new = popcount(&new_b);
            // popcount を K ± 5 に維持 (ガード)
            if pop_new < TARGET_POP.saturating_sub(5) || pop_new > TARGET_POP + 5 {
                continue;
            }
            let s = decode_to_string(&new_b, &dict);
            let e = rustc_errors(&s);
            if e < best_err {
                best_err = e;
                best_b = new_b.clone();
                b = new_b;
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
        if best_err == 0 {
            println!("[step {}] ★ rustc-pass=true 達成", step);
            break;
        }
    }

    println!("\n--- summary ---");
    let final_s = decode_to_string(&best_b, &dict);
    let final_err = rustc_errors(&final_s);
    println!("  final errors    : {}", final_err);
    println!("  initial errors  : {}", e0);
    println!("  delta (init→final): {} ({})", e0 as i64 - final_err as i64,
        if final_err < e0 { "改善" } else if final_err == e0 { "同値" } else { "悪化" });
    println!("  accepted moves  : {}", accept_count);
    println!("  rejected moves  : {}", reject_count);
    println!("  popcount kept   : {} (target {})", popcount(&best_b), TARGET_POP);

    println!("\n--- errors trend (step, best) ---");
    for (st, er) in trend.iter() {
        let bar_n = ((*er as usize) * 40 / e0.max(1) as usize).min(40);
        let bar: String = "#".repeat(bar_n);
        println!("  step {:>3} : {:>4} {}", st, er, bar);
    }

    // 簡易 monotone check
    let mut mono = true;
    for w in trend.windows(2) { if w[1].1 > w[0].1 { mono = false; break; } }
    println!("\n  monotone non-increasing: {}", mono);
    println!("  rustc-pass achieved   : {}", final_err == 0);

    // best snippet を保存
    let _ = fs::write("results/final_snippet.rs", &final_s);
    println!("  best snippet saved → results/final_snippet.rs (len={})", final_s.len());

    println!("=== E209 END ===");
}

// ── corpus 4-gram dict ──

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

/// 16bit インデックス → 4 byte (4-gram) の対応表を構築
/// 同じ 16bit に複数 4-gram があった場合は最初に見つかったものを採用 (整数決定論)
fn build_4gram_dict() -> HashMap<u16, [u8; 4]> {
    let root = match find_corpus_root() {
        Some(r) => r,
        None => return HashMap::new(),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for repo in REPOS { collect_rs(&root.join(repo), &mut files); }
    let mut dict: HashMap<u16, [u8; 4]> = HashMap::new();
    for f in files.iter().take(40) {
        let bytes = match fs::read(f) { Ok(b) => b, Err(_) => continue };
        for w in bytes.windows(4) {
            let v = ((w[0] as u32) << 24) | ((w[1] as u32) << 16) | ((w[2] as u32) << 8) | (w[3] as u32);
            let h = ((v >> 16) ^ (v & 0xFFFF)) as u16;
            dict.entry(h).or_insert_with(|| [w[0], w[1], w[2], w[3]]);
        }
    }
    dict
}

// ── bitvec utilities ──

fn init_bitvec(rng: &mut LcgRng, k: usize) -> Vec<u64> {
    let mut b = vec![0u64; V_WORDS];
    let mut set = 0;
    while set < k {
        let i = (rng.next() as usize) % V;
        let w = i / 64;
        let m = 1u64 << (i % 64);
        if b[w] & m == 0 {
            b[w] |= m;
            set += 1;
        }
    }
    b
}

fn popcount(b: &[u64]) -> usize {
    b.iter().map(|x| x.count_ones() as usize).sum()
}

fn flip_bit(b: &[u64], i: usize) -> Vec<u64> {
    let mut nb = b.to_vec();
    nb[i / 64] ^= 1u64 << (i % 64);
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

// ── decode: set bit → 4-gram dict → bytes 連結 ──

fn decode_to_string(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let bits = set_bits(b);
    let mut out: Vec<u8> = Vec::with_capacity(bits.len() * 4);
    for bit in bits.iter() {
        let h = *bit as u16;
        if let Some(bytes) = dict.get(&h) {
            out.extend_from_slice(bytes);
        } else {
            // dict miss: そのまま 2 byte (LE) として出力
            out.push(((bit >> 8) & 0xFF) as u8);
            out.push((bit & 0xFF) as u8);
        }
    }
    // 非 UTF-8 byte が含まれる場合があるので lossy 変換
    String::from_utf8_lossy(&out).into_owned()
}

// ── rustc gate (E207 と同じ I/F、self-contained) ──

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
    let in_path = dir.join(format!("e209_in_{}.rs", pid));
    let out_path = dir.join(format!("e209_out_{}.rmeta", pid));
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
