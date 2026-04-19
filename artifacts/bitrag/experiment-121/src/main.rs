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

// ---- E121: NGRAM=4 dual hash bloom を 4 象限化 → 1024bit (4 帯) ----
//
// 仮説: E116 (NGRAM=4 + 2 hash, 256bit) を 4 帯に拡張すれば情報密度が増し、
//       単独 hash でも E117 4 帯 (1024bit, 構造込み) に肉薄できるか?
//
// 比較:
//   E116    : NGRAM=4 dual hash 256bit  (基準、E120 で kind 0.794)
//   E121-A : NGRAM={2,4,8,16} 各 256bit を 4 帯に並べる (多解像度 1024bit)
//   E121-B : NGRAM=4 で hash family を 4 つ (異なる primer/rotate) 各 256bit (4 hash 1024bit)
//   E121-C : 上記 A + B の混合 (NGRAM=4 で 2 帯, NGRAM=8/16 で 2 帯)
//
// 各 hash で leaf top-1 検索 + Brace 修復 + rustc check

use std::process::Command as Cmd;
use std::io::Write as IoWr;
use std::time::Instant;

const FNV_OFF: u64 = 0xcbf29ce484222325;
const FNV_PR:  u64 = 0x100000001b3;
const PRIMERS: [(u64, u64); 4] = [
    (0xcbf29ce484222325, 0x100000001b3),       // FNV-1a
    (0x9e3779b97f4a7c15, 0xbf58476d1ce4e5b9),  // splitmix variant
    (0xc6bc279692b5c323, 0x94d049bb133111eb),  // Murmur-ish
    (0xff51afd7ed558ccd, 0xc4ceb9fe1a85ec53),  // mix64 constants
];

fn ngram_bloom_into(c: &[u8], words: &mut [u64; 4], ngram: usize, primer_idx: usize) {
    if c.len() < ngram { return; }
    let (p1, p2) = PRIMERS[primer_idx % 4];
    for w in c.windows(ngram) {
        let mut h1: u64 = p1;
        for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(p2); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            words[bit / 64] |= 1u64 << (bit % 64);
        }
    }
}

// E116 baseline: NGRAM=4, 256bit
fn fp_e116(c: &[u8]) -> [u64; 4] {
    let mut w = [0u64; 4];
    ngram_bloom_into(c, &mut w, 4, 0);
    w
}

// E121-A: 4 帯 × NGRAM={2,4,8,16}, 1024bit
fn fp_e121a(c: &[u8]) -> [u64; 16] {
    let mut fp = [0u64; 16];
    let ngrams = [2, 4, 8, 16];
    for (i, &n) in ngrams.iter().enumerate() {
        let mut w = [0u64; 4];
        ngram_bloom_into(c, &mut w, n, 0);
        for k in 0..4 { fp[i*4 + k] = w[k]; }
    }
    fp
}

// E121-B: 4 帯 × 同じ NGRAM=4 で異なる hash family, 1024bit
fn fp_e121b(c: &[u8]) -> [u64; 16] {
    let mut fp = [0u64; 16];
    for primer in 0..4 {
        let mut w = [0u64; 4];
        ngram_bloom_into(c, &mut w, 4, primer);
        for k in 0..4 { fp[primer*4 + k] = w[k]; }
    }
    fp
}

// E121-C: 混合 (NGRAM=4 で 2 帯異なる primer, NGRAM=8 1帯, NGRAM=16 1帯)
fn fp_e121c(c: &[u8]) -> [u64; 16] {
    let mut fp = [0u64; 16];
    let specs: [(usize, usize); 4] = [(4, 0), (4, 1), (8, 0), (16, 0)];
    for (i, &(n, p)) in specs.iter().enumerate() {
        let mut w = [0u64; 4];
        ngram_bloom_into(c, &mut w, n, p);
        for k in 0..4 { fp[i*4 + k] = w[k]; }
    }
    fp
}

fn score256(a: &[u64; 4], b: &[u64; 4]) -> u32 {
    let mut s = 0u32; for k in 0..4 { s += (!(a[k] ^ b[k])).count_ones(); } s
}
fn score1024(a: &[u64; 16], b: &[u64; 16]) -> u32 {
    let mut s = 0u32; for k in 0..16 { s += (!(a[k] ^ b[k])).count_ones(); } s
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

fn main() {
    println!("=== E121-QUAD-OUT-START ===");
    println!("# E121: NGRAM=4 + dual hash bloom を 4 象限化 → 1024bit");
    println!();
    println!("仮説: E116 (256bit) を 1024bit (4 帯) に拡張する 3 通り:");
    println!("  - **A**: NGRAM={{2,4,8,16}} 多解像度 各 256bit");
    println!("  - **B**: NGRAM=4 で 4 つの異なる hash primer 各 256bit");
    println!("  - **C**: 混合 (NGRAM=4×2 primer + NGRAM=8 + NGRAM=16)");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let work = "artifacts/bitrag/experiment-121/work";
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
    println!();

    // ---------- Part A: top-1 検索ベンチ ----------
    println!("## Part A: leaf top-1 検索 (file-out, 800 query)");
    println!();
    let n = leaves.len();
    let sample = n.min(800);
    let stride = (n / sample.max(1)).max(1);
    let qs: Vec<usize> = (0..n).step_by(stride).take(sample).collect();

    // precompute fps
    let fp_116: Vec<[u64; 4]>   = leaves.iter().map(|l| fp_e116(&l.content)).collect();
    let fp_a:   Vec<[u64; 16]>  = leaves.iter().map(|l| fp_e121a(&l.content)).collect();
    let fp_b:   Vec<[u64; 16]>  = leaves.iter().map(|l| fp_e121b(&l.content)).collect();
    let fp_c:   Vec<[u64; 16]>  = leaves.iter().map(|l| fp_e121c(&l.content)).collect();

    println!("| 名前 | bits | kind-rate | path-rate | same-kind-path | ms/q |");
    println!("|------|------|-----------|-----------|----------------|------|");

    // helper
    let run256 = |fps: &Vec<[u64;4]>| -> (f64, f64, f64, f64) {
        let mut khit = 0; let mut phit = 0; let mut skp = 0; let mut skt = 0;
        let t0 = Instant::now();
        for &qi in &qs {
            let q = &leaves[qi]; let qr = &fps[qi];
            let mut best: Option<(u32, usize)> = None;
            let mut bsk: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q.file_id { continue; }
                let s = score256(qr, &fps[ci]);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
                if c.kind == q.kind && bsk.map_or(true, |(b, _)| s > b) { bsk = Some((s, ci)); }
            }
            if let Some((_, ci)) = best {
                if leaves[ci].kind == q.kind { khit += 1; }
                if leaves[ci].parent_path == q.parent_path { phit += 1; }
            }
            if let Some((_, ci)) = bsk { skt += 1; if leaves[ci].parent_path == q.parent_path { skp += 1; } }
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / qs.len() as f64;
        (khit as f64 / qs.len() as f64, phit as f64 / qs.len() as f64,
         if skt == 0 { 0.0 } else { skp as f64 / skt as f64 }, ms)
    };
    let run1024 = |fps: &Vec<[u64;16]>| -> (f64, f64, f64, f64) {
        let mut khit = 0; let mut phit = 0; let mut skp = 0; let mut skt = 0;
        let t0 = Instant::now();
        for &qi in &qs {
            let q = &leaves[qi]; let qr = &fps[qi];
            let mut best: Option<(u32, usize)> = None;
            let mut bsk: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q.file_id { continue; }
                let s = score1024(qr, &fps[ci]);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
                if c.kind == q.kind && bsk.map_or(true, |(b, _)| s > b) { bsk = Some((s, ci)); }
            }
            if let Some((_, ci)) = best {
                if leaves[ci].kind == q.kind { khit += 1; }
                if leaves[ci].parent_path == q.parent_path { phit += 1; }
            }
            if let Some((_, ci)) = bsk { skt += 1; if leaves[ci].parent_path == q.parent_path { skp += 1; } }
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / qs.len() as f64;
        (khit as f64 / qs.len() as f64, phit as f64 / qs.len() as f64,
         if skt == 0 { 0.0 } else { skp as f64 / skt as f64 }, ms)
    };

    let r116 = run256(&fp_116);
    let ra = run1024(&fp_a);
    let rb = run1024(&fp_b);
    let rc = run1024(&fp_c);

    println!("| E116 (基準)     |  256 | {:.3} | {:.3} | {:.3} | {:.2} |", r116.0, r116.1, r116.2, r116.3);
    println!("| E121-A NGRAM多解 | 1024 | {:.3} | {:.3} | {:.3} | {:.2} |", ra.0, ra.1, ra.2, ra.3);
    println!("| E121-B 4primer  | 1024 | {:.3} | {:.3} | {:.3} | {:.2} |", rb.0, rb.1, rb.2, rb.3);
    println!("| E121-C 混合     | 1024 | {:.3} | {:.3} | {:.3} | {:.2} |", rc.0, rc.1, rc.2, rc.3);
    println!();

    // ---------- Part B: Brace 修復 + rustc verify ----------
    println!("## Part B: Brace leaf 修復 + rustc verify (E118 と同条件)");
    println!();
    let n_trials = 30;
    let stride2 = (files.len() / n_trials.max(1)).max(1);
    let damage = b" INVALID_TOKEN_XYZ ".to_vec();

    let mut results: Vec<(String, usize, usize, usize, usize)> = Vec::new(); // (label, n, orig, broken, repaired)

    let trial_repair = |label: &str,
                        get_score: &dyn Fn(usize, usize) -> u32| -> (usize, usize, usize, usize) {
        let mut tot=0; let mut op=0; let mut bp=0; let mut rp=0;
        for t in 0..n_trials {
            let fi = (t * stride2) % files.len();
            let src = &sources[fi];
            if src.is_empty() { continue; }
            // pick brace leaf in this file
            let cands: Vec<&Leaf> = per_file[fi].iter().filter(|l| l.kind == LeafKind::Brace && l.content.len() >= 4).collect();
            if cands.is_empty() { continue; }
            let mut s = 0xC0FFEE_u64.wrapping_add(t as u64);
            let pick = (rng(&mut s) as usize) % cands.len();
            let target = cands[pick];
            // find target index in global leaves
            let qi = leaves.iter().position(|l| l.file_id == fi && l.inner_lo == target.inner_lo && l.inner_hi == target.inner_hi).unwrap_or(0);
            // orig
            let op_p = format!("{}/o_{}_{}.rs", work, label, t);
            std::fs::write(&op_p, src).ok();
            let opass = rustc_ok(work, &op_p);
            let _ = std::fs::remove_file(&op_p);
            // broken
            let broken = splice_bytes(src, target.inner_lo, target.inner_hi, &damage);
            let bp_p = format!("{}/b_{}_{}.rs", work, label, t);
            std::fs::write(&bp_p, &broken).ok();
            let bpass = rustc_ok(work, &bp_p);
            let _ = std::fs::remove_file(&bp_p);
            // repair: top-1 same-kind, file-out, score from passed function
            let mut best: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == fi { continue; }
                if c.kind != LeafKind::Brace { continue; }
                let sc = get_score(qi, ci);
                if best.map_or(true, |(b, _)| sc > b) { best = Some((sc, ci)); }
            }
            let rpass = if let Some((_, ci)) = best {
                let mut content: Vec<u8> = leaves[ci].content.iter().filter(|&&b| b != 0).copied().collect();
                let mut padded = Vec::with_capacity(content.len()+2);
                padded.push(b' '); padded.append(&mut content); padded.push(b' ');
                let repaired = splice_bytes(src, target.inner_lo, target.inner_hi, &padded);
                let rp_p = format!("{}/r_{}_{}.rs", work, label, t);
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
        (tot, op, bp, rp)
    };

    let (n0, op0, bp0, rp0) = trial_repair("116", &|qi, ci| score256(&fp_116[qi], &fp_116[ci]));
    let (na, opa, bpa, rpa) = trial_repair("a",   &|qi, ci| score1024(&fp_a[qi],   &fp_a[ci]));
    let (nb, opb, bpb, rpb) = trial_repair("b",   &|qi, ci| score1024(&fp_b[qi],   &fp_b[ci]));
    let (nc, opc, bpc, rpc) = trial_repair("c",   &|qi, ci| score1024(&fp_c[qi],   &fp_c[ci]));
    results.push(("E116".into(), n0, op0, bp0, rp0));
    results.push(("E121-A NGRAM多解".into(), na, opa, bpa, rpa));
    results.push(("E121-B 4primer".into(),   nb, opb, bpb, rpb));
    results.push(("E121-C 混合".into(),      nc, opc, bpc, rpc));

    println!("| 名前 | n | orig | broken | **repaired** |");
    println!("|------|---|------|--------|--------------|");
    for (lab, n, o, b, r) in &results {
        let f = |x: usize| if *n == 0 { 0.0 } else { x as f64 / *n as f64 };
        println!("| {} | {} | {:.3} | {:.3} | **{:.3}** |", lab, n, f(*o), f(*b), f(*r));
    }
    println!();
    let _ = std::fs::remove_dir_all(work); std::fs::create_dir_all(work).ok();
    println!("=== E121-QUAD-OUT-END ===");
    let _ = std::io::stdout().flush();
}
