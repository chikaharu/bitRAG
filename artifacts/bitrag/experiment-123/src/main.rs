use std::fs;
use std::path::PathBuf;

const NGRAM: usize = 4;
const NGRAM_SWEEP: &[usize] = &[2, 4, 8, 16];
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeafKind {
    Brace,
    Paren,
    Bracket,
    Stmt,
}
impl LeafKind {
    fn idx(self) -> usize {
        match self {
            LeafKind::Brace => 0,
            LeafKind::Paren => 1,
            LeafKind::Bracket => 2,
            LeafKind::Stmt => 3,
        }
    }
    fn label(self) -> &'static str {
        match self {
            LeafKind::Brace => "Brace",
            LeafKind::Paren => "Paren",
            LeafKind::Bracket => "Bracket",
            LeafKind::Stmt => "Stmt",
        }
    }
}

#[derive(Clone)]
struct Leaf {
    kind: LeafKind,
    depth: u8,
    parent_path: Vec<u8>, // sequence of LeafKind idx of ancestors (innermost last)
    content: Vec<u8>,     // with nested-leaf occurrences blanked to 0x00
    fp: [u64; 16],        // 1024 bit fingerprint, 4 bands x 256 bit
    file_id: usize,
    inner_lo: usize,      // byte offset (in source) of content start (after open bracket)
    inner_hi: usize,      // byte offset (in source) of content end (before close bracket / or ;)
}

// ---- byte-level scanning that respects strings/comments ----
struct Scanner<'a> {
    src: &'a [u8],
    in_lc: bool,
    in_bc: bool,
    in_str: bool,
    in_chr: bool,
    esc: bool,
}
impl<'a> Scanner<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self { src, in_lc: false, in_bc: false, in_str: false, in_chr: false, esc: false }
    }
    /// Returns Vec<bool>: true if byte is "code" (not inside comment/string/char literal)
    fn code_mask(&mut self) -> Vec<bool> {
        let mut out = vec![false; self.src.len()];
        let mut i = 0;
        while i < self.src.len() {
            let c = self.src[i];
            if self.in_lc {
                if c == b'\n' { self.in_lc = false; }
                i += 1; continue;
            }
            if self.in_bc {
                if c == b'*' && i + 1 < self.src.len() && self.src[i+1] == b'/' {
                    self.in_bc = false; i += 2; continue;
                }
                i += 1; continue;
            }
            if self.in_str {
                if self.esc { self.esc = false; i += 1; continue; }
                if c == b'\\' { self.esc = true; i += 1; continue; }
                if c == b'"' { self.in_str = false; }
                i += 1; continue;
            }
            if self.in_chr {
                if self.esc { self.esc = false; i += 1; continue; }
                if c == b'\\' { self.esc = true; i += 1; continue; }
                if c == b'\'' { self.in_chr = false; }
                i += 1; continue;
            }
            // not inside any
            if c == b'/' && i + 1 < self.src.len() {
                if self.src[i+1] == b'/' { self.in_lc = true; i += 2; continue; }
                if self.src[i+1] == b'*' { self.in_bc = true; i += 2; continue; }
            }
            if c == b'"' { self.in_str = true; i += 1; continue; }
            if c == b'\'' {
                // could be lifetime: 'a, 'static — heuristic: if followed by alpha+ then no closing '
                // We treat as char only if pattern looks like '\x' or 'x'
                let is_char = (i + 2 < self.src.len() && self.src[i+2] == b'\'')
                    || (i + 3 < self.src.len() && self.src[i+1] == b'\\' && self.src[i+3] == b'\'')
                    || (i + 5 < self.src.len() && self.src[i+1] == b'\\' && self.src[i+2] == b'x');
                if is_char { self.in_chr = true; i += 1; continue; }
                // else: lifetime, leave as code
                out[i] = true; i += 1; continue;
            }
            out[i] = true;
            i += 1;
        }
        out
    }
}

// ---- leaf extraction ----
fn extract_leaves(src: &[u8], file_id: usize) -> Vec<Leaf> {
    let mask = Scanner::new(src).code_mask();
    let mut out = Vec::new();
    // 1) bracket leaves: ( ) [ ] { }
    extract_bracket_leaves(src, &mask, file_id, &mut out);
    // 2) stmt leaves
    extract_stmt_leaves(src, &mask, file_id, &mut out);
    // compute fingerprints and blank nested
    finalize_fingerprints(&mut out);
    out
}

fn extract_bracket_leaves(src: &[u8], mask: &[bool], file_id: usize, out: &mut Vec<Leaf>) {
    let n = src.len();
    // find all matched bracket pairs with their depths and parents
    let mut stack: Vec<(u8, usize, Vec<u8>)> = Vec::new(); // (kind_idx, open_pos, parent_path)
    // also track: for each open at index k in stack, a list of children kinds inside
    let mut child_count: Vec<u32> = Vec::new();

    let mut i = 0;
    while i < n {
        if !mask[i] { i += 1; continue; }
        let c = src[i];
        let kind = match c {
            b'{' => Some(LeafKind::Brace),
            b'(' => Some(LeafKind::Paren),
            b'[' => Some(LeafKind::Bracket),
            _ => None,
        };
        if let Some(k) = kind {
            let parent_path: Vec<u8> = stack.iter().map(|s| s.0).collect();
            stack.push((k.idx() as u8, i, parent_path));
            child_count.push(0);
            i += 1; continue;
        }
        let close_kind = match c {
            b'}' => Some(LeafKind::Brace),
            b')' => Some(LeafKind::Paren),
            b']' => Some(LeafKind::Bracket),
            _ => None,
        };
        if let Some(ck) = close_kind {
            if let Some(top) = stack.last() {
                if top.0 == ck.idx() as u8 {
                    let (kidx, open_pos, parent_path) = stack.pop().unwrap();
                    let nchild = child_count.pop().unwrap();
                    if let Some(c2) = child_count.last_mut() { *c2 += 1; }
                    if nchild == 0 {
                        // it's a leaf (no nested bracket of any kind inside)
                        let content = src[open_pos+1..i].to_vec();
                        if !content.iter().all(|b| b.is_ascii_whitespace()) {
                            let kind = match kidx {
                                0 => LeafKind::Brace,
                                1 => LeafKind::Paren,
                                2 => LeafKind::Bracket,
                                _ => LeafKind::Bracket,
                            };
                            out.push(Leaf {
                                kind,
                                depth: parent_path.len() as u8,
                                parent_path,
                                content,
                                fp: [0u64; 16],
                                file_id,
                                inner_lo: open_pos + 1,
                                inner_hi: i,
                            });
                        }
                    }
                }
                // unmatched close: ignore
            }
            i += 1; continue;
        }
        i += 1;
    }
}

fn extract_stmt_leaves(src: &[u8], mask: &[bool], file_id: usize, out: &mut Vec<Leaf>) {
    // Stmt leaf: a slice ending with ';' such that the slice starts after the last
    // ';' or '{' or '}' (statement boundary), contains no '{' '(' '[' (case B),
    // and is non-trivial. depth = current brace depth at the ';'.
    let n = src.len();
    let mut depth_brace: u32 = 0;
    let mut start: usize = 0;
    let mut path: Vec<u8> = Vec::new();
    let mut has_paren = false;
    let mut has_bracket = false;
    for i in 0..n {
        if !mask[i] {
            // still track '{' '}' inside? no — comments/strings already filtered
            continue;
        }
        let c = src[i];
        match c {
            b'{' => {
                depth_brace += 1;
                path.push(LeafKind::Brace.idx() as u8);
                start = i + 1; has_paren = false; has_bracket = false;
            }
            b'}' => {
                if depth_brace > 0 { depth_brace -= 1; path.pop(); }
                start = i + 1; has_paren = false; has_bracket = false;
            }
            b'(' => { has_paren = true; }
            b'[' => { has_bracket = true; }
            b';' => {
                // Stmt candidate from start..=i
                // case B: must not contain '{'  → since we reset start at every '{' '}', ok
                if !has_paren && !has_bracket {
                    let raw = &src[start..i+1];
                    // require non-trivial: contains alpha
                    if raw.iter().any(|b| b.is_ascii_alphabetic()) {
                        let trimmed = trim(raw);
                        if !trimmed.is_empty() {
                            out.push(Leaf {
                                kind: LeafKind::Stmt,
                                depth: depth_brace as u8,
                                parent_path: path.clone(),
                                content: trimmed.to_vec(),
                                fp: [0u64; 16],
                                file_id,
                                inner_lo: start,
                                inner_hi: i + 1, // include ;
                            });
                        }
                    }
                }
                start = i + 1; has_paren = false; has_bracket = false;
            }
            _ => {}
        }
    }
}

fn trim(s: &[u8]) -> &[u8] {
    let mut a = 0; let mut b = s.len();
    while a < b && s[a].is_ascii_whitespace() { a += 1; }
    while b > a && s[b-1].is_ascii_whitespace() { b -= 1; }
    &s[a..b]
}

// ---- fingerprint construction ----
fn finalize_fingerprints(leaves: &mut [Leaf]) {
    for l in leaves.iter_mut() {
        l.fp = compute_fp(l, NGRAM);
    }
}

fn recompute_band0(leaves: &mut [Leaf], ngram: usize) {
    for l in leaves.iter_mut() {
        let mut words = [0u64; 4];
        bloom_into_n(&l.content, &mut words, ngram);
        for k in 0..4 { l.fp[k] = words[k]; }
    }
}

fn compute_fp(l: &Leaf, ngram: usize) -> [u64; 16] {
    let mut fp = [0u64; 16];
    // band 0: bits [0..256)  → words 0..4   content bloom NGRAM
    bloom_into_n(&l.content, &mut fp[0..4], ngram);
    // band 1: bits [256..512) → words 4..8   child fingerprint XOR
    //   Children are blanked in content for case A2; here we mark by counting 0x00 runs
    //   and rotating-xoring each child position into band1.
    {
        let mut acc = [0u64; 4];
        let mut child_idx: u64 = 0;
        let mut i = 0;
        while i < l.content.len() {
            if l.content[i] == 0 {
                // run of 0x00 = one child placeholder
                let start = i;
                while i < l.content.len() && l.content[i] == 0 { i += 1; }
                let runlen = (i - start) as u64;
                let h = mix64(child_idx.wrapping_mul(0x9e3779b97f4a7c15) ^ runlen);
                let r = (h & 255) as u32;
                let b = ((h >> 8) & 255) as u32;
                let word = (b / 64) as usize;
                let bit = (b % 64) as u64;
                acc[word % 4] ^= 1u64 << bit;
                acc[(word + 1) % 4] ^= ((h >> 16) & 0xFFFF_FFFF_FFFF_FFFF).rotate_left(r % 64);
                child_idx += 1;
            } else {
                i += 1;
            }
        }
        for k in 0..4 { fp[4 + k] = acc[k]; }
    }
    // band 2: bits [512..768) → words 8..12  parent path bloom (cyclic shift hash)
    {
        let mut h: u64 = FNV_OFFSET;
        let mut acc = [0u64; 4];
        for &k in &l.parent_path {
            h = h.rotate_left(7) ^ ((k as u64).wrapping_mul(FNV_PRIME));
            let b = (h & 255) as u32;
            let w = (b / 64) as usize;
            let bit = (b % 64) as u64;
            acc[w] |= 1u64 << bit;
        }
        // also fold own kind
        let h2 = h.rotate_left(7) ^ ((l.kind.idx() as u64).wrapping_mul(FNV_PRIME));
        let b = (h2 & 255) as u32;
        let w = (b / 64) as usize;
        acc[w] |= 1u64 << ((b % 64) as u64);
        for k in 0..4 { fp[8 + k] = acc[k]; }
    }
    // band 3: bits [768..1024) → words 12..16  operator + structural mask + depth bits
    {
        let mut acc = [0u64; 4];
        // operator mask in low word
        const OPS: &[&[u8]] = &[
            b"+", b"-", b"*", b"/", b"%",
            b"&", b"|", b"^", b"<<", b">>",
            b"==", b"!=", b"<=", b">=", b"<", b">",
            b"=", b"!", b"&&", b"||",
            b"->", b"=>", b"::", b"..", b"?",
        ];
        for (i, op) in OPS.iter().enumerate() {
            if contains(&l.content, op) { acc[0] |= 1u64 << (i as u64); }
        }
        // structural marks
        // bit 32..40 : depth (saturated)
        let dep = l.depth.min(63) as u64;
        acc[0] |= dep << 32;
        // kind one-hot
        acc[0] |= 1u64 << (40 + l.kind.idx() as u64);
        // length bucket (log2)
        let len = l.content.len();
        let lb = (64 - (len as u64).leading_zeros()).min(63) as u64;
        acc[0] |= lb << 48;
        // alpha/digit/punct counts (popcount rough)
        let mut na = 0u64; let mut nd = 0u64; let mut np = 0u64;
        for &b in &l.content {
            if b.is_ascii_alphabetic() { na += 1; }
            else if b.is_ascii_digit() { nd += 1; }
            else if !b.is_ascii_whitespace() && b != 0 { np += 1; }
        }
        // store bucket of each (4 bits)
        let bucket = |x: u64| -> u64 { (64 - x.leading_zeros() as u64).min(15) };
        acc[1] |= bucket(na);
        acc[1] |= bucket(nd) << 4;
        acc[1] |= bucket(np) << 8;
        // path length
        acc[1] |= ((l.parent_path.len() as u64).min(15)) << 12;
        for k in 0..4 { fp[12 + k] = acc[k]; }
    }
    fp
}

fn bloom_into_n(content: &[u8], words: &mut [u64], ngram: usize) {
    // 256 bit bloom, n-gram windows, 2 hash functions
    if content.len() < ngram { return; }
    for w in content.windows(ngram) {
        let mut h1: u64 = FNV_OFFSET;
        for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(FNV_PRIME); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let b = (h & 255) as usize;
            let word = b / 64;
            let bit = b % 64;
            words[word] |= 1u64 << bit;
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() { return false; }
    'outer: for i in 0..=hay.len()-needle.len() {
        for j in 0..needle.len() {
            if hay[i+j] != needle[j] { continue 'outer; }
        }
        return true;
    }
    false
}

fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^= x >> 33;
    x
}

// ---- scoring (XNOR popcount per band) ----
const MASK_BANDS: [(usize, usize); 4] = [(0, 4), (4, 8), (8, 12), (12, 16)];

fn score_bands(a: &[u64; 16], b: &[u64; 16]) -> [u32; 4] {
    let mut out = [0u32; 4];
    for (bi, (lo, hi)) in MASK_BANDS.iter().enumerate() {
        let mut s = 0u32;
        for k in *lo..*hi {
            // matching bits = NOT(a XOR b) popcount
            s += (!(a[k] ^ b[k])).count_ones();
        }
        out[bi] = s;
    }
    out
}

fn total_score(a: &[u64; 16], b: &[u64; 16]) -> u32 {
    // weight bands equally; cap at u32
    let s = score_bands(a, b);
    s[0] + s[1] + s[2] + s[3]
}

// ---- main experiment ----
fn list_rs(dir: &str, limit: usize) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                v.push(p);
            }
        }
    }
    v.sort();
    v.truncate(limit);
    v
}

// ---- E123: nibble_hash_matrix を bloom 用途に再導入 ----
//
// 仮説 (E122 系譜から派生):
//   E122 で「子 hash の hex 表現を親 content に再投入」する手法が修復で +6.7% 効いた。
//   その時の子 hash は 256bit FNV bloom を 64bit に xor-fold した「カジュアル」hash。
//   ここを E56-E57 で理論的強度が証明された nibble_hash_matrix
//   (Avalanche 49.56% ≈ 理想 50%, 衝突率 1.002×理論上界) に置き換えれば、
//   理論強度を bloom 表現に直結できるか?
//
// E122 で 64bit hex を使った理由は ID 容量だが、Avalanche 性能は FNV fold より低い可能性がある。
// 一方 nibble_hash_matrix は 16bit (4 nibble hex) しか出さない → 衝突は増えるが拡散は強い。
//
// 比較対象:
//   B0  : E122 RecHash + u4×4   (子 hash = 64bit FNV fold, 16 nibble hex)
//   B1  : NHM16 RecHash + u4×4  (子 hash = nibble_hash_matrix 16bit,  4 nibble hex)
//   B2  : NHM32 RecHash + u4×4  (子 hash = NHM 2 回 (前半/後半), 32bit, 8 nibble hex)
//   B3  : NHM64 RecHash + u4×4  (子 hash = NHM 4 回 (4 分割), 64bit, 16 nibble hex)
//   B4  : 親側 bloom 自体を NHM ベース dual hash bloom にする
//
// 全部 Brace 親 leaf 検索 + Brace 修復 (rustc verify) で評価

use std::process::Command as Cmd;
use std::io::Write as IoWr;
use std::time::Instant;

const FNV_OFF: u64 = 0xcbf29ce484222325;
const FNV_PR:  u64 = 0x100000001b3;

// ============ nibble_hash_matrix (E56-E57 公式実装の Rust 版) ============
fn nibble_hash_matrix(data: &[u8]) -> (u8, u8) {
    let len = data.len() as u8;
    let mut mat = [
        [len, len.wrapping_mul(3), len.wrapping_mul(7), len.wrapping_mul(11)],
        [len.wrapping_mul(5), len.wrapping_mul(13), len.wrapping_mul(17), len.wrapping_mul(19)],
    ];
    for (i, &b) in data.iter().enumerate() {
        let col = i % 4;
        let rot0 = (col as u32) + 1;
        let rot1 = ((col + 2) as u32 % 4) + 1;
        mat[0][col] = mat[0][col].wrapping_add(b);
        mat[0][col] = mat[0][col].rotate_left(rot0);
        mat[0][col] ^= b;
        mat[1][col] ^= b;
        mat[1][col] = mat[1][col].wrapping_add(mat[0][col]);
        mat[1][col] = mat[1][col].rotate_left(rot1);
    }
    for _ in 0..2 {
        for col in 0..4usize {
            let nc = (col + 1) % 4;
            let nc2 = (col + 2) % 4;
            mat[0][col] = mat[0][col].wrapping_add(mat[0][nc]).rotate_left((col as u32) + 1) ^ mat[1][nc2];
            mat[1][col] = mat[1][col].wrapping_add(mat[0][col]).rotate_left(((col + 2) as u32 % 4) + 1) ^ mat[0][nc];
        }
    }
    let lo = mat[0][0] ^ mat[0][1] ^ mat[0][2] ^ mat[0][3];
    let hi = mat[1][0] ^ mat[1][1] ^ mat[1][2] ^ mat[1][3];
    (hi, lo)
}

// ============ hash → hex 列 (= nibble 列) ============

fn nib_to_hex(n: u8) -> u8 { if n < 10 { b'0' + n } else { b'a' + (n - 10) } }

// 64bit を 16 nibble hex に
fn hex_64(h: u64) -> Vec<u8> {
    let mut s = Vec::with_capacity(16);
    for i in 0..16 { s.push(nib_to_hex(((h >> (i * 4)) & 0xF) as u8)); }
    s
}

// nibble_hash_matrix(c) → 16bit を 4 nibble hex (4 文字)
fn hex_nhm16(c: &[u8]) -> Vec<u8> {
    let (hi, lo) = nibble_hash_matrix(c);
    vec![nib_to_hex(hi >> 4), nib_to_hex(hi & 0xF), nib_to_hex(lo >> 4), nib_to_hex(lo & 0xF)]
}

// NHM を入力 2 分割 (前半/後半) で 2 回 → 32bit (8 hex)
fn hex_nhm32(c: &[u8]) -> Vec<u8> {
    let mid = c.len() / 2;
    let (h1, l1) = nibble_hash_matrix(&c[..mid]);
    let (h2, l2) = nibble_hash_matrix(&c[mid..]);
    let mut s = Vec::with_capacity(8);
    for &b in &[h1, l1, h2, l2] {
        s.push(nib_to_hex(b >> 4)); s.push(nib_to_hex(b & 0xF));
    }
    s
}

// NHM を入力 4 分割で 4 回 → 64bit (16 hex)
fn hex_nhm64(c: &[u8]) -> Vec<u8> {
    let q = c.len() / 4;
    let segs = [&c[..q], &c[q..2*q], &c[2*q..3*q], &c[3*q..]];
    let mut s = Vec::with_capacity(16);
    for seg in &segs {
        let (h, l) = nibble_hash_matrix(seg);
        s.push(nib_to_hex(h >> 4)); s.push(nib_to_hex(h & 0xF));
        s.push(nib_to_hex(l >> 4)); s.push(nib_to_hex(l & 0xF));
    }
    s
}

// E122 の旧方式 (FNV fold) で hex 16
fn hex_fold64(c: &[u8]) -> Vec<u8> {
    // 256bit FNV bloom を fold
    let mut bits = [0u64; 4];
    if c.len() >= 4 {
        for w in c.windows(4) {
            let mut h1: u64 = FNV_OFF;
            for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(FNV_PR); }
            let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
            for &h in &[h1, h2] {
                let bit = (h & 255) as usize;
                bits[bit / 64] |= 1u64 << (bit % 64);
            }
        }
    }
    let mut h: u64 = bits[0] ^ bits[1].rotate_left(13) ^ bits[2].rotate_left(29) ^ bits[3].rotate_left(47);
    h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33; h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^= h >> 33;
    hex_64(h)
}

// ============ bloom (親側) ============

// E116 NGRAM=4 byte bloom (256bit)
fn bloom_byte_n4(c: &[u8]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    if c.len() < 4 { return bits; }
    for w in c.windows(4) {
        let mut h1: u64 = FNV_OFF;
        for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(FNV_PR); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// u4 nibble window bloom (window = n_nib nibbles)
fn bloom_nibble_window(c: &[u8], n_nib: usize) -> [u64; 4] {
    let mut bits = [0u64; 4];
    let total = c.len() * 2;
    if total < n_nib { return bits; }
    let nib = |i: usize| -> u8 { let b = c[i / 2]; if i % 2 == 0 { b >> 4 } else { b & 0x0F } };
    for start in 0..=(total - n_nib) {
        let mut h1: u64 = FNV_OFF;
        for k in 0..n_nib { h1 ^= nib(start + k) as u64; h1 = h1.wrapping_mul(FNV_PR); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// ★ NHM ベース dual hash bloom (親側で nibble_hash_matrix 自身を bloom 関数に使う)
// 各 NGRAM=4 window に nibble_hash_matrix を適用して (hi,lo) を 2 つの bit 位置として bloom
fn bloom_nhm_n4(c: &[u8]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    if c.len() < 4 { return bits; }
    for w in c.windows(4) {
        let (hi, lo) = nibble_hash_matrix(w);
        // 2 つの 8bit 出力をそのまま bit 位置に
        for &b in &[hi, lo] {
            let bit = b as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
        // さらに 2 nibble × 2 = 4 つの sub-position も追加 (拡散強化)
        for &n in &[hi >> 4, hi & 0xF, lo >> 4, lo & 0xF] {
            let bit = ((n as u64).wrapping_mul(0x9e37) & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

fn score256(a: &[u64; 4], b: &[u64; 4]) -> u32 {
    let mut s = 0u32; for k in 0..4 { s += (!(a[k] ^ b[k])).count_ones(); } s
}

fn rustc_ok(work: &str, file: &str) -> bool {
    let out = format!("{}/_c.rmeta", work);
    let r = Cmd::new("rustc").args(&[
        "--edition","2021","--crate-type","lib","--emit=metadata","-A","warnings","-o",&out,file
    ]).output();
    let _ = std::fs::remove_file(&out);
    matches!(r, Ok(o) if o.status.success())
}

fn splice_bytes(src: &[u8], lo: usize, hi: usize, rep: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(src.len() + rep.len());
    o.extend_from_slice(&src[..lo]); o.extend_from_slice(rep); o.extend_from_slice(&src[hi..]);
    o
}

fn list_rs2(dir: &str, limit: usize) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") { v.push(p); }
        }
    }
    v.sort(); v.truncate(limit); v
}

fn rng(s: &mut u64) -> u64 {
    *s ^= *s >> 12; *s ^= *s << 25; *s ^= *s >> 27;
    s.wrapping_mul(0x2545F4914F6CDD1D)
}

// ============ 親-子構造 ============

fn child_indices_of(parent: &Leaf, leaves: &[Leaf]) -> Vec<usize> {
    let mut v = Vec::new();
    for (i, l) in leaves.iter().enumerate() {
        if l.file_id != parent.file_id { continue; }
        if l.kind != LeafKind::Stmt { continue; }
        if l.inner_lo >= parent.inner_lo && l.inner_hi <= parent.inner_hi
           && !(l.inner_lo == parent.inner_lo && l.inner_hi == parent.inner_hi) {
            v.push(i);
        }
    }
    v.sort_by_key(|&i| leaves[i].inner_lo);
    let mut picked = Vec::new();
    let mut last_hi = parent.inner_lo;
    for i in v {
        if leaves[i].inner_lo >= last_hi {
            last_hi = leaves[i].inner_hi;
            picked.push(i);
        }
    }
    picked
}

fn rebuild_with(parent: &Leaf, child_idx: &[usize], leaves: &[Leaf], child_hex: fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
    let p_lo = parent.inner_lo;
    let mut spans: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut cur = p_lo;
    for &ci in child_idx {
        let c = &leaves[ci];
        if c.inner_lo > cur { spans.push((cur, c.inner_lo, None)); }
        spans.push((c.inner_lo, c.inner_hi, Some(ci)));
        cur = c.inner_hi;
    }
    if cur < parent.inner_hi { spans.push((cur, parent.inner_hi, None)); }
    let mut out = Vec::with_capacity(parent.content.len());
    for (lo, hi, child) in spans {
        match child {
            None => {
                let rl = lo - p_lo; let rh = hi - p_lo;
                if rh <= parent.content.len() { out.extend_from_slice(&parent.content[rl..rh]); }
            }
            Some(ci) => {
                out.push(b' ');
                out.extend_from_slice(&child_hex(&leaves[ci].content));
                out.push(b' ');
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
enum Variant {
    B0Fold64Byte,    // E122 旧方式: 子=FNV fold 64bit, 親=byte NGRAM=4
    B0Fold64Nib4,    // E122 最強: 子=FNV fold 64bit, 親=u4×4 nibble window
    NHM16Byte,       // 子=NHM 16bit, 親=byte NGRAM=4
    NHM16Nib4,       // 子=NHM 16bit, 親=u4×4 nibble window  ← 本命1
    NHM32Nib4,       // 子=NHM 32bit (2 split), 親=u4×4
    NHM64Nib4,       // 子=NHM 64bit (4 split), 親=u4×4
    NHM16NHMBloom,   // 子=NHM 16bit, 親=NHM bloom              ← 本命2 (純 NHM)
    NHM64NHMBloom,   // 子=NHM 64bit, 親=NHM bloom
    NoChildEmbed,    // 子埋込なし, 親=byte NGRAM=4 (基準 = E116Plain)
}

fn fp_for(v: Variant, parent: &Leaf, child_idx: &[usize], leaves: &[Leaf]) -> [u64; 4] {
    match v {
        Variant::NoChildEmbed   => bloom_byte_n4(&parent.content),
        Variant::B0Fold64Byte   => bloom_byte_n4(&rebuild_with(parent, child_idx, leaves, hex_fold64)),
        Variant::B0Fold64Nib4   => bloom_nibble_window(&rebuild_with(parent, child_idx, leaves, hex_fold64), 4),
        Variant::NHM16Byte      => bloom_byte_n4(&rebuild_with(parent, child_idx, leaves, hex_nhm16)),
        Variant::NHM16Nib4      => bloom_nibble_window(&rebuild_with(parent, child_idx, leaves, hex_nhm16), 4),
        Variant::NHM32Nib4      => bloom_nibble_window(&rebuild_with(parent, child_idx, leaves, hex_nhm32), 4),
        Variant::NHM64Nib4      => bloom_nibble_window(&rebuild_with(parent, child_idx, leaves, hex_nhm64), 4),
        Variant::NHM16NHMBloom  => bloom_nhm_n4(&rebuild_with(parent, child_idx, leaves, hex_nhm16)),
        Variant::NHM64NHMBloom  => bloom_nhm_n4(&rebuild_with(parent, child_idx, leaves, hex_nhm64)),
    }
}

fn label(v: Variant) -> &'static str {
    match v {
        Variant::NoChildEmbed   => "NoEmbed (基準=E116Plain)",
        Variant::B0Fold64Byte   => "B0 FNV-fold64 + byte n4 (E122)",
        Variant::B0Fold64Nib4   => "B0 FNV-fold64 + u4x4    (E122 最強)",
        Variant::NHM16Byte      => "NHM16 + byte n4",
        Variant::NHM16Nib4      => "NHM16 + u4x4 ★本命1",
        Variant::NHM32Nib4      => "NHM32 + u4x4",
        Variant::NHM64Nib4      => "NHM64 + u4x4",
        Variant::NHM16NHMBloom  => "NHM16 + NHM-bloom ★本命2 (pure)",
        Variant::NHM64NHMBloom  => "NHM64 + NHM-bloom",
    }
}

// ============ Part S: NHM 衝突率実測 (子 hash 関数の独立検証) ============
fn measure_collision_rates(leaves: &[Leaf]) -> Vec<(String, usize, f64)> {
    use std::collections::HashSet;
    let cs: Vec<&[u8]> = leaves.iter().filter(|l| l.content.len() >= 4).map(|l| l.content.as_slice()).take(2000).collect();
    let n = cs.len();
    let funs: Vec<(&str, fn(&[u8]) -> Vec<u8>)> = vec![
        ("hex_fold64 (E122 旧)", hex_fold64),
        ("hex_nhm16",            hex_nhm16),
        ("hex_nhm32",            hex_nhm32),
        ("hex_nhm64",            hex_nhm64),
    ];
    let mut out = Vec::new();
    for (lab, f) in funs {
        let mut set: HashSet<Vec<u8>> = HashSet::new();
        for &c in &cs { set.insert(f(c)); }
        let coll_rate = 1.0 - (set.len() as f64 / n as f64);
        out.push((lab.to_string(), set.len(), coll_rate));
    }
    out
}

fn main() {
    println!("=== E123-NHM-BLOOM-OUT-START ===");
    println!("# E123: nibble_hash_matrix を bloom 用途に再導入");
    println!();
    println!("背景:");
    println!("  - E122 で 子 hash の hex 埋込 + u4×4 nibble window が修復 0.667 (E118 .625 超)");
    println!("  - 子 hash は 256bit FNV bloom を 64bit に fold した「カジュアル」hash");
    println!("  - E56-E57 で nibble_hash_matrix は Avalanche 49.56%, 衝突率 1.002×理論上界");
    println!("  - これを子 hash と親 bloom に再導入し、理論強度を bloom に直結");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let work = "artifacts/bitrag/experiment-123/work";
    std::fs::create_dir_all(work).ok();
    let files = list_rs2(dir, 200);
    let mut leaves: Vec<Leaf> = Vec::new();
    let mut sources: Vec<Vec<u8>> = Vec::new();
    let mut per_file: Vec<Vec<Leaf>> = Vec::new();
    for (fid, p) in files.iter().enumerate() {
        let b = std::fs::read(p).unwrap_or_default();
        let ls = extract_leaves(&b, fid);
        per_file.push(ls.clone());
        leaves.extend(ls);
        sources.push(b);
    }
    println!("コーパス: {} files, 総 leaf: {}", files.len(), leaves.len());
    let parents: Vec<usize> = (0..leaves.len()).filter(|&i| {
        leaves[i].kind == LeafKind::Brace && !child_indices_of(&leaves[i], &leaves).is_empty()
    }).collect();
    println!("親 (Stmt 子持ち Brace): {}", parents.len());
    println!();

    // ---------- Part S: 子 hash 関数の衝突率実測 ----------
    println!("## Part S: 子 hash 関数の衝突率実測 (≥4byte leaf 最大 2000 件)");
    println!();
    println!("E57 では 2byte 入力で 1.002×理論上界。実コードの leaf content (>= 4byte) で実測:");
    println!();
    println!("| 子 hash | bits | 出力 distinct | 衝突率 |");
    println!("|---------|------|---------------|--------|");
    for (lab, dist, cr) in measure_collision_rates(&leaves) {
        let bits = if lab.contains("16") { 16 } else if lab.contains("32") { 32 } else { 64 };
        println!("| {} | {} | {} | {:.5} |", lab, bits, dist, cr);
    }
    println!();

    // ---------- Part A: 親 top-1 検索 ----------
    println!("## Part A: 親 Brace top-1 path 検索 (file-out)");
    println!();
    let variants = [
        Variant::NoChildEmbed,
        Variant::B0Fold64Byte,
        Variant::B0Fold64Nib4,
        Variant::NHM16Byte,
        Variant::NHM16Nib4,
        Variant::NHM32Nib4,
        Variant::NHM64Nib4,
        Variant::NHM16NHMBloom,
        Variant::NHM64NHMBloom,
    ];

    // precompute fps per variant
    let child_lists: Vec<Vec<usize>> = parents.iter().map(|&pi| child_indices_of(&leaves[pi], &leaves)).collect();
    let mut all_fps: Vec<Vec<[u64;4]>> = Vec::new();
    for &v in &variants {
        let fps: Vec<[u64;4]> = parents.iter().enumerate()
            .map(|(idx, &pi)| fp_for(v, &leaves[pi], &child_lists[idx], &leaves)).collect();
        all_fps.push(fps);
    }

    println!("| 名前 | path-rate | same-content-rate | bits/leaf | ms/q |");
    println!("|------|-----------|-------------------|-----------|------|");
    for (vi, &v) in variants.iter().enumerate() {
        let fps = &all_fps[vi];
        let mut phit = 0; let mut chit = 0; let mut tot = 0;
        let t0 = Instant::now();
        for (qi, &qpi) in parents.iter().enumerate() {
            let qf = &leaves[qpi];
            let qr = &fps[qi];
            let mut best: Option<(u32, usize)> = None;
            for (ci, &cpi) in parents.iter().enumerate() {
                if leaves[cpi].file_id == qf.file_id { continue; }
                let s = score256(qr, &fps[ci]);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
            }
            if let Some((_, ci)) = best {
                tot += 1;
                let cpi = parents[ci];
                if leaves[cpi].parent_path == qf.parent_path { phit += 1; }
                if leaves[cpi].content == qf.content { chit += 1; }
            }
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / parents.len().max(1) as f64;
        let pr = if tot == 0 { 0.0 } else { phit as f64 / tot as f64 };
        let cr = if tot == 0 { 0.0 } else { chit as f64 / tot as f64 };
        println!("| {} | {:.3} | {:.3} | 256 | {:.2} |", label(v), pr, cr, ms);
    }
    println!();

    // ---------- Part B: 親 Brace 修復 (rustc verify) ----------
    println!("## Part B: 親 Brace 修復 + rustc verify");
    println!();
    let n_trials = 30;
    let stride = (files.len() / n_trials.max(1)).max(1);
    let damage = b" INVALID_TOKEN_XYZ ".to_vec();

    println!("| 名前 | n | orig | broken | **repaired** |");
    println!("|------|---|------|--------|--------------|");
    for (vi, &v) in variants.iter().enumerate() {
        let fps = &all_fps[vi];
        let mut tot=0; let mut op=0; let mut bp=0; let mut rp=0;
        for t in 0..n_trials {
            let fi = (t * stride) % files.len();
            let src = &sources[fi];
            if src.is_empty() { continue; }
            let cands: Vec<usize> = parents.iter().enumerate()
                .filter(|(_, &pi)| leaves[pi].file_id == fi && leaves[pi].content.len() >= 4)
                .map(|(qi, _)| qi).collect();
            if cands.is_empty() { continue; }
            let mut s = 0xC0FFEE_u64.wrapping_add(t as u64);
            let pick = (rng(&mut s) as usize) % cands.len();
            let qi = cands[pick];
            let qpi = parents[qi];
            let target = &leaves[qpi];
            let op_p = format!("{}/o_{}_{}.rs", work, vi, t);
            std::fs::write(&op_p, src).ok();
            let opass = rustc_ok(work, &op_p);
            let _ = std::fs::remove_file(&op_p);
            let broken = splice_bytes(src, target.inner_lo, target.inner_hi, &damage);
            let bp_p = format!("{}/b_{}_{}.rs", work, vi, t);
            std::fs::write(&bp_p, &broken).ok();
            let bpass = rustc_ok(work, &bp_p);
            let _ = std::fs::remove_file(&bp_p);
            let qr = &fps[qi];
            let mut best: Option<(u32, usize)> = None;
            for (ci, &cpi) in parents.iter().enumerate() {
                if leaves[cpi].file_id == fi { continue; }
                let sc = score256(qr, &fps[ci]);
                if best.map_or(true, |(b, _)| sc > b) { best = Some((sc, ci)); }
            }
            let rpass = if let Some((_, ci)) = best {
                let cpi = parents[ci];
                let mut content: Vec<u8> = leaves[cpi].content.iter().filter(|&&b| b != 0).copied().collect();
                let mut padded = Vec::with_capacity(content.len() + 2);
                padded.push(b' '); padded.append(&mut content); padded.push(b' ');
                let repaired = splice_bytes(src, target.inner_lo, target.inner_hi, &padded);
                let rp_p = format!("{}/r_{}_{}.rs", work, vi, t);
                std::fs::write(&rp_p, &repaired).ok();
                let p = rustc_ok(work, &rp_p);
                let _ = std::fs::remove_file(&rp_p);
                p
            } else { false };
            tot += 1;
            if opass { op += 1; }
            if bpass { bp += 1; }
            if rpass { rp += 1; }
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} | **{:.3}** |", label(v), tot, f(op), f(bp), f(rp));
    }
    println!();
    println!("=== E123-NHM-BLOOM-OUT-END ===");
    let _ = std::fs::remove_dir_all(work); std::fs::create_dir_all(work).ok();
    let _ = std::io::stdout().flush();
}
