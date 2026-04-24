// E215: stepwise rustc-gate + dual-deletion vs indep
//
// E214 で発覚: rustc_err は Johnson グラフ J(V,K) 上で極めて非滑らか。
//   1 swap (Hamming 距離 2) で err が +50〜+400 爆発することがある。
//   → 毎ステップ評価＆reject undo が必須。
//
// 本実験: ステップごと rustc 評価 ✕ 戦略比較
//   indep: r = argmax freq(i ∈ S(b))                         （E212 と同じ）
//          a = rand( ¬S(b) ∩ M_idf )
//   dual:  T_R × T_A 候補から gap = freq(r) - freq(a) 最大ペア（E214 dual）
//
// 評価予算: rustc_calls = MAX_ITER + 1 (毎ステップ)
// 期待値: dual の方が初期収束が速い (greedy gradient が効く)

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;
use std::time::Instant;

const V: usize = 65536;
const V_WORDS: usize = V / 64;
const K: usize = 800;
const MAX_ITER: u64 = 200;
const T_R: usize = 16;
const T_A: usize = 16;
const NOT_SAMPLE_N: usize = 16;     // indep のリトライ数
const IDF_TOP_FRAC: usize = 8;

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

#[derive(Clone, Copy, Debug)]
enum Strategy { Indep, Dual }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = args.iter().skip(1).find_map(|s| {
        if s.starts_with("0x") { u64::from_str_radix(&s[2..], 16).ok() } else { s.parse().ok() }
    }).unwrap_or(0xDEADBEEF_C0FFEE);

    println!("=== E215 START dual-stepwise ===");
    println!("[config] V={V} K={K} MAX_ITER={MAX_ITER} T_R={T_R} T_A={T_A} NOT_SAMPLE_N={NOT_SAMPLE_N}");
    println!("[rustc] {}", rustc_version());

    let (dict, freq) = build_4gram_dict_with_freq();
    let idf_mask = build_idf_top_mask(&freq, V / IDF_TOP_FRAC);
    let freq_arr = build_freq_array(&freq);
    println!("[corpus] dict_entries = {}  idf_mask_pop = {}",
        freq.len(), popcount_scalar(&idf_mask));

    for &(name, strat) in &[("indep", Strategy::Indep), ("dual", Strategy::Dual)] {
        println!("\n############## strategy = {name} ##############");
        let mut rng = LcgRng::new(seed);
        let init_b = init_random(&mut rng, K);
        let init_err = run_rustc_on_bits(&init_b, &dict);
        println!("[init] popcount={K}  rustc_errors={init_err}");

        let t0 = Instant::now();
        let r = climb(init_b, init_err, strat, &freq_arr, &idf_mask, &dict, &mut rng);
        let dt = t0.elapsed();

        println!("[done] best_err={}  accept={}  rustc_calls={}  elapsed={:.2}s",
            r.best_err, r.accept, r.rustc_calls, dt.as_secs_f64());
        println!("[trajectory]: {:?}", r.history);

        let _ = fs::create_dir_all("results");
        let p = format!("results/snippet_{name}_seed{:016x}.rs", seed);
        let _ = fs::write(&p, decode_to_string(&r.best_b, &dict));
    }

    println!("\n=== E215 END ===");
}

struct R { best_b: Vec<u64>, best_err: u32, accept: u64, rustc_calls: u64, history: Vec<u32> }

fn climb(
    init_b: Vec<u64>, init_err: u32, strat: Strategy,
    freq_arr: &[u32], idf_mask: &[u64], dict: &HashMap<u16, [u8; 4]>,
    rng: &mut LcgRng,
) -> R {
    let mut b = init_b;
    let mut best_err = init_err;
    let mut best_b = b.clone();
    let mut accept = 0u64;
    let mut rustc_calls = 1u64;
    let mut history = vec![init_err];

    for step in 0..MAX_ITER {
        let r_set = top_k_in_set(&b, freq_arr, T_R, true);
        let a_set = top_k_not_in_set_masked(&b, idf_mask, freq_arr, T_A, true);
        if r_set.is_empty() || a_set.is_empty() { break; }

        let mut accepted_this_step = false;

        match strat {
            Strategy::Indep => {
                // E212 と同じ: r 固定 (max freq), a を NOT_SAMPLE_N 回試す
                let r = r_set[0];
                for _ in 0..NOT_SAMPLE_N {
                    let a = a_set[(rng.next() as usize) % a_set.len()];
                    toggle_bit(&mut b, a); toggle_bit(&mut b, r);
                    let err = run_rustc_on_bits(&b, dict);
                    rustc_calls += 1;
                    if err <= best_err {
                        if err < best_err { best_b = b.clone(); }
                        best_err = err;
                        accept += 1;
                        accepted_this_step = true;
                        break;
                    } else {
                        toggle_bit(&mut b, a); toggle_bit(&mut b, r); // undo
                    }
                }
            }
            Strategy::Dual => {
                // gap 上位 NOT_SAMPLE_N ペアを試す
                let mut pairs: Vec<(i64, usize, usize)> = Vec::with_capacity(T_R * T_A);
                for &rr in &r_set {
                    for &aa in &a_set {
                        let g = freq_arr[rr] as i64 - freq_arr[aa] as i64;
                        pairs.push((g, aa, rr));
                    }
                }
                pairs.sort_unstable_by(|x, y| y.0.cmp(&x.0));

                for (_, a, r) in pairs.iter().take(NOT_SAMPLE_N) {
                    toggle_bit(&mut b, *a); toggle_bit(&mut b, *r);
                    let err = run_rustc_on_bits(&b, dict);
                    rustc_calls += 1;
                    if err <= best_err {
                        if err < best_err { best_b = b.clone(); }
                        best_err = err;
                        accept += 1;
                        accepted_this_step = true;
                        break;
                    } else {
                        toggle_bit(&mut b, *a); toggle_bit(&mut b, *r);
                    }
                }
            }
        }

        history.push(best_err);
        if accepted_this_step && (step < 10 || step % 20 == 0) {
            println!("  [step {:>3}] {:?} err → {}  accept={accept}  rustc_calls={rustc_calls}",
                step + 1, strat, best_err);
        }
    }

    R { best_b, best_err, accept, rustc_calls, history }
}

// ━━━ 候補抽出 ━━━

fn top_k_in_set(b: &[u64], freq_arr: &[u32], top: usize, high_freq: bool) -> Vec<usize> {
    let mut bits: Vec<(u32, usize)> = set_bits_vec(b)
        .into_iter().map(|i| (freq_arr[i], i)).collect();
    if high_freq { bits.sort_unstable_by(|x, y| y.0.cmp(&x.0)); }
    else         { bits.sort_unstable(); }
    bits.into_iter().take(top).map(|(_, i)| i).collect()
}

fn top_k_not_in_set_masked(b: &[u64], mask: &[u64], freq_arr: &[u32], top: usize, low_freq: bool) -> Vec<usize> {
    let cand: Vec<u64> = b.iter().zip(mask.iter()).map(|(&bw, &mw)| (!bw) & mw).collect();
    let mut bits: Vec<(u32, usize)> = set_bits_vec(&cand)
        .into_iter().map(|i| (freq_arr[i], i)).collect();
    if low_freq { bits.sort_unstable(); }
    else        { bits.sort_unstable_by(|x, y| y.0.cmp(&x.0)); }
    bits.into_iter().take(top).map(|(_, i)| i).collect()
}

// ━━━ utilities ━━━

fn popcount_scalar(b: &[u64]) -> u64 { b.iter().map(|x| x.count_ones() as u64).sum() }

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

fn build_freq_array(freq: &HashMap<u16, u32>) -> Vec<u32> {
    let mut arr = vec![0u32; V];
    for (&h, &f) in freq.iter() { arr[h as usize] = f; }
    arr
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
fn build_idf_top_mask(freq: &HashMap<u16, u32>, top_k: usize) -> Vec<u64> {
    let mut indexed: Vec<(u32, usize)> = (0..V)
        .map(|i| (freq.get(&(i as u16)).copied().unwrap_or(0), i))
        .collect();
    indexed.sort_unstable();
    let mut mask = vec![0u64; V_WORDS];
    for &(_, bit) in indexed.iter().take(top_k) { mask[bit / 64] |= 1u64 << (bit % 64); }
    mask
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
    let in_path  = dir.join(format!("e215_in_{pid}_{nonce}.rs"));
    let out_path = dir.join(format!("e215_out_{pid}_{nonce}.rmeta"));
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
