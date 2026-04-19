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

// ---- E122: 再帰的ハッシュ埋込 + u4×n パッキング窓 bloom ----
//
// アイデア (ユーザ提案):
//   1. ハッシュ値は元入力の代用シンボルとして bit-gram 入力に再投入できる
//      (衝突率極低を仮定 → 実質的に「圧縮された再帰参照」)
//   2. 親 leaf の content から子 leaf の中身を消去し、子 hash の hex 表現
//      (= u4 × n パッキング) で置換
//   3. 親の bloom は通常通り NGRAM=4 dual hash で取る
//      → 任意深さ Merkle が単一 bloom に encode される
//   4. ウィンドウサイズも u4×n nibble 単位でスライドする bloom も比較
//
// 系譜:
//   - u4 系 (E59/E68/E71b/E72): nibble = bit-RAG の自然単位
//   - Merkle 系 (E117 band1, E119): 子 fp の rotate-XOR 集約
//   - 本実験: 「子 hash を **テキストとして** 親に再投入」
//     = E119 (fp 同士集約) と決定的に異なる。bloom は「混合された
//       子 hash」を u4 ngram で見ることで子の構造を吸収する
//
// 階層: Brace (parent) > Stmt (child) として実証。複数 Stmt 子を持つ
// Brace を「親 leaf」、その Stmt を「子 leaf」として扱う。

use std::process::Command as Cmd;
use std::io::Write as IoWr;
use std::time::Instant;

const FNV_OFF: u64 = 0xcbf29ce484222325;
const FNV_PR:  u64 = 0x100000001b3;

// ============ ハッシュ関数 ============

// E116 NGRAM=4 dual hash bloom 256bit (基準)
fn bloom_ngram4(c: &[u8]) -> [u64; 4] {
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

// nibble 単位スライド (u4 × n パッキング窓)
// content を nibble 列とみなし (1 byte = 2 nibble)、n_nib 個の窓でスライド
fn bloom_nibble_window(c: &[u8], n_nib: usize) -> [u64; 4] {
    let mut bits = [0u64; 4];
    let total_nibs = c.len() * 2;
    if total_nibs < n_nib { return bits; }
    let nib = |i: usize| -> u8 { let b = c[i / 2]; if i % 2 == 0 { b >> 4 } else { b & 0x0F } };
    for start in 0..=(total_nibs - n_nib) {
        let mut h1: u64 = FNV_OFF;
        for k in 0..n_nib {
            h1 ^= nib(start + k) as u64;
            h1 = h1.wrapping_mul(FNV_PR);
        }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// ハッシュ値→ hex 文字列 (16 char = 16 nibble = 64bit を nibble としてそのまま埋込)
// 衝突率を下げるため content の bloom (256bit) を folding して 64bit hex に
fn hash_to_hex_64(bloom: &[u64; 4]) -> Vec<u8> {
    let mut h: u64 = bloom[0] ^ bloom[1].rotate_left(13) ^ bloom[2].rotate_left(29) ^ bloom[3].rotate_left(47);
    h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33; h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^= h >> 33;
    let mut s = Vec::with_capacity(16);
    for i in 0..16 {
        let v = ((h >> (i * 4)) & 0xF) as u8;
        s.push(if v < 10 { b'0' + v } else { b'a' + (v - 10) });
    }
    s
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

// ============ 再帰埋込 fp 構築 ============
// Brace leaf を「親」、その内部に位置する Stmt leaf を「子」として再帰埋込
// (深さ 2 の Merkle: parent = bloom( replace(child_text → hex(h(child))) ))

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
    // pick non-overlapping greedy (smallest first)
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

fn rebuild_with_child_hashes(parent: &Leaf, child_idx: &[usize], leaves: &[Leaf]) -> Vec<u8> {
    // parent.content は inner_lo..inner_hi の中身
    // 子の lo/hi を絶対 → parent 相対に変換して、対応部分を hex で置換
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
                let rel_lo = lo - p_lo; let rel_hi = hi - p_lo;
                if rel_hi <= parent.content.len() {
                    out.extend_from_slice(&parent.content[rel_lo..rel_hi]);
                }
            }
            Some(ci) => {
                let cb = bloom_ngram4(&leaves[ci].content);
                let hex = hash_to_hex_64(&cb);
                out.push(b' '); out.extend_from_slice(&hex); out.push(b' ');
            }
        }
    }
    out
}

// ============ 比較 hash ============

#[derive(Clone, Copy, Debug)]
enum FpKind {
    E116Plain,        // 子そのまま、NGRAM=4 byte bloom
    NibWin(usize),    // 子そのまま、u4 × n nibble window bloom
    RecHashByteN4,    // 子 hash 埋込、byte NGRAM=4 bloom
    RecHashNibN(usize), // 子 hash 埋込、u4 × n nibble window bloom
}

fn fp_for(kind: FpKind, parent: &Leaf, child_idx: &[usize], leaves: &[Leaf]) -> [u64; 4] {
    match kind {
        FpKind::E116Plain => bloom_ngram4(&parent.content),
        FpKind::NibWin(n) => bloom_nibble_window(&parent.content, n),
        FpKind::RecHashByteN4 => {
            let r = rebuild_with_child_hashes(parent, child_idx, leaves);
            bloom_ngram4(&r)
        }
        FpKind::RecHashNibN(n) => {
            let r = rebuild_with_child_hashes(parent, child_idx, leaves);
            bloom_nibble_window(&r, n)
        }
    }
}

// ============ メイン ============
fn main() {
    println!("=== E122-RECNIB-OUT-START ===");
    println!("# E122: 再帰ハッシュ埋込 + u4×n パッキング窓 bloom");
    println!();
    println!("実装:");
    println!("  - 親 = Brace leaf, 子 = 内部の Stmt leaf");
    println!("  - 子 hash = bloom_ngram4(子.content) → 256bit を fold して 64bit");
    println!("  - 64bit を 16 nibble の hex 文字列として親 content に再埋込");
    println!("  - 親 fp = bloom( 再構築された親 content ) を NGRAM=4 byte もしくは u4×n nibble で取る");
    println!("  - 比較: E116Plain / NibWin(n) / RecHashByteN4 / RecHashNibN(n) for n in {{2,4,8,16}}");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let work = "artifacts/bitrag/experiment-122/work";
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

    // 親候補 (Brace で Stmt 子を 1 個以上持つ)
    let parents: Vec<usize> = (0..leaves.len()).filter(|&i| {
        leaves[i].kind == LeafKind::Brace && !child_indices_of(&leaves[i], &leaves).is_empty()
    }).collect();
    println!("親 (Stmt 子持ち Brace): {}", parents.len());
    let avg_children: f64 = if parents.is_empty() { 0.0 } else {
        parents.iter().map(|&i| child_indices_of(&leaves[i], &leaves).len()).sum::<usize>() as f64 / parents.len() as f64
    };
    println!("平均子数: {:.2}", avg_children);
    println!();

    // ---------- Part A: leaf top-1 検索 ----------
    println!("## Part A: 親 Brace leaf top-1 検索 (file-out, 全親 query)");
    println!();

    // 各 fp 種を precompute
    let kinds: Vec<(FpKind, &str)> = vec![
        (FpKind::E116Plain,         "E116Plain (基準)"),
        (FpKind::NibWin(4),         "NibWin(4) u4×4=16bit window"),
        (FpKind::NibWin(8),         "NibWin(8) u4×8=32bit window"),
        (FpKind::NibWin(16),        "NibWin(16) u4×16=64bit window"),
        (FpKind::RecHashByteN4,     "RecHash + byte NGRAM=4"),
        (FpKind::RecHashNibN(4),    "RecHash + u4×4"),
        (FpKind::RecHashNibN(8),    "RecHash + u4×8"),
        (FpKind::RecHashNibN(16),   "RecHash + u4×16"),
    ];

    let n_par = parents.len();
    println!("| 名前 | path-rate | same-parent-content | bits/leaf | ms/q |");
    println!("|------|-----------|---------------------|-----------|------|");
    let mut summary: Vec<(String, f64, f64, f64)> = Vec::new();
    for (kind, label) in &kinds {
        let child_lists: Vec<Vec<usize>> = parents.iter().map(|&pi| child_indices_of(&leaves[pi], &leaves)).collect();
        let fps: Vec<[u64; 4]> = parents.iter().enumerate()
            .map(|(idx, &pi)| fp_for(*kind, &leaves[pi], &child_lists[idx], &leaves)).collect();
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
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / n_par.max(1) as f64;
        let pr = if tot == 0 { 0.0 } else { phit as f64 / tot as f64 };
        let cr = if tot == 0 { 0.0 } else { chit as f64 / tot as f64 };
        println!("| {} | {:.3} | {:.3} | 256 | {:.2} |", label, pr, cr, ms);
        summary.push((label.to_string(), pr, cr, ms));
    }
    println!();

    // ---------- Part B: Brace 修復 + rustc verify ----------
    println!("## Part B: 親 Brace 修復 + rustc verify");
    println!();
    let n_trials = 30;
    let stride = (files.len() / n_trials.max(1)).max(1);
    let damage = b" INVALID_TOKEN_XYZ ".to_vec();

    println!("| 名前 | n | orig | broken | **repaired** |");
    println!("|------|---|------|--------|--------------|");
    let mut rep_summary: Vec<(String, usize, f64, f64, f64)> = Vec::new();
    for (kind, label) in &kinds {
        let child_lists: Vec<Vec<usize>> = parents.iter().map(|&pi| child_indices_of(&leaves[pi], &leaves)).collect();
        let fps: Vec<[u64; 4]> = parents.iter().enumerate()
            .map(|(idx, &pi)| fp_for(*kind, &leaves[pi], &child_lists[idx], &leaves)).collect();
        // index parents by file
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
            // orig
            let op_p = format!("{}/o_{}.rs", work, t);
            std::fs::write(&op_p, src).ok();
            let opass = rustc_ok(work, &op_p);
            let _ = std::fs::remove_file(&op_p);
            // broken
            let broken = splice_bytes(src, target.inner_lo, target.inner_hi, &damage);
            let bp_p = format!("{}/b_{}.rs", work, t);
            std::fs::write(&bp_p, &broken).ok();
            let bpass = rustc_ok(work, &bp_p);
            let _ = std::fs::remove_file(&bp_p);
            // repair: top-1 from this fp set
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
                let rp_p = format!("{}/r_{}.rs", work, t);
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
        println!("| {} | {} | {:.3} | {:.3} | **{:.3}** |", label, tot, f(op), f(bp), f(rp));
        rep_summary.push((label.to_string(), tot, f(op), f(bp), f(rp)));
    }
    println!();

    // ---------- Part C: 再帰埋込の情報量分析 ----------
    println!("## Part C: 再帰埋込による content 圧縮率 (parent 単位)");
    println!();
    let mut orig_lens = 0usize; let mut rec_lens = 0usize; let mut n_par_c = 0usize;
    for &pi in &parents {
        let p = &leaves[pi];
        let ch = child_indices_of(p, &leaves);
        if ch.is_empty() { continue; }
        let r = rebuild_with_child_hashes(p, &ch, &leaves);
        orig_lens += p.content.len();
        rec_lens += r.len();
        n_par_c += 1;
    }
    let avg_orig = if n_par_c == 0 { 0.0 } else { orig_lens as f64 / n_par_c as f64 };
    let avg_rec = if n_par_c == 0 { 0.0 } else { rec_lens as f64 / n_par_c as f64 };
    let ratio = if orig_lens == 0 { 0.0 } else { rec_lens as f64 / orig_lens as f64 };
    println!("| metric | value |");
    println!("|--------|-------|");
    println!("| 親数 (子持ち) | {} |", n_par_c);
    println!("| 元 content 平均長 | {:.1} byte |", avg_orig);
    println!("| 再構築 content 平均長 | {:.1} byte |", avg_rec);
    println!("| **圧縮率 (rec / orig)** | **{:.3}** |", ratio);
    println!();

    println!("=== E122-RECNIB-OUT-END ===");
    let _ = std::fs::remove_dir_all(work); std::fs::create_dir_all(work).ok();
    let _ = std::io::stdout().flush();
}
