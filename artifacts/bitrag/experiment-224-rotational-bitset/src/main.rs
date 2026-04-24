// E224: 環状 1-bit shift × 3 repeated 4-gram, 可逆 (lossless) chain decode
//
// ユーザ仕様 (2026-04-24):
//   n4 の 1024bit = 1 トークン = utf8 の 1 文字
//   1 トークン = n
//   ngramhist = M := 4gramhist
//   L = [4M] × N rows = N × 1024 (doc 表現)
//   4gram = 環状 1-bit shift 3 repeated
//
// 解釈:
//   - 各 char c に決定的な 1024-bit 署名 sig(c) を割り当て (popcount=32, FNV 由来)
//   - 4-gram 表現:  L[i] = sig(c_i) ⊕ ROL1(sig(c_{i+1})) ⊕ ROL2(sig(c_{i+2})) ⊕ ROL3(sig(c_{i+3}))
//     (1-bit 環状 shift を 3 回繰り返して 0/1/2/3 シフトの 4 版を作り XOR 重畳)
//   - doc 表現: L = N - 3 行 (オーバーラップ 4-gram), 各行 1024 bit, 合計 N×1024 相当
//   - chain decode: 先頭 3 文字 (header) を既知として与えれば、残り全文字を 1 行 1 char で
//     可逆復号 (XOR 線形性 + sig の単射性)
//
// 公理 A0: 整数のみ。

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

const SIG_BITS: usize = 1024;
const SIG_WORDS: usize = SIG_BITS / 64; // 16
const POPCOUNT: usize = 32;             // bits set in each sig
type Sig = [u64; SIG_WORDS];

// ── 1 char → 決定的 1024-bit sig (popcount=32) ─────────────────
fn sig_for(c: char) -> Sig {
    let mut s = [0u64; SIG_WORDS];
    let mut h: u64 = 0xcbf29ce484222325 ^ (c as u64);
    h = h.wrapping_mul(0x100000001b3);
    let mut count = 0;
    let mut iter: u64 = 0;
    while count < POPCOUNT {
        iter = iter.wrapping_add(1);
        h ^= iter;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 32;
        let pos = (h & 0x3ff) as usize; // 0..1024
        let w = pos >> 6;
        let bit = 1u64 << (pos & 63);
        if s[w] & bit == 0 {
            s[w] |= bit;
            count += 1;
        }
    }
    s
}

// ── 1024-bit 環状 left shift k (0 ≤ k < 1024) ─────────────────
fn rol(s: &Sig, k: u32) -> Sig {
    let k = (k as usize) % SIG_BITS;
    if k == 0 { return *s; }
    let ws = k / 64;
    let bs = k % 64;
    let mut out = [0u64; SIG_WORDS];
    for i in 0..SIG_WORDS {
        let lo = (i + SIG_WORDS - ws) % SIG_WORDS;
        if bs == 0 {
            out[i] = s[lo];
        } else {
            let hi = (lo + SIG_WORDS - 1) % SIG_WORDS;
            out[i] = (s[lo] << bs) | (s[hi] >> (64 - bs));
        }
    }
    out
}
fn ror(s: &Sig, k: u32) -> Sig {
    rol(s, (SIG_BITS as u32) - ((k as usize % SIG_BITS) as u32))
}
fn xor(a: &Sig, b: &Sig) -> Sig {
    let mut out = [0u64; SIG_WORDS];
    for i in 0..SIG_WORDS { out[i] = a[i] ^ b[i]; }
    out
}
fn pop(s: &Sig) -> u32 {
    s.iter().map(|w| w.count_ones()).sum()
}

// ── 4-gram bitmap = sig(c0) ⊕ ROL1(sig(c1)) ⊕ ROL2(sig(c2)) ⊕ ROL3(sig(c3)) ──
// 戻り値 None = 引数 char が cache (= alphabet) に未登録
fn fourgram_with_cache(c0: char, c1: char, c2: char, c3: char,
                       cache: &HashMap<char, Sig>) -> Option<Sig> {
    let s0 = *cache.get(&c0)?;
    let s1 = *cache.get(&c1)?;
    let s2 = *cache.get(&c2)?;
    let s3 = *cache.get(&c3)?;
    let mut out = s0;
    out = xor(&out, &rol(&s1, 1));
    out = xor(&out, &rol(&s2, 2));
    out = xor(&out, &rol(&s3, 3));
    Some(out)
}

fn encode(text: &str, cache: &HashMap<char, Sig>) -> Result<Vec<Sig>, char> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 4 { return Ok(Vec::new()); }
    let mut out = Vec::with_capacity(chars.len() - 3);
    for i in 0..=chars.len() - 4 {
        let g = fourgram_with_cache(chars[i], chars[i + 1], chars[i + 2], chars[i + 3], cache);
        match g {
            Some(s) => out.push(s),
            None => {
                // alphabet に無い char を最初に検出した位置で返す
                for &c in &chars[i..i + 4] {
                    if !cache.contains_key(&c) { return Err(c); }
                }
                unreachable!()
            }
        }
    }
    Ok(out)
}

// chain decode: header (= 先頭 3 char) を既知として渡す。
// L[i] = sig(c_i) ⊕ ROL1(sig(c_{i+1})) ⊕ ROL2(sig(c_{i+2})) ⊕ ROL3(sig(c_{i+3}))
//   ⇒  ROL3(sig(c_{i+3})) = L[i] ⊕ sig(c_i) ⊕ ROL1(sig(c_{i+1})) ⊕ ROL2(sig(c_{i+2}))
//   ⇒  sig(c_{i+3}) = ROR3(...)
//   ⇒  c_{i+3}      = inv[ sig(c_{i+3}) ]
#[derive(Debug)]
enum DecodeErr {
    HeaderTooShort(usize),       // header.len() < 3
    HeaderCharMissing(char),     // header の char が cache 未登録
    ChainCharMissing(char),      // 復号過程で導いた char が cache 未登録 (内部不整合)
}

fn decode_chain(matrix: &[Sig], header: &[char],
                cache: &HashMap<char, Sig>, inv: &HashMap<Sig, char>)
    -> Result<(String, usize), DecodeErr>
{
    if matrix.is_empty() {
        return Ok((header.iter().collect(), 0));
    }
    if header.len() < 3 {
        return Err(DecodeErr::HeaderTooShort(header.len()));
    }
    for &c in &header[..3] {
        if !cache.contains_key(&c) { return Err(DecodeErr::HeaderCharMissing(c)); }
    }
    let mut out: Vec<char> = header.iter().take(3).copied().collect();
    let mut unknown = 0usize;

    for i in 0..matrix.len() {
        let ci  = out[i];
        let ci1 = out[i + 1];
        let ci2 = out[i + 2];
        let s_ci  = *cache.get(&ci ).ok_or(DecodeErr::ChainCharMissing(ci ))?;
        let s_ci1 = *cache.get(&ci1).ok_or(DecodeErr::ChainCharMissing(ci1))?;
        let s_ci2 = *cache.get(&ci2).ok_or(DecodeErr::ChainCharMissing(ci2))?;
        let mut t = matrix[i];
        t = xor(&t, &s_ci);
        t = xor(&t, &rol(&s_ci1, 1));
        t = xor(&t, &rol(&s_ci2, 2));
        let s3 = ror(&t, 3);
        let c3 = match inv.get(&s3) {
            Some(&c) => c,
            None => { unknown += 1; '\u{FFFD}' }
        };
        out.push(c3);
    }
    Ok((out.into_iter().collect(), unknown))
}

// build_inverse は (cache, inv, collisions, collided_pairs) を返す。
// collisions > 0 なら呼び出し側で strict-fail することを推奨。
fn build_inverse(alphabet: &[char])
    -> (HashMap<char, Sig>, HashMap<Sig, char>, usize, Vec<(char, char)>)
{
    let mut cache: HashMap<char, Sig> = HashMap::with_capacity(alphabet.len());
    let mut inv: HashMap<Sig, char> = HashMap::with_capacity(alphabet.len());
    let mut collisions = 0usize;
    let mut collided: Vec<(char, char)> = Vec::new();
    for &c in alphabet {
        let s = sig_for(c);
        cache.insert(c, s);
        if let Some(prev) = inv.insert(s, c) {
            collisions += 1;
            if collided.len() < 16 { collided.push((prev, c)); }
        }
    }
    (cache, inv, collisions, collided)
}

fn extract_alphabet_from_corpus(text: &str) -> Vec<char> {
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

fn main() {
    println!("=== E224 START rotational-bitset (1024-bit, ROL/XOR 4-gram, chain decode) ===");
    println!("[config] SIG_BITS={}, SIG_WORDS={}, POPCOUNT={}", SIG_BITS, SIG_WORDS, POPCOUNT);

    // --- Step 1: 小サンプルで lossless 性確認 -------------------------------
    let sample = "fn main() { println!(\"Hello, world!\"); }\n";
    let alpha_sample: Vec<char> = extract_alphabet_from_corpus(sample);
    let (cache_s, inv_s, coll_s, collided_s) = build_inverse(&alpha_sample);
    println!("\n[smoke] alphabet={} chars (from sample), sig collisions={}",
             alpha_sample.len(), coll_s);
    if coll_s > 0 {
        eprintln!("FATAL[smoke]: sig collisions detected: {:?}", collided_s);
        std::process::exit(2);
    }
    let m_s = encode(sample, &cache_s).expect("smoke encode: alphabet covers sample");
    let chars_s: Vec<char> = sample.chars().collect();
    let header_s: Vec<char> = chars_s[..3].to_vec();
    let (dec_s, unk_s) = decode_chain(&m_s, &header_s, &cache_s, &inv_s)
        .expect("smoke decode: header valid");
    let popavg: u32 = m_s.iter().map(|s| pop(s)).sum::<u32>() / m_s.len().max(1) as u32;
    println!("[smoke] original  ({:>3} chars): {:?}", chars_s.len(), sample);
    println!("[smoke] decoded   ({:>3} chars): {:?}", dec_s.chars().count(), dec_s);
    println!("[smoke] lossless? {}    matrix rows={} ({} bytes), avg popcount/row={}",
             sample == dec_s, m_s.len(), m_s.len() * SIG_WORDS * 8, popavg);
    println!("[smoke] unknown-recovered chars: {}", unk_s);

    // --- Step 2: corpus サンプルで lossless 性 + サイズ計測 ----------------
    let dir = env::var("BITRAG_CORPUS_DIR").unwrap_or_else(|_|
        "/home/runner/workspace/artifacts/bitrag/corpus-rust-10k/dataset".into());
    let max_bytes: usize = env::var("BITRAG_CORPUS_MAX_BYTES")
        .ok().and_then(|s| s.parse().ok()).unwrap_or(2_000_000);
    let ndoc: usize = env::var("BITRAG_NDOC")
        .ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    let out_dir = env::var("BITRAG_DECODE_OUT_DIR").ok();

    println!("\n[corpus] dir={} max_bytes={} ndoc={}", dir, max_bytes, ndoc);
    let text = load_corpus(&dir, max_bytes);
    let chars: Vec<char> = text.chars().collect();
    println!("[corpus] chars={} bytes={}", chars.len(), text.len());

    let alphabet = extract_alphabet_from_corpus(&text);
    let (cache, inv, coll, collided) = build_inverse(&alphabet);
    println!("[corpus] alphabet={} chars, sig collisions={}", alphabet.len(), coll);
    if coll > 0 {
        eprintln!("FATAL[corpus]: sig 衝突 → lossless 不成立。POPCOUNT を増やすか seed 変更要。");
        eprintln!("  collided pairs (first 16): {:?}", collided);
        std::process::exit(3);
    }

    let n = chars.len();
    if n < 4 { println!("[corpus] too short, exit"); return; }
    let seg_w = n / ndoc;

    println!("\n  doc | orig_len | mat_rows | enc_ms | dec_ms | mismatch | unknown | bytes/char | PASS?");
    println!("  ----+----------+----------+--------+--------+----------+---------+------------+------");
    let mut total_pass = 0;
    for i in 0..ndoc {
        let s = i * seg_w;
        let e = if i == ndoc - 1 { n } else { (i + 1) * seg_w };
        let seg: String = chars[s..e].iter().collect();

        let t0 = Instant::now();
        let mat = match encode(&seg, &cache) {
            Ok(m) => m,
            Err(c) => { eprintln!("encode err doc{}: missing-char {:?}", i, c); continue; }
        };
        let enc_ms = t0.elapsed().as_millis();

        let header: Vec<char> = chars[s..s + 3].to_vec();
        let t1 = Instant::now();
        let (dec, unk) = match decode_chain(&mat, &header, &cache, &inv) {
            Ok(t) => t,
            Err(e) => { eprintln!("decode err doc{}: {:?}", i, e); continue; }
        };
        let dec_ms = t1.elapsed().as_millis();

        let dec_chars: Vec<char> = dec.chars().collect();
        let orig_chars: Vec<char> = seg.chars().collect();
        let mismatch = orig_chars.iter().zip(dec_chars.iter())
            .filter(|(a, b)| a != b).count()
            + (orig_chars.len() as i64 - dec_chars.len() as i64).unsigned_abs() as usize;
        let pass = mismatch == 0 && unk == 0;
        if pass { total_pass += 1; }

        let bytes_per_char_x100 = if orig_chars.is_empty() { 0 }
            else { (mat.len() as u64 * SIG_WORDS as u64 * 8 * 100) / orig_chars.len() as u64 };

        println!("  {:>3} | {:>8} | {:>8} | {:>6} | {:>6} | {:>8} | {:>7} | {:>4}.{:>02}     | {}",
            i, orig_chars.len(), mat.len(), enc_ms, dec_ms, mismatch, unk,
            bytes_per_char_x100 / 100, bytes_per_char_x100 % 100,
            if pass { "PASS" } else { "FAIL" });

        if let Some(ref od) = out_dir {
            let _ = fs::create_dir_all(od);
            let path = format!("{}/rust_doc{:03}.rs", od, i);
            let _ = fs::write(&path, &dec);
        }
    }
    println!("\n  --- summary --- pass: {}/{} ---", total_pass, ndoc);
    println!("\n=== E224 END ===");
}
