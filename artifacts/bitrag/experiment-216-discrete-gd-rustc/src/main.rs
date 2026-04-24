// E216: 真の離散勾配降下 on rustc_err
//
// E175b との対応:
//   E175b : f(b) = q[g] - max_{j≠g} q[j]  ∈ ℤ   (連続的, 線形 in b)
//           近傍 = Hamming-1 全 V 候補, popcount 自由
//           勾配 = Δf を O(N) で増分計算 → 全候補 steepest 可能
//
//   E216  : f(b) = rustc_err(b)  ∈ ℕ              (離散ジャンプ, 非線形)
//           近傍 = Hamming-1, popcount 自由         ← E175b と同じ構造
//           勾配 = rustc 呼び出し (delta 不可)      ← 全候補不可
//           → stochastic steepest descent (C 個サンプルから最良)
//
// E215 との対応:
//   E215  : Hamming-2 swap (popcount=K 固定) → 5×10⁷ 候補から indep/dual サンプル
//           → 全 6 ラン accept=0 (局所最小 plateau)
//   E216  : Hamming-1 flip (popcount自由) → V=65536 候補から C=64 サンプル
//           → popcount制約を外すことで Boolean cube 全体を探索
//
// アルゴリズム:
//   t = 0
//   loop:
//     cands = sample C bits uniformly from [0..V)
//     best_v = argmin_{v ∈ cands} rustc_err(b XOR e_v)
//     if rustc_err(b XOR e_{best_v}) < rustc_err(b):
//       b ← b XOR e_{best_v}    (採用)
//     else:
//       break (局所最小)
//
// パラメータ比較 (rustc 予算同等):
//   E215 indep: 200 step × 16 = 3200 rustc/run
//   E216:       50 step × 64 = 3200 rustc/run

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::Instant;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const K_INIT: usize = 800;       // 初期 popcount (以後自由)
const MAX_STEP: u64 = 50;
const SAMPLE_C: usize = 64;      // 各 step の候補数

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = args.iter().skip(1).find_map(|s| {
        if s.starts_with("0x") { u64::from_str_radix(&s[2..], 16).ok() } else { s.parse().ok() }
    }).unwrap_or(0xDEADBEEF_C0FFEE);

    println!("=== E216 START discrete-gd-rustc ===");
    println!("[config] V={V} K_INIT={K_INIT} MAX_STEP={MAX_STEP} SAMPLE_C={SAMPLE_C}");
    println!("[budget] rustc_calls ≈ {} (= MAX_STEP × SAMPLE_C + init)", MAX_STEP * SAMPLE_C as u64 + 1);
    println!("[rustc] {}", rustc_version());

    let (dict, _freq) = build_4gram_dict_with_freq();
    println!("[corpus] dict_entries = {}", dict.len());

    let mut rng = LcgRng::new(seed);
    let init_b = init_random(&mut rng, K_INIT);
    let init_err = run_rustc_on_bits(&init_b, &dict);
    let init_pop = popcount_scalar(&init_b);
    println!("\n[init] popcount={init_pop} rustc_errors={init_err}");

    let t0 = Instant::now();
    let r = discrete_gd(init_b, init_err, &dict, &mut rng);
    let dt = t0.elapsed();

    println!("\n[done] best_err={} final_popcount={} steps={} rustc_calls={} elapsed={:.1}s",
        r.best_err, popcount_scalar(&r.best_b), r.steps, r.rustc_calls, dt.as_secs_f64());
    println!("[trajectory] {:?}", r.history);
    println!("[popcount-traj] {:?}", r.pop_history);

    let _ = fs::create_dir_all("results");
    let p = format!("results/snippet_seed{:016x}.rs", seed);
    let _ = fs::write(&p, decode_to_string(&r.best_b, &dict));
    println!("[snippet] → {p}");

    println!("=== E216 END ===");
}

struct R {
    best_b: Vec<u64>,
    best_err: u32,
    steps: u64,
    rustc_calls: u64,
    history: Vec<u32>,
    pop_history: Vec<u64>,
}

fn discrete_gd(init_b: Vec<u64>, init_err: u32, dict: &HashMap<u16, [u8; 4]>, rng: &mut LcgRng) -> R {
    let mut b = init_b;
    let mut best_err = init_err;
    let mut best_b = b.clone();
    let mut history = vec![init_err];
    let mut pop_history = vec![popcount_scalar(&b)];
    let mut rustc_calls = 1u64;
    let mut steps = 0u64;

    for step in 0..MAX_STEP {
        // C 個の候補を一様サンプル (重複なし)
        let cands = sample_distinct(rng, V, SAMPLE_C);

        // 各候補で flip → rustc → 元に戻す
        let mut best_v: Option<usize> = None;
        let mut best_local_err = best_err;

        for &v in &cands {
            toggle_bit(&mut b, v);
            let e = run_rustc_on_bits(&b, dict);
            rustc_calls += 1;
            if e < best_local_err {
                best_local_err = e;
                best_v = Some(v);
            }
            toggle_bit(&mut b, v); // undo
        }

        match best_v {
            Some(v) => {
                toggle_bit(&mut b, v); // 採用
                best_err = best_local_err;
                best_b = b.clone();
                steps += 1;
                let pop = popcount_scalar(&b);
                history.push(best_err);
                pop_history.push(pop);
                println!("  [step {:>2}] flip bit {} → err {} pop {} (calls={})",
                    step + 1, v, best_err, pop, rustc_calls);
            }
            None => {
                history.push(best_err);
                pop_history.push(popcount_scalar(&b));
                println!("  [step {:>2}] no improvement among {} cands (best={}) → STOP",
                    step + 1, SAMPLE_C, best_err);
                break;
            }
        }
    }

    R { best_b, best_err, steps, rustc_calls, history, pop_history }
}

// ━━━ utilities ━━━

fn sample_distinct(rng: &mut LcgRng, range: usize, n: usize) -> Vec<usize> {
    let mut seen = std::collections::HashSet::with_capacity(n * 2);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let v = (rng.next() as usize) % range;
        if seen.insert(v) { out.push(v); }
    }
    out
}

fn popcount_scalar(b: &[u64]) -> u64 { b.iter().map(|x| x.count_ones() as u64).sum() }

fn set_bits_vec(b: &[u64]) -> Vec<usize> {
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

fn toggle_bit(b: &mut [u64], i: usize) { b[i / 64] ^= 1u64 << (i % 64); }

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

// ━━━ corpus ━━━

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

// ━━━ decode + rustc ━━━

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

fn run_rustc_on_bits(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> u32 {
    let s = decode_to_string(b, dict);
    rustc_errors(&s)
}

fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => "n/a".to_string() }
}

fn rustc_errors(src: &str) -> u32 {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let nonce = unsafe { COUNTER += 1; COUNTER };
    let in_path  = dir.join(format!("e216_in_{pid}_{nonce}.rs"));
    let out_path = dir.join(format!("e216_out_{pid}_{nonce}.rmeta"));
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

static mut COUNTER: u64 = 0;

// ━━━ LCG ━━━

struct LcgRng { state: u64 }
impl LcgRng {
    fn new(seed: u64) -> Self { Self { state: seed.max(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.state
    }
}
