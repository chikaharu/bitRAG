// E225: compact sig sweep
//
// E224 (1024 bit/sig = 128 byte/char) を SIG_BITS ∈ {4..1024} で掃き、
// lossless (sig collision = 0) を維持する最小 sig サイズを測定する。
//
// 数学的事実: chain decode の lossless 条件は sig 単射性のみ。
//   L[i] = sig(c_i) ⊕ ROL¹(sig(c_{i+1})) ⊕ ROL²(sig(c_{i+2})) ⊕ ROL³(sig(c_{i+3}))
//   ⇒ sig(c_{i+3}) = ROR³(L[i] ⊕ sig(c_i) ⊕ ROL¹(sig(c_{i+1})) ⊕ ROL²(sig(c_{i+2})))
// 既知 c_i,c_{i+1},c_{i+2} から sig(c_{i+3}) が一意決定 → inv 一意なら c_{i+3} 確定。
// 4-gram bitmap が 4-gram tuple 間で衝突しても decode には影響しない。
//
// A0: 整数のみ (XOR / popcount / shift / mod / mul)。

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

type Sig = Vec<u64>;

#[derive(Clone, Copy, Debug)]
struct Cfg {
    sig_bits: usize,
    popcount: usize,
}
impl Cfg {
    fn sig_words(&self) -> usize { (self.sig_bits + 63) / 64 }
    // 物理メモリ上 (Vec<u64>) のバイト数 — over-count
    fn bytes_per_row_inmem(&self) -> usize { self.sig_words() * 8 }
    // 論理ビットを packed byte で表したサイズ — これが「真のコンパクトさ」
    // sig_bits=4 → 0.5 byte (= 4 ビットなので 0 byte+0.5 と表現) を回避するため ×100 で扱う
    fn x100_bytes_per_row(&self) -> u64 { (self.sig_bits as u64 * 100) / 8 }
}

// ── deterministic sparse sig (popcount = cfg.popcount, width = sig_bits) ──
fn make_sig(c: char, cfg: Cfg) -> Sig {
    let sw = cfg.sig_words();
    let mut s = vec![0u64; sw];
    let mut h: u64 = 0xcbf29ce484222325 ^ (c as u64);
    h = h.wrapping_mul(0x100000001b3);
    let target = cfg.popcount.min(cfg.sig_bits);
    let mut count = 0usize;
    let mut iter: u64 = 0;
    let mut tries: u64 = 0;
    let max_tries: u64 = (cfg.sig_bits as u64) * 64 + 1024;
    while count < target {
        iter = iter.wrapping_add(1);
        h ^= iter;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 32;
        let pos = (h as usize) % cfg.sig_bits;
        let w = pos >> 6;
        let bit = 1u64 << (pos & 63);
        if s[w] & bit == 0 {
            s[w] |= bit;
            count += 1;
        }
        tries += 1;
        if tries > max_tries { break; }
    }
    s
}

// ── 任意幅 SIG_BITS の循環左シフト (k bits) ──
// O(SIG_BITS) — 任意幅対応のため bit-by-bit 実装
fn rol(s: &Sig, k: usize, cfg: Cfg) -> Sig {
    let sb = cfg.sig_bits;
    let sw = cfg.sig_words();
    let k = k % sb;
    let mut out = vec![0u64; sw];
    for i in 0..sb {
        let src = (i + sb - k) % sb;
        if (s[src >> 6] >> (src & 63)) & 1 == 1 {
            out[i >> 6] |= 1u64 << (i & 63);
        }
    }
    out
}
fn ror(s: &Sig, k: usize, cfg: Cfg) -> Sig {
    rol(s, cfg.sig_bits - (k % cfg.sig_bits), cfg)
}
fn xor(a: &Sig, b: &Sig) -> Sig {
    a.iter().zip(b.iter()).map(|(x, y)| x ^ y).collect()
}

fn fourgram(c0: char, c1: char, c2: char, c3: char,
            cache: &HashMap<char, Sig>, cfg: Cfg) -> Option<Sig> {
    let s0 = cache.get(&c0)?.clone();
    let s1 = cache.get(&c1)?;
    let s2 = cache.get(&c2)?;
    let s3 = cache.get(&c3)?;
    let mut out = s0;
    out = xor(&out, &rol(s1, 1, cfg));
    out = xor(&out, &rol(s2, 2, cfg));
    out = xor(&out, &rol(s3, 3, cfg));
    Some(out)
}

fn encode(text: &str, cache: &HashMap<char, Sig>, cfg: Cfg) -> Result<Vec<Sig>, char> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 4 { return Ok(Vec::new()); }
    let mut out = Vec::with_capacity(chars.len() - 3);
    for i in 0..=chars.len() - 4 {
        match fourgram(chars[i], chars[i+1], chars[i+2], chars[i+3], cache, cfg) {
            Some(s) => out.push(s),
            None => {
                for &c in &chars[i..i+4] {
                    if !cache.contains_key(&c) { return Err(c); }
                }
                unreachable!()
            }
        }
    }
    Ok(out)
}

fn decode_chain(matrix: &[Sig], header: &[char],
                cache: &HashMap<char, Sig>, inv: &HashMap<Sig, char>, cfg: Cfg)
    -> Result<(String, usize), String>
{
    if matrix.is_empty() { return Ok((header.iter().collect(), 0)); }
    if header.len() < 3 { return Err(format!("header < 3 ({})", header.len())); }
    for &c in &header[..3] {
        if !cache.contains_key(&c) { return Err(format!("hdr char {:?} missing", c)); }
    }
    let mut out: Vec<char> = header.iter().take(3).copied().collect();
    let mut unknown = 0usize;
    for i in 0..matrix.len() {
        let s_ci  = cache.get(&out[i  ]).ok_or("chain ci".to_string())?.clone();
        let s_ci1 = cache.get(&out[i+1]).ok_or("chain ci1".to_string())?;
        let s_ci2 = cache.get(&out[i+2]).ok_or("chain ci2".to_string())?;
        let mut t = matrix[i].clone();
        t = xor(&t, &s_ci);
        t = xor(&t, &rol(s_ci1, 1, cfg));
        t = xor(&t, &rol(s_ci2, 2, cfg));
        let s3 = ror(&t, 3, cfg);
        let c3 = match inv.get(&s3) {
            Some(&c) => c,
            None => { unknown += 1; '\u{FFFD}' }
        };
        out.push(c3);
    }
    Ok((out.into_iter().collect(), unknown))
}

fn build_inverse(alphabet: &[char], cfg: Cfg)
    -> (HashMap<char, Sig>, HashMap<Sig, char>, usize)
{
    let mut cache: HashMap<char, Sig> = HashMap::with_capacity(alphabet.len());
    let mut inv: HashMap<Sig, char> = HashMap::with_capacity(alphabet.len());
    let mut collisions = 0usize;
    for &c in alphabet {
        let s = make_sig(c, cfg);
        cache.insert(c, s.clone());
        if let Some(_prev) = inv.insert(s, c) { collisions += 1; }
    }
    (cache, inv, collisions)
}

fn extract_alphabet(text: &str) -> Vec<char> {
    let mut seen: HashMap<char, ()> = HashMap::new();
    for c in text.chars() { seen.insert(c, ()); }
    let mut v: Vec<char> = seen.into_keys().collect();
    v.sort();
    v
}

fn load_corpus(dir: &str, max_bytes: usize) -> String {
    fn walk(d: &PathBuf, out: &mut Vec<PathBuf>) {
        if let Ok(it) = fs::read_dir(d) {
            for e in it.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if p.extension().map(|e| e == "rs").unwrap_or(false) { out.push(p); }
            }
        }
    }
    let mut entries: Vec<PathBuf> = Vec::new();
    walk(&PathBuf::from(dir), &mut entries);
    entries.sort();
    let mut s = String::new();
    for p in entries {
        if max_bytes > 0 && s.len() >= max_bytes { break; }
        if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
    }
    s
}

fn run_one(cfg: Cfg, text: &str, alphabet: &[char])
    -> (usize /*coll*/, usize /*mismatch*/, u128 /*enc_ms*/, u128 /*dec_ms*/, u64 /*bytes*/)
{
    let (cache, inv, coll) = build_inverse(alphabet, cfg);
    if coll > 0 { return (coll, 0, 0, 0, 0); }

    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 4 { return (0, 0, 0, 0, 0); }
    let header: Vec<char> = chars[..3].to_vec();

    let t0 = Instant::now();
    let mat = match encode(text, &cache, cfg) {
        Ok(m) => m,
        Err(_) => return (0, usize::MAX, 0, 0, 0),
    };
    let enc_ms = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let (dec, unk) = match decode_chain(&mat, &header, &cache, &inv, cfg) {
        Ok(t) => t,
        Err(_) => return (0, usize::MAX, enc_ms, 0, 0),
    };
    let dec_ms = t1.elapsed().as_millis();

    let dec_chars: Vec<char> = dec.chars().collect();
    let mismatch = chars.iter().zip(dec_chars.iter()).filter(|(a,b)| a != b).count()
        + (chars.len() as i64 - dec_chars.len() as i64).unsigned_abs() as usize
        + unk;

    let bytes = (mat.len() * cfg.sig_words() * 8) as u64;
    (0, mismatch, enc_ms, dec_ms, bytes)
}

fn main() {
    let dir = env::var("BITRAG_CORPUS_DIR").unwrap_or_else(|_|
        "/home/runner/workspace/artifacts/bitrag/corpus-rust-10k/dataset".into());
    let max_bytes: usize = env::var("BITRAG_CORPUS_MAX_BYTES")
        .ok().and_then(|s| s.parse().ok()).unwrap_or(2_000_000);

    println!("=== E225 START compact-sig sweep ===");
    println!("[corpus] dir={} max_bytes={}", dir, max_bytes);
    let text = load_corpus(&dir, max_bytes);
    let alphabet = extract_alphabet(&text);
    let chars_n = text.chars().count();
    println!("[corpus] chars={} alphabet={}", chars_n, alphabet.len());
    println!("[note ] lossless 条件 = sig collision == 0 (4-gram bitmap collision は無関係)");

    // (sig_bits, popcount). popcount は sig_bits/2 を基本に密度確保。
    let configs: Vec<Cfg> = vec![
        Cfg{ sig_bits:    4, popcount:  2 },
        Cfg{ sig_bits:    8, popcount:  4 },
        Cfg{ sig_bits:    8, popcount:  3 },
        Cfg{ sig_bits:   16, popcount:  4 },
        Cfg{ sig_bits:   16, popcount:  8 },
        Cfg{ sig_bits:   32, popcount:  8 },
        Cfg{ sig_bits:   32, popcount: 16 },
        Cfg{ sig_bits:   64, popcount: 16 },
        Cfg{ sig_bits:   64, popcount: 32 },
        Cfg{ sig_bits:  128, popcount: 16 },
        Cfg{ sig_bits:  128, popcount: 32 },
        Cfg{ sig_bits:  256, popcount: 32 },
        Cfg{ sig_bits:  512, popcount: 32 },
        Cfg{ sig_bits: 1024, popcount: 32 },
    ];

    println!("\n  sig_bits | popcnt | logical b/row | coll | mismatch | enc ms | dec ms | logical b/char | result");
    println!("  ---------+--------+---------------+------+----------+--------+--------+----------------+--------");
    for cfg in configs {
        let (coll, mis, enc, dec, _inmem_bytes) = run_one(cfg, &text, &alphabet);
        // 論理 byte/char = (N-3) × sig_bits / 8 / N ≈ sig_bits/8
        // ×100 fixed-point で sub-byte (例 sig_bits=4 → 0.5) を表示
        let logical_bpc_x100 = if chars_n == 0 { 0 } else {
            // matrix rows = chars_n - 3, each row = sig_bits bits
            ((chars_n.saturating_sub(3)) as u64 * cfg.sig_bits as u64 * 100)
                / (chars_n as u64 * 8)
        };
        let logical_bpr_x100 = cfg.x100_bytes_per_row();
        let result = if coll > 0 { format!("COLLISION ({}/{})", coll, alphabet.len()) }
                     else if mis == 0 { "PASS".to_string() }
                     else { format!("MISMATCH ({})", mis) };
        let mis_disp = if coll > 0 { 0 } else { mis };
        println!("  {:>8} | {:>6} |     {:>3}.{:>02}     | {:>4} | {:>8} | {:>6} | {:>6} |     {:>4}.{:>02}      | {}",
            cfg.sig_bits, cfg.popcount,
            logical_bpr_x100 / 100, logical_bpr_x100 % 100,
            coll, mis_disp, enc, dec,
            logical_bpc_x100 / 100, logical_bpc_x100 % 100, result);
    }
    println!("\n=== E225 END ===");
}
