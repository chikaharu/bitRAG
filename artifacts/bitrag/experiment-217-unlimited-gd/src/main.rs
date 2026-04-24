// E217: 無制限離散勾配降下 on rustc_err
//
// E216 知見:
//   - CAFEBABE: 1 flip で err 71 → 2 (popcount制約解除が決定的に効いた)
//   - DEADBEEF (init=18), A5A5A5A5 (init=40): 64 候補では平地脱出失敗
//   - V=65536 のうち 64 候補は 0.1% → サンプル不足
//
// E217 拡張:
//   1. SAMPLE_C を大幅増 (256)
//   2. first-improvement (steepest 廃止) — 1 改善見つけ次第即採用
//      → 1 step あたり期待 rustc 呼び出し ≪ SAMPLE_C
//   3. multi-restart: 局所最小に到達したら新ランダム init で再開 (R 回)
//      → best_b は restart 跨ぎで保持
//   4. 予算制限: rustc_calls ≤ BUDGET (時間切れ防止)
//
// アルゴリズム:
//   for restart in 0..R:
//     b ← if restart == 0 { init_random } else { random_init() }
//     loop:
//       if rustc_calls >= BUDGET: stop_all
//       cands ← random sample C bits
//       for v in cands (in random order):
//         e ← rustc_err(b XOR e_v)
//         if e < cur_err:
//           b ← b XOR e_v   (first-improvement 採用)
//           if e < best_err: update best
//           continue outer
//       break (この restart の局所最小)
//
// 期待結果:
//   - CAFEBABE は err=2 から更に下がる
//   - DEADBEEF (init=18), A5A5A5A5 (init=40) も大きいサンプル + restart で脱出を試行

use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::Instant;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const K_INIT: usize = 800;
const SAMPLE_C: usize = 256;
const RESTARTS: usize = 4;
const BUDGET: u64 = 8000;       // rustc 呼び出し総予算 (約 4 分相当)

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

    println!("=== E217 START unlimited-gd ===");
    println!("[config] V={V} K_INIT={K_INIT} SAMPLE_C={SAMPLE_C} RESTARTS={RESTARTS} BUDGET={BUDGET}");
    println!("[rustc] {}", rustc_version());

    let (dict, _freq) = build_4gram_dict_with_freq();
    println!("[corpus] dict_entries = {}", dict.len());

    let mut rng = LcgRng::new(seed);
    let mut best_b = init_random(&mut rng, K_INIT);
    let mut best_err = run_rustc_on_bits(&best_b, &dict);
    let mut rustc_calls = 1u64;
    let mut total_steps = 0u64;
    let mut accepted = 0u64;

    println!("\n[init r0] popcount={K_INIT} rustc_errors={best_err}");
    let mut history: Vec<(u64, u32, u64)> = vec![(0, best_err, K_INIT as u64)];

    let t0 = Instant::now();

    'outer: for restart in 0..RESTARTS {
        let mut b: Vec<u64>;
        let mut cur_err: u32;
        if restart == 0 {
            b = best_b.clone();
            cur_err = best_err;
        } else {
            b = init_random(&mut rng, K_INIT);
            cur_err = run_rustc_on_bits(&b, &dict);
            rustc_calls += 1;
            println!("\n--- restart {restart}: new init err={cur_err} pop={} (calls={rustc_calls}) ---",
                popcount_scalar(&b));
            if cur_err < best_err {
                best_err = cur_err;
                best_b = b.clone();
                println!("    → also new GLOBAL best");
            }
            history.push((rustc_calls, cur_err, popcount_scalar(&b)));
            if rustc_calls >= BUDGET { break 'outer; }
        }

        let mut step_in_restart = 0u64;
        loop {
            if rustc_calls >= BUDGET { break 'outer; }

            let cands = sample_distinct(&mut rng, V, SAMPLE_C);
            let mut found_v: Option<usize> = None;
            let mut found_err: u32 = cur_err;

            // first-improvement scan
            for v in cands {
                if rustc_calls >= BUDGET { break; }
                toggle_bit(&mut b, v);
                let e = run_rustc_on_bits(&b, &dict);
                rustc_calls += 1;
                if e < cur_err {
                    found_v = Some(v);
                    found_err = e;
                    break;  // 採用 (b は flip 適用済みのまま)
                } else {
                    toggle_bit(&mut b, v);  // undo
                }
            }

            match found_v {
                Some(v) => {
                    cur_err = found_err;
                    accepted += 1;
                    step_in_restart += 1;
                    total_steps += 1;
                    let pop = popcount_scalar(&b);
                    let global_marker = if cur_err < best_err {
                        best_err = cur_err;
                        best_b = b.clone();
                        " ★GLOBAL"
                    } else { "" };
                    println!("  [r{restart} step {step_in_restart:>3}] flip {v:>5} → err {cur_err:>3} pop {pop} (calls={rustc_calls}){global_marker}");
                    history.push((rustc_calls, cur_err, pop));
                }
                None => {
                    println!("  [r{restart} step {step_in_restart:>3}] LOCAL MIN err={cur_err} (calls={rustc_calls}) — restart");
                    break;
                }
            }
        }
    }

    let dt = t0.elapsed();
    println!("\n[summary] best_err={best_err} steps={total_steps} accepted={accepted} rustc_calls={rustc_calls} elapsed={:.1}s",
        dt.as_secs_f64());
    println!("[final_popcount] {}", popcount_scalar(&best_b));

    println!("\n[history] (calls, err, pop)");
    for h in &history {
        println!("  {:>5}  err={:>4}  pop={}", h.0, h.1, h.2);
    }

    let _ = fs::create_dir_all("results");
    let p = format!("results/snippet_seed{:016x}.rs", seed);
    let _ = fs::write(&p, decode_to_string(&best_b, &dict));
    println!("[snippet] → {p}");

    println!("=== E217 END ===");
}

// ━━━ utilities ━━━

fn sample_distinct(rng: &mut LcgRng, range: usize, n: usize) -> Vec<usize> {
    let mut seen = HashSet::with_capacity(n * 2);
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
    let in_path  = dir.join(format!("e217_in_{pid}_{nonce}.rs"));
    let out_path = dir.join(format!("e217_out_{pid}_{nonce}.rmeta"));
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
