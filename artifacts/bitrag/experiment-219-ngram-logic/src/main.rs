// E219: n-gram スイープ + 論理演算消去 (XOR/NXOR/NOR)
//
// 動機:
//   E218 で 4-gram の対角残差 = 1 (delimiter mismatch) と判明。
//   問1: n を変えると対角次元はどう変化するか?
//   問2: 残差 1 は 2 つの bitvec の XOR / NXOR / NOR で打ち消せるか?
//
// 設計:
//   Phase-A: n ∈ {3, 4, 5, 6, 7, 8, 16, 32} で
//     real Rust → encode_n → decode_n → rustc_err 集計
//     V=65536 固定 (16-bit hash)。dict は corpus から構築。
//
//   Phase-B: 4-gram 固定で 2 ファイル b_a, b_b を取り
//     OR / AND / XOR / NXOR / NOR / b_a∖b_b / b_b∖b_a
//     を decode → rustc。残差ゼロ化が起こるか観察。
//
//   Phase-C: err=1 plateau に「単一 bit 補正」XOR を試す。
//     1 bit 全数走査 (V=65536) で err=0 に届くか。これは Hamming-1 GD と同義。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

const NS: &[usize] = &[3, 4, 5, 6, 7, 8, 16, 32];

fn main() {
    println!("=== E219 START ngram-logic ===");
    println!("[rustc] {}", rustc_version());

    let real_files = collect_real_rust_files();
    println!("[corpus] real files = {}", real_files.len());

    // 同一 8 ファイルを各 n で評価
    let test_files: Vec<PathBuf> = real_files.iter()
        .filter(|p| {
            let len = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            len >= 200 && len <= 8000
        })
        .take(8).cloned().collect();
    println!("[test] selected {} files", test_files.len());

    // ━━━ Phase-A: n-gram スイープ ━━━
    println!("\n--- Phase-A: n-gram sweep (encode → decode → rustc) ---");
    println!("  {:>3}  {:>5}  {:>5}  {:>5}  {:>6}  {:>5}",
        "n", "min", "avg", "max", "dict", "pop");
    for &n in NS {
        let dict = build_ngram_dict(&real_files, n);
        let mut errs: Vec<u32> = Vec::new();
        let mut pops: Vec<u64> = Vec::new();
        for path in &test_files {
            let bytes = match fs::read(path) { Ok(b) => b, Err(_) => continue };
            if bytes.len() < n + 1 { continue; }
            let bv = encode_ngram(&bytes, n);
            let pop = popcount(&bv);
            let decoded = decode_ngram(&bv, &dict, n);
            let (err, _) = rustc_err_msg(&decoded);
            errs.push(err);
            pops.push(pop);
        }
        if errs.is_empty() { continue; }
        let mn = errs.iter().min().copied().unwrap_or(0);
        let mx = errs.iter().max().copied().unwrap_or(0);
        let av = errs.iter().sum::<u32>() / errs.len() as u32;
        let pop_avg = pops.iter().sum::<u64>() / pops.len() as u64;
        println!("  {:>3}  {:>5}  {:>5}  {:>5}  {:>6}  {:>5}",
            n, mn, av, mx, dict.len(), pop_avg);
    }

    // ━━━ Phase-B: 論理演算消去 (4-gram, 2 ファイルペア) ━━━
    println!("\n--- Phase-B: logic ops on file-pair bitvecs (n=4) ---");
    let dict4 = build_ngram_dict(&real_files, 4);
    if test_files.len() >= 2 {
        for i in 0..test_files.len().min(4) {
            for j in (i+1)..test_files.len().min(4) {
                let ba = encode_ngram(&fs::read(&test_files[i]).unwrap_or_default(), 4);
                let bb = encode_ngram(&fs::read(&test_files[j]).unwrap_or_default(), 4);
                if ba.iter().all(|&x| x == 0) || bb.iter().all(|&x| x == 0) { continue; }

                let label_a = test_files[i].file_name().unwrap().to_string_lossy();
                let label_b = test_files[j].file_name().unwrap().to_string_lossy();
                println!("  pair ({} ⊕ {})", shorten(&label_a, 24), shorten(&label_b, 24));

                let pa = popcount(&ba);
                let pb = popcount(&bb);
                let (err_a, _) = rustc_err_msg(&decode_ngram(&ba, &dict4, 4));
                let (err_b, _) = rustc_err_msg(&decode_ngram(&bb, &dict4, 4));
                println!("    A: pop={} err={}   B: pop={} err={}", pa, err_a, pb, err_b);

                let ops: &[(&str, fn(u64, u64) -> u64)] = &[
                    ("OR",   |a, b| a | b),
                    ("AND",  |a, b| a & b),
                    ("XOR",  |a, b| a ^ b),
                    ("NXOR", |a, b| !(a ^ b)),
                    ("NOR",  |a, b| !(a | b)),
                    ("A∖B",  |a, b| a & !b),
                    ("B∖A",  |a, b| !a & b),
                ];
                for (name, op) in ops {
                    let bc: Vec<u64> = ba.iter().zip(bb.iter()).map(|(&x, &y)| op(x, y)).collect();
                    let p = popcount(&bc);
                    let (e, msg) = rustc_err_msg(&decode_ngram(&bc, &dict4, 4));
                    println!("    {:<5} pop={:>5} err={:>4}  | {}",
                        name, p, e, shorten(&first_line(&msg).unwrap_or_default(), 50));
                }
            }
        }
    }

    // ━━━ Phase-C: 単一 bit XOR 補正の全数探索 (E217 plateau) ━━━
    println!("\n--- Phase-C: single-bit XOR exhaustive on E217 plateau (n=4) ---");
    let plateau_paths = vec![
        ("../experiment-217-unlimited-gd/results/snippet_seed00deadbeefc0ffee.rs", "DEADBEEF"),
        ("../experiment-217-unlimited-gd/results/snippet_seedcafebabe12345678.rs", "CAFEBABE"),
        ("../experiment-217-unlimited-gd/results/snippet_seeda5a5a5a5a5a5a5a5.rs", "A5A5A5A5"),
    ];
    for (path, label) in &plateau_paths {
        let s = match fs::read_to_string(path) { Ok(s) => s, Err(_) => continue };
        let bv = encode_ngram(s.as_bytes(), 4);
        let (cur_err, _) = rustc_err_msg(&decode_ngram(&bv, &dict4, 4));
        println!("  {label}: cur_err={cur_err} pop={}", popcount(&bv));
        if cur_err == 0 { println!("    already 0"); continue; }

        // 16 並列で V=65536 全数走査だと重い。サンプル 4096 個 (=1/16)。
        let sample = 4096;
        let mut best_err = cur_err;
        let mut best_bit: Option<usize> = None;
        let stride = V / sample;
        for k in 0..sample {
            let bit = k * stride;
            let mut b2 = bv.clone();
            toggle(&mut b2, bit);
            let (e, _) = rustc_err_msg(&decode_ngram(&b2, &dict4, 4));
            if e < best_err {
                best_err = e;
                best_bit = Some(bit);
                println!("    bit {bit} → err {e}");
                if e == 0 { break; }
            }
        }
        println!("  {label}: 1-bit XOR scan ({} samples): best_err={} bit={:?}",
            sample, best_err, best_bit);
    }

    println!("\n=== E219 END ===");
}

// ━━━ encode / decode (任意 n) ━━━
//
// hash: n=4 のときは E218 と一致 ((v>>16)^(v&0xFFFF)).
// 一般の n: u64 まで詰めて折り畳み。

fn ngram_hash(bytes: &[u8]) -> u16 {
    let mut acc: u64 = 0;
    for &b in bytes {
        acc = acc.wrapping_mul(0x100000001B3).wrapping_add(b as u64);
    }
    // 折り畳み: 64bit → 16bit
    let h = (acc & 0xFFFF) ^ ((acc >> 16) & 0xFFFF) ^ ((acc >> 32) & 0xFFFF) ^ ((acc >> 48) & 0xFFFF);
    h as u16
}

fn encode_ngram(bytes: &[u8], n: usize) -> Vec<u64> {
    let mut bv = vec![0u64; V_WORDS];
    if bytes.len() < n { return bv; }
    for w in bytes.windows(n) {
        let h = ngram_hash(w) as usize;
        bv[h / 64] |= 1u64 << (h % 64);
    }
    bv
}

fn decode_ngram(b: &[u64], dict: &HashMap<u16, Vec<u8>>, _n: usize) -> String {
    let bits = set_bits(b);
    let mut out: Vec<u8> = Vec::with_capacity(bits.len() * 4);
    for &bit in &bits {
        let h = bit as u16;
        if let Some(seq) = dict.get(&h) {
            out.extend_from_slice(seq);
        } else {
            // fallback: 2 bytes from bit index
            out.push(((bit >> 8) & 0xFF) as u8);
            out.push((bit & 0xFF) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn build_ngram_dict(files: &[PathBuf], n: usize) -> HashMap<u16, Vec<u8>> {
    let mut dict: HashMap<u16, Vec<u8>> = HashMap::new();
    for f in files.iter().take(40) {
        let bytes = match fs::read(f) { Ok(b) => b, Err(_) => continue };
        if bytes.len() < n { continue; }
        for w in bytes.windows(n) {
            let h = ngram_hash(w);
            dict.entry(h).or_insert_with(|| w.to_vec());
        }
    }
    dict
}

// ━━━ rustc ━━━
fn rustc_err_msg(src: &str) -> (u32, String) {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let nonce = unsafe { COUNTER += 1; COUNTER };
    let in_path = dir.join(format!("e219_in_{pid}_{nonce}.rs"));
    let out_path = dir.join(format!("e219_out_{pid}_{nonce}.rmeta"));
    {
        let mut f = match fs::File::create(&in_path) { Ok(f) => f, Err(_) => return (9999, String::new()) };
        let _ = f.write_all(src.as_bytes());
    }
    let result = Command::new("rustc")
        .arg("--edition").arg("2021").arg("--crate-type").arg("lib")
        .arg("--emit").arg("metadata").arg("--error-format").arg("short")
        .arg("-A").arg("warnings").arg("-o").arg(&out_path).arg(&in_path)
        .output();
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    match result {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stderr).into_owned();
            let n = s.lines().filter(|l| {
                if l.contains("aborting due to") { return false; }
                l.contains("error[E") || l.contains("error: ") || l.contains(": error:")
            }).count() as u32;
            (n, s)
        }
        Err(_) => (9999, String::new()),
    }
}
static mut COUNTER: u64 = 0;

// ━━━ utilities ━━━
fn popcount(b: &[u64]) -> u64 { b.iter().map(|x| x.count_ones() as u64).sum() }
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
fn toggle(b: &mut [u64], i: usize) { b[i / 64] ^= 1u64 << (i % 64); }
fn shorten(s: &str, n: usize) -> String {
    if s.len() <= n { s.to_string() } else { format!("{}…", &s[..n.saturating_sub(1)]) }
}
fn first_line(s: &str) -> Option<String> {
    s.lines().find(|l| !l.trim().is_empty()).map(|l| l.to_string())
}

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
fn collect_real_rust_files() -> Vec<PathBuf> {
    let root = match find_corpus_root() { Some(r) => r, None => return Vec::new() };
    let mut files: Vec<PathBuf> = Vec::new();
    for repo in REPOS { collect_rs(&root.join(repo), &mut files); }
    files.sort();
    files
}
fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => "n/a".to_string() }
}
