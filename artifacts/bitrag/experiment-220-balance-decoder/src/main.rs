// E220: 決定論的バランス修復デコーダ
//
// 目的: 「条件付エントロピー 0」の精神で、bitvec のみから決定論的に
//       err=0 を達成できるか検証する。
//
// 仮説検証:
//   H1: err=1 は本当に単一の delimiter 不一致だけ
//        → balance-fix だけで err=0 になる
//   H2: err=1 は rustc の fail-fast で 1 個に見えているが、
//        実際には UTF-8 エラー等が下に隠れている
//        → balance-fix で err が増える / 別種エラーへ
//
// 段階的修復 (decode pipeline):
//   stage-0: raw decode (現状)
//   stage-1: + balance fix (stack-based: 余分な closer を削除、未閉 opener に closer 追加)
//   stage-2: + non-ASCII byte 除去 (UTF-8 ノイズ排除)
//   stage-3: + fn-wrap (`fn _w(){ ...output... }` で全体包む)
//   stage-4: + 行コメント挿入 (各非空白行を `//` でコメントアウト → 空ファイル相当)
//
// stage 4 は trivial に err=0 になるが、情報量 0 (= H(Y|X)=0 を証明する自明解)。
// 真に問いたいのは: stage-1 だけで err=0 になるか?

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::io::Write;

const V: usize = 65536;
const V_WORDS: usize = V / 64;

const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];
const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];

fn main() {
    println!("=== E220 START balance-decoder ===");
    println!("[rustc] {}", rustc_version());

    let real_files = collect_real_rust_files();
    println!("[corpus] real files = {}", real_files.len());
    let dict = build_dict4(&real_files);
    println!("[corpus] dict = {} entries", dict.len());

    // テストケース: E217 plateau 3 + 実 Rust 4 ファイル
    let plateau_paths = vec![
        ("DEAD_plateau", "../experiment-217-unlimited-gd/results/snippet_seed00deadbeefc0ffee.rs"),
        ("CAFE_plateau", "../experiment-217-unlimited-gd/results/snippet_seedcafebabe12345678.rs"),
        ("A5A5_plateau", "../experiment-217-unlimited-gd/results/snippet_seeda5a5a5a5a5a5a5a5.rs"),
    ];

    let mut cases: Vec<(String, Vec<u64>)> = Vec::new();
    for (label, path) in &plateau_paths {
        match fs::read_to_string(path) {
            Ok(s) => cases.push((label.to_string(), encode4(s.as_bytes()))),
            Err(_) => println!("  skip plateau {}: not found", label),
        }
    }
    for path in real_files.iter().take(8) {
        let bytes = match fs::read(path) { Ok(b) => b, Err(_) => continue };
        if bytes.len() < 200 || bytes.len() > 8000 { continue; }
        let label = format!("real_{}", path.file_name().unwrap().to_string_lossy());
        cases.push((label, encode4(&bytes)));
        if cases.len() >= 11 { break; }
    }

    println!("\n[cases] {}", cases.len());
    println!("\n  {:<32} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}",
        "case", "stg-0", "stg-1", "stg-2", "stg-3", "stg-4", "pop");
    println!("  {}", "─".repeat(78));

    let mut totals = [0u64; 5];
    let mut zeroes = [0u32; 5];
    for (label, bv) in &cases {
        let pop = popcount(bv);
        let stage_texts = [
            decode_stage0(bv, &dict),
            decode_stage1(bv, &dict),
            decode_stage2(bv, &dict),
            decode_stage3(bv, &dict),
            decode_stage4(bv, &dict),
        ];
        let mut errs = [0u32; 5];
        for s in 0..5 {
            errs[s] = rustc_err(&stage_texts[s]);
            totals[s] += errs[s] as u64;
            if errs[s] == 0 { zeroes[s] += 1; }
        }
        println!("  {:<32} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}",
            shorten(label, 32), errs[0], errs[1], errs[2], errs[3], errs[4], pop);
    }

    println!("  {}", "─".repeat(78));
    let n = cases.len() as u64;
    if n > 0 {
        println!("  {:<32} {:>6} {:>6} {:>6} {:>6} {:>6}",
            "avg err", totals[0]/n, totals[1]/n, totals[2]/n, totals[3]/n, totals[4]/n);
        println!("  {:<32} {:>6} {:>6} {:>6} {:>6} {:>6}",
            "zero count", zeroes[0], zeroes[1], zeroes[2], zeroes[3], zeroes[4]);
    }

    // 詳細: 1 ケースの stage 1〜3 の rustc 完全出力 (最初の plateau)
    if let Some((label, bv)) = cases.first() {
        println!("\n--- detail: {} stage-by-stage ---", label);
        for stage in 0..=3 {
            let text = match stage {
                0 => decode_stage0(bv, &dict),
                1 => decode_stage1(bv, &dict),
                2 => decode_stage2(bv, &dict),
                3 => decode_stage3(bv, &dict),
                _ => unreachable!(),
            };
            let (e, msg) = rustc_err_msg(&text);
            println!("  stage-{}: bytes={} err={}", stage, text.len(), e);
            for (i, line) in msg.lines().take(5).enumerate() {
                let cleaned = line.replace("/tmp/e220_", "tmp/").chars().take(120).collect::<String>();
                println!("    [{}] {}", i, cleaned);
            }
        }
    }

    // 比較: 「上から」決定論的修復で実 Rust ファイルがどれだけ修復されるか
    println!("\n--- top-down on real files: stage-1 vs stage-3 ---");
    for path in real_files.iter().take(5) {
        let bytes = match fs::read(path) { Ok(b) => b, Err(_) => continue };
        if bytes.len() < 200 { continue; }
        let bv = encode4(&bytes);
        let s1 = decode_stage1(&bv, &dict);
        let s3 = decode_stage3(&bv, &dict);
        let e1 = rustc_err(&s1);
        let e3 = rustc_err(&s3);
        let label = path.file_name().unwrap().to_string_lossy();
        println!("  {:<32} stage-1 err={} stage-3 err={}", shorten(&label, 32), e1, e3);
    }

    println!("\n=== E220 END ===");
}

// ━━━ encode (n=4) ━━━
fn encode4(bytes: &[u8]) -> Vec<u64> {
    let mut bv = vec![0u64; V_WORDS];
    if bytes.len() < 4 { return bv; }
    for w in bytes.windows(4) {
        let v = ((w[0] as u32)<<24)|((w[1] as u32)<<16)|((w[2] as u32)<<8)|(w[3] as u32);
        let h = ((v >> 16) ^ (v & 0xFFFF)) as u16;
        let i = h as usize;
        bv[i / 64] |= 1u64 << (i % 64);
    }
    bv
}

// ━━━ decode pipeline ━━━

fn decode_stage0(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let bits = set_bits(b);
    let mut out: Vec<u8> = Vec::with_capacity(bits.len() * 4);
    for &bit in &bits {
        let h = bit as u16;
        if let Some(seq) = dict.get(&h) {
            out.extend_from_slice(seq);
        } else {
            out.push(((bit >> 8) & 0xFF) as u8);
            out.push((bit & 0xFF) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_stage1(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    balance_fix(&decode_stage0(b, dict))
}

fn decode_stage2(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let s = decode_stage0(b, dict);
    let cleaned = strip_non_ascii(&s);
    balance_fix(&cleaned)
}

fn decode_stage3(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let s = decode_stage0(b, dict);
    let cleaned = strip_non_ascii(&s);
    let fixed = balance_fix(&cleaned);
    format!("fn _w() {{\n{}\n}}\n", fixed)
}

fn decode_stage4(b: &[u64], dict: &HashMap<u16, [u8; 4]>) -> String {
    let s = decode_stage0(b, dict);
    let cleaned = strip_non_ascii(&s);
    // 各行を `//` でコメントアウト
    let commented: String = cleaned.lines()
        .map(|l| format!("// {}", l))
        .collect::<Vec<_>>()
        .join("\n");
    format!("// auto-commented\n{}\n", commented)
}

// stack-based balance fix:
//   1. UTF-8 文字列を walk
//   2. open delim を stack に push, close delim で対応する open があれば pop
//   3. 対応する open がない close は出力から除外
//   4. 全 walk 後、stack に残った open 用の close を末尾に付与
//
// 文字列リテラル/コメント内のカッコは無視 (簡易版: " で toggle)
fn balance_fix(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 16);
    let mut stack: Vec<u8> = Vec::new();
    let mut in_str = false;
    let mut in_char = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !in_str && !in_char {
            match c {
                b'(' | b'{' | b'[' => { stack.push(c); out.push(c); }
                b')' => {
                    if matches!(stack.last(), Some(b'(')) { stack.pop(); out.push(c); }
                    // else: drop
                }
                b'}' => {
                    if matches!(stack.last(), Some(b'{')) { stack.pop(); out.push(c); }
                }
                b']' => {
                    if matches!(stack.last(), Some(b'[')) { stack.pop(); out.push(c); }
                }
                b'"' => { in_str = true; out.push(c); }
                b'\'' => { in_char = true; out.push(c); }
                _ => out.push(c),
            }
        } else if in_str {
            out.push(c);
            if c == b'\\' && i + 1 < bytes.len() {
                i += 1; out.push(bytes[i]);
            } else if c == b'"' { in_str = false; }
        } else if in_char {
            out.push(c);
            if c == b'\\' && i + 1 < bytes.len() {
                i += 1; out.push(bytes[i]);
            } else if c == b'\'' { in_char = false; }
        }
        i += 1;
    }
    // 未閉 opener を閉じる
    while let Some(o) = stack.pop() {
        let close = match o { b'(' => b')', b'{' => b'}', b'[' => b']', _ => continue };
        out.push(close);
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn strip_non_ascii(s: &str) -> String {
    s.chars().filter(|&c| c.is_ascii() || c == '\n' || c == '\t').collect()
}

// ━━━ rustc ━━━
fn rustc_err(src: &str) -> u32 { rustc_err_msg(src).0 }
fn rustc_err_msg(src: &str) -> (u32, String) {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let nonce = unsafe { COUNTER += 1; COUNTER };
    let in_path = dir.join(format!("e220_in_{pid}_{nonce}.rs"));
    let out_path = dir.join(format!("e220_out_{pid}_{nonce}.rmeta"));
    {
        let mut f = match fs::File::create(&in_path) { Ok(f) => f, Err(_) => return (9999, String::new()) };
        let _ = f.write_all(src.as_bytes());
    }
    let r = Command::new("rustc")
        .arg("--edition").arg("2021").arg("--crate-type").arg("lib")
        .arg("--emit").arg("metadata").arg("--error-format").arg("short")
        .arg("-A").arg("warnings").arg("-o").arg(&out_path).arg(&in_path)
        .output();
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    match r {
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
fn shorten(s: &str, n: usize) -> String {
    if s.len() <= n { s.to_string() } else { format!("{}…", &s[..n.saturating_sub(1)]) }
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
fn build_dict4(files: &[PathBuf]) -> HashMap<u16, [u8; 4]> {
    let mut d: HashMap<u16, [u8; 4]> = HashMap::new();
    for f in files.iter().take(40) {
        let bytes = match fs::read(f) { Ok(b) => b, Err(_) => continue };
        for w in bytes.windows(4) {
            let v = ((w[0] as u32)<<24)|((w[1] as u32)<<16)|((w[2] as u32)<<8)|(w[3] as u32);
            let h = ((v >> 16) ^ (v & 0xFFFF)) as u16;
            d.entry(h).or_insert([w[0], w[1], w[2], w[3]]);
        }
    }
    d
}
fn rustc_version() -> String {
    let out = Command::new("rustc").arg("--version").output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => "n/a".to_string() }
}
