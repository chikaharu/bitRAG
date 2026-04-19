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

// ---- E120: bit 表現 hash 関数 横並び比較 (E1〜E119 系譜) ----
// 各 hash で leaf を bit 表現に変換し、top-1 検索で kind / path 一致率を比較

use std::time::Instant;
use std::io::Write as IoWrite2;

// ============ HASH 関数群 ============
// それぞれ &[u8] (leaf content) を受け取り、固定長 bit 表現を返す
// 距離: HashRepr 種類別に独自スコア (popcount ベース)

#[derive(Clone)]
enum HashRepr {
    U64(u64),
    U128(u128),
    Bits256([u64; 4]),
    Bits1024([u64; 16]),
}

fn score(a: &HashRepr, b: &HashRepr) -> u32 {
    match (a, b) {
        (HashRepr::U64(x), HashRepr::U64(y))         => (!(x ^ y)).count_ones(),
        (HashRepr::U128(x), HashRepr::U128(y))       => (!(x ^ y)).count_ones(),
        (HashRepr::Bits256(x), HashRepr::Bits256(y)) => {
            let mut s = 0u32; for k in 0..4 { s += (!(x[k] ^ y[k])).count_ones(); } s
        }
        (HashRepr::Bits1024(x), HashRepr::Bits1024(y)) => {
            let mut s = 0u32; for k in 0..16 { s += (!(x[k] ^ y[k])).count_ones(); } s
        }
        _ => 0,
    }
}

// --- E1 系: 素朴な byte XOR 64bit ---
// 8byte ずつ XOR で畳む (最古の bit 表現)
fn h_e1_byte_xor_64(c: &[u8]) -> HashRepr {
    let mut v = 0u64;
    for (i, &b) in c.iter().enumerate() {
        v ^= (b as u64) << ((i % 8) * 8);
    }
    HashRepr::U64(v)
}

// --- E22/23 系: shift + popcount Gini-like ---
// 各バイトの popcount を取り、シフトして集約
fn h_e22_shift_popcount(c: &[u8]) -> HashRepr {
    let mut v: u64 = 0;
    for (i, &b) in c.iter().enumerate() {
        let pc = (b as u64).count_ones() as u64;
        v ^= pc << ((i * 4) % 60);
        v = v.rotate_left(7);
    }
    HashRepr::U64(v)
}

// --- E59 系: XOR + popcount 64bit Hamming ---
// 連続 8byte ブロックを XOR で畳む (Hamming 距離用)
fn h_e59_xor_hamming_64(c: &[u8]) -> HashRepr {
    let mut v = 0u64;
    let mut idx = 0;
    while idx + 8 <= c.len() {
        let mut blk = 0u64;
        for k in 0..8 { blk |= (c[idx+k] as u64) << (k*8); }
        v ^= blk;
        idx += 8;
    }
    let mut tail = 0u64;
    for k in 0..(c.len() - idx) { tail |= (c[idx+k] as u64) << (k*8); }
    v ^= tail;
    HashRepr::U64(v)
}

// --- E65 系: AND popcount 集合演算 (256bit bloom 化、AND で交差) ---
// 各 byte → 256 bit のうち bit を立てる (set 表現)
fn h_e65_and_set_256(c: &[u8]) -> HashRepr {
    let mut bits = [0u64; 4];
    for &b in c {
        let bit = b as usize;
        bits[bit / 64] |= 1u64 << (bit % 64);
    }
    HashRepr::Bits256(bits)
}

// --- E91 系: XOR butterfly + cyclic shift ---
// 8byte ごとに XOR + 周期 17 シフトのバタフライ
fn h_e91_butterfly(c: &[u8]) -> HashRepr {
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x100000001b3;
    for (i, &x) in c.iter().enumerate() {
        let v = (x as u64).wrapping_mul(0x9e3779b97f4a7c15);
        a ^= v.rotate_left((i % 64) as u32);
        b ^= v.rotate_left(((i * 17) % 64) as u32);
        // butterfly swap
        let na = a.wrapping_add(b.rotate_left(13));
        let nb = b ^ a.rotate_left(7);
        a = na; b = nb;
    }
    HashRepr::U128(((a as u128) << 64) | (b as u128))
}

// --- E103 系: 3-byte FNV-1a + IDF² + AND popcount (簡易版: 256bit bloom) ---
// 3-gram FNV を使い、出現位置に bit 立てる + 出現頻度の対数で重み (整数 leading_zeros)
fn h_e103_fnv1a_3gram(c: &[u8]) -> HashRepr {
    let mut bits = [0u64; 4];
    if c.len() < 3 { return HashRepr::Bits256(bits); }
    for w in c.windows(3) {
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in w { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
        let bit = (h & 255) as usize;
        bits[bit / 64] |= 1u64 << (bit % 64);
        // IDF² ≈ 出現位置の鏡: leading_zeros を bit 位置として追加 (整数 log)
        let lz = h.leading_zeros() as usize;
        let bit2 = (lz * 4) & 255;
        bits[bit2 / 64] |= 1u64 << (bit2 % 64);
    }
    HashRepr::Bits256(bits)
}

// --- E116 系: NGRAM=4 bloom 256bit (2 hash function) ---
fn h_e116_ngram_bloom(c: &[u8]) -> HashRepr {
    let mut bits = [0u64; 4];
    if c.len() < 4 { return HashRepr::Bits256(bits); }
    for w in c.windows(4) {
        let mut h1: u64 = 0xcbf29ce484222325;
        for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(0x100000001b3); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    HashRepr::Bits256(bits)
}

// --- E117 系: 1024 bit 4-band fingerprint (content + ops + len + kind は除く) ---
// 単独 leaf 用なので band 1 (child) と band 2 (path) は省略、band 0 (NGRAM=4) と band 3 (ops/len) のみ
fn h_e117_fp_1024(c: &[u8]) -> HashRepr {
    let mut fp = [0u64; 16];
    // band 0: NGRAM=4 bloom (256 bit)
    if c.len() >= 4 {
        for w in c.windows(4) {
            let mut h1: u64 = 0xcbf29ce484222325;
            for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(0x100000001b3); }
            let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
            for &h in &[h1, h2] {
                let bit = (h & 255) as usize;
                fp[bit / 64] |= 1u64 << (bit % 64);
            }
        }
    }
    // band 3: ops mask + len bucket + alpha/digit count buckets
    const OPS: &[&[u8]] = &[
        b"+", b"-", b"*", b"/", b"%", b"&", b"|", b"^", b"<<", b">>",
        b"==", b"!=", b"<=", b">=", b"<", b">", b"=", b"!", b"&&", b"||",
        b"->", b"=>", b"::", b"..", b"?",
    ];
    let mut acc = 0u64;
    for (i, op) in OPS.iter().enumerate() {
        if c.windows(op.len()).any(|w| w == *op) { acc |= 1u64 << (i as u64); }
    }
    let len = c.len() as u64;
    let lb = (64 - len.leading_zeros()).min(63) as u64;
    acc |= lb << 32;
    let mut na = 0u64; let mut nd = 0u64;
    for &b in c {
        if b.is_ascii_alphabetic() { na += 1; } else if b.is_ascii_digit() { nd += 1; }
    }
    let bucket = |x: u64| -> u64 { (64 - x.leading_zeros() as u64).min(15) };
    acc |= bucket(na) << 40;
    acc |= bucket(nd) << 44;
    fp[12] = acc;
    HashRepr::Bits1024(fp)
}

// --- E119 系: rotate-XOR Merkle 集約 (1 leaf を 8byte sub-leaf に分解して集約) ---
// content を 8byte ブロックに分割し、各ブロックを「子」として rotate XOR で 256bit に集約
fn h_e119_merkle_rotate(c: &[u8]) -> HashRepr {
    let mut bits = [0u64; 4];
    let mut idx = 0;
    let mut child_i = 0u32;
    while idx < c.len() {
        let end = (idx + 8).min(c.len());
        let mut blk = 0u64;
        for k in 0..(end-idx) { blk |= (c[idx+k] as u64) << (k*8); }
        // child fp = mix64(blk)
        let mut h = blk;
        h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd);
        h ^= h >> 33; h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
        h ^= h >> 33;
        let r0 = ((7 * (child_i + 1)) % 64) as u32;
        let r1 = ((13 * (child_i + 1)) % 64) as u32;
        bits[(child_i as usize) % 4] ^= h.rotate_left(r0);
        bits[((child_i as usize) + 1) % 4] ^= h.rotate_left(r1);
        idx = end;
        child_i += 1;
    }
    HashRepr::Bits256(bits)
}

// ============ ベンチマーク ============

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

fn main() {
    println!("=== E120-HASHBENCH-OUT-START ===");
    println!("# E120: bit 表現 hash 関数 横並び比較 (E1〜E119)");
    println!();
    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs2(dir, 200);
    println!("コーパス: {} files from {}", files.len(), dir);
    let mut leaves: Vec<Leaf> = Vec::new();
    for (fid, p) in files.iter().enumerate() {
        if let Ok(b) = std::fs::read(p) { leaves.extend(extract_leaves(&b, fid)); }
    }
    println!("総 leaf: {}", leaves.len());
    println!();

    let hashes: Vec<(&str, &str, fn(&[u8]) -> HashRepr, &str)> = vec![
        ("E1",   "byte_xor_64",        h_e1_byte_xor_64,    "8byte XOR で畳む素朴 hash, 64bit"),
        ("E22",  "shift_popcount",     h_e22_shift_popcount,"バイト popcount を rotate XOR, 64bit"),
        ("E59",  "xor_hamming_64",     h_e59_xor_hamming_64,"8byte ブロック XOR, Hamming 用 64bit"),
        ("E65",  "and_set_256",        h_e65_and_set_256,   "出現バイトを 256bit set にマーク, AND popcount"),
        ("E91",  "butterfly_128",      h_e91_butterfly,     "XOR バタフライ + 循環シフト, 128bit"),
        ("E103", "fnv1a_3gram_256",    h_e103_fnv1a_3gram,  "3byte FNV-1a + IDF²(leading_zeros), 256bit bloom"),
        ("E116", "ngram4_bloom_256",   h_e116_ngram_bloom,  "4byte ngram, 2 hash, 256bit bloom"),
        ("E117", "fp_1024_4band",      h_e117_fp_1024,      "NGRAM=4 + ops/len/count, 1024bit"),
        ("E119", "merkle_rotate_256",  h_e119_merkle_rotate,"8byte 子 fp を rotate-XOR Merkle, 256bit"),
    ];

    // Sample queries
    let n_total = leaves.len();
    let sample_n = n_total.min(800);
    let stride = (n_total / sample_n.max(1)).max(1);
    let qs: Vec<usize> = (0..n_total).step_by(stride).take(sample_n).collect();

    println!("評価: 各 leaf を query に、自ファイル除外で top-1 引き当て");
    println!("- kind 一致率: top-1 の LeafKind が query と同じ");
    println!("- path 一致率: parent_path 完全一致");
    println!("- 同 kind 内 path: kind を固定して top-1 を引き、parent_path 一致");
    println!("- avg ms/query: 計算時間 (1 hash 計算 + 全 leaf 走査)");
    println!();
    println!("| 実験 | hash | kind-rate | path-rate | same-kind-path | bits | ms/q |");
    println!("|------|------|-----------|-----------|----------------|------|------|");

    for (id, name, f, _doc) in &hashes {
        // precompute reprs
        let reprs: Vec<HashRepr> = leaves.iter().map(|l| f(&l.content)).collect();
        let bits = match &reprs[0] {
            HashRepr::U64(_) => 64,
            HashRepr::U128(_) => 128,
            HashRepr::Bits256(_) => 256,
            HashRepr::Bits1024(_) => 1024,
        };
        let mut khit = 0usize; let mut phit = 0usize;
        let mut sk_phit = 0usize; let mut sk_tot = 0usize;
        let t0 = Instant::now();
        for &qi in &qs {
            let q = &leaves[qi];
            let qr = &reprs[qi];
            // global top-1
            let mut best: Option<(u32, usize)> = None;
            // same-kind top-1
            let mut best_sk: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q.file_id { continue; }
                let s = score(qr, &reprs[ci]);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
                if c.kind == q.kind {
                    if best_sk.map_or(true, |(b, _)| s > b) { best_sk = Some((s, ci)); }
                }
            }
            if let Some((_, ci)) = best {
                if leaves[ci].kind == q.kind { khit += 1; }
                if leaves[ci].parent_path == q.parent_path { phit += 1; }
            }
            if let Some((_, ci)) = best_sk {
                sk_tot += 1;
                if leaves[ci].parent_path == q.parent_path { sk_phit += 1; }
            }
        }
        let ms_q = t0.elapsed().as_secs_f64() * 1000.0 / qs.len() as f64;
        let kr = khit as f64 / qs.len() as f64;
        let pr = phit as f64 / qs.len() as f64;
        let skpr = if sk_tot == 0 { 0.0 } else { sk_phit as f64 / sk_tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} | {:.3} | {} | {:.2} |",
            id, name, kr, pr, skpr, bits, ms_q);
    }

    println!();
    println!("## hash 関数の構造的特徴");
    println!();
    println!("| 実験 | 演算 | bit 数 | 系譜 |");
    println!("|------|------|--------|------|");
    for (id, name, _, doc) in &hashes {
        let bits_str = match *id {
            "E1"|"E22"|"E59" => "64",
            "E91" => "128",
            "E65"|"E103"|"E116"|"E119" => "256",
            "E117" => "1024",
            _ => "?",
        };
        println!("| {} | {} | {} | {} |", id, name, bits_str, doc);
    }

    println!();
    println!("=== E120-HASHBENCH-OUT-END ===");
    let _ = std::io::stdout().flush();
}
