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

// ---- E118: leaf-bracket 整合修復 + rustc verify ----

use std::process::Command;
use std::io::Write;

fn rng_step(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545F4914F6CDD1D)
}

fn rustc_check(work_dir: &str, file_path: &str) -> bool {
    // Use --crate-type lib to allow files without main(); --emit=metadata is fast
    let out_path = format!("{}/_check.rmeta", work_dir);
    let res = Command::new("rustc")
        .args(&[
            "--edition", "2021",
            "--crate-type", "lib",
            "--emit=metadata",
            "-A", "warnings",
            "-o", &out_path,
            file_path,
        ])
        .output();
    let _ = std::fs::remove_file(&out_path);
    match res {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn splice(src: &[u8], lo: usize, hi: usize, replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len() + replacement.len());
    out.extend_from_slice(&src[..lo]);
    out.extend_from_slice(replacement);
    out.extend_from_slice(&src[hi..]);
    out
}

fn run_repair_trial(
    sample_idx: usize,
    file_path: &std::path::Path,
    file_id: usize,
    src: &[u8],
    file_leaves: &[Leaf],
    corpus: &[Leaf],
    work_dir: &str,
    seed: u64,
    target_kinds: &[LeafKind],
) -> (bool, bool, bool, String, String) {
    // returns (orig_pass, broken_pass, repaired_pass, kind_label, note)
    // pick a random leaf of one of target_kinds with content len >= 4
    let candidates: Vec<&Leaf> = file_leaves.iter()
        .filter(|l| target_kinds.contains(&l.kind) && l.content.len() >= 4)
        .collect();
    if candidates.is_empty() {
        return (false, false, false, "NONE".to_string(), "no candidate leaf".to_string());
    }
    let mut s = seed.wrapping_add(sample_idx as u64);
    let pick = (rng_step(&mut s) as usize) % candidates.len();
    let target = candidates[pick];
    let kind_label = target.kind.label().to_string();

    // 1) original passes?
    let orig_path = format!("{}/orig_{}.rs", work_dir, sample_idx);
    let _ = std::fs::write(&orig_path, src);
    let orig_pass = rustc_check(work_dir, &orig_path);
    let _ = std::fs::remove_file(&orig_path);

    // 2) damage: replace inner content with " INVALID_TOKEN_XYZ "
    let damage = b" INVALID_TOKEN_XYZ ".to_vec();
    let broken = splice(src, target.inner_lo, target.inner_hi, &damage);
    let broken_path = format!("{}/broken_{}.rs", work_dir, sample_idx);
    let _ = std::fs::write(&broken_path, &broken);
    let broken_pass = rustc_check(work_dir, &broken_path);
    let _ = std::fs::remove_file(&broken_path);

    // 3) repair: search corpus for top-1 leaf with same kind, file-out
    let mut best: Option<(u32, &Leaf)> = None;
    for c in corpus {
        if c.file_id == file_id { continue; }
        if c.kind != target.kind { continue; }
        let s = total_score(&target.fp, &c.fp);
        if best.map_or(true, |(bs, _)| s > bs) {
            best = Some((s, c));
        }
    }
    let note;
    let repaired_pass = if let Some((_, replacement)) = best {
        // We need replacement.content but with placeholder bytes (0x00) replaced back
        // by something. For simplicity we use the trimmed content as-is but strip 0x00.
        let mut content: Vec<u8> = replacement.content.iter()
            .filter(|&&b| b != 0)
            .copied()
            .collect();
        // Stmt content already includes trailing ';' so for Stmt we need to NOT add anything.
        // Brace/Paren/Bracket: just inner bytes.
        // Wrap Stmt content correctly: when replacing a Stmt leaf, we replace from start..=;
        // so content already has ';' at end -- ok.
        // For non-Stmt, ensure there is at least one space padding.
        if target.kind != LeafKind::Stmt {
            let mut padded = Vec::with_capacity(content.len() + 2);
            padded.push(b' ');
            padded.extend_from_slice(&content);
            padded.push(b' ');
            content = padded;
        }
        let repaired = splice(src, target.inner_lo, target.inner_hi, &content);
        let rep_path = format!("{}/repaired_{}.rs", work_dir, sample_idx);
        let _ = std::fs::write(&rep_path, &repaired);
        let p = rustc_check(work_dir, &rep_path);
        if !p {
            // keep file for inspection on first few failures
            if sample_idx < 3 {
                note = format!("kept: {}", rep_path);
            } else {
                let _ = std::fs::remove_file(&rep_path);
                note = format!("repl_len={}", content.len());
            }
        } else {
            let _ = std::fs::remove_file(&rep_path);
            note = format!("repl_len={}", content.len());
        }
        p
    } else {
        note = "no replacement".to_string();
        false
    };

    (orig_pass, broken_pass, repaired_pass, kind_label, note)
}

fn main() {
    println!("=== E118-LEAF-REPAIR-OUT-START ===");
    println!("# E118: Leaf-bracket 整合修復 + rustc verify");
    println!();
    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let work_dir = "artifacts/bitrag/experiment-118/work";
    std::fs::create_dir_all(work_dir).ok();
    let files = list_rs(dir, 200);
    println!("コーパス: {} files from {}", files.len(), dir);
    println!();

    // Build full corpus of leaves with byte-ranges and full FPs
    let mut corpus: Vec<Leaf> = Vec::new();
    let mut per_file_leaves: Vec<Vec<Leaf>> = Vec::new();
    let mut sources: Vec<Vec<u8>> = Vec::new();
    for (fid, path) in files.iter().enumerate() {
        if let Ok(bytes) = std::fs::read(path) {
            let ls = extract_leaves(&bytes, fid);
            per_file_leaves.push(ls.clone());
            corpus.extend(ls);
            sources.push(bytes);
        } else {
            per_file_leaves.push(Vec::new());
            sources.push(Vec::new());
        }
    }
    println!("総 leaf 数: {}", corpus.len());
    println!();

    // Sample 30 trials, deterministic
    let n_trials = 30;
    let stride = files.len() / n_trials.max(1);

    // Run for two kind sets: (a) Stmt only, (b) Brace only
    for (label, kinds) in &[
        ("Stmt", vec![LeafKind::Stmt]),
        ("Brace", vec![LeafKind::Brace]),
        ("Paren", vec![LeafKind::Paren]),
    ] {
        println!("## 修復対象 = {} leaf", label);
        println!();
        println!("各試行: ファイル → 同 kind の leaf 1 個を破壊 (\" INVALID_TOKEN_XYZ \" 挿入)");
        println!("→ corpus から fingerprint top-1 (kind 固定、自ファイル除外) → 整合修復 → rustc check");
        println!();
        println!("| # | file | orig | broken | repaired | note |");
        println!("|---|------|------|--------|----------|------|");
        let mut orig_p = 0; let mut brk_p = 0; let mut rep_p = 0;
        let mut tot = 0;
        for t in 0..n_trials {
            let fi = (t * stride) % files.len();
            let fp = &files[fi];
            let src = &sources[fi];
            if src.is_empty() { continue; }
            let (op, bp, rp, kl, note) = run_repair_trial(
                t, fp, fi, src,
                &per_file_leaves[fi],
                &corpus,
                work_dir,
                0xC0FFEE_u64,
                kinds,
            );
            if kl == "NONE" { continue; }
            tot += 1;
            if op { orig_p += 1; }
            if bp { brk_p += 1; }
            if rp { rep_p += 1; }
            let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("?");
            let mark = |b: bool| if b { "✓" } else { "✗" };
            println!("| {} | {} | {} | {} | {} | {} |",
                t, fname, mark(op), mark(bp), mark(rp), note);
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        println!();
        println!("**集計 (n={})**", tot);
        println!("- orig pass:     {}/{} = {:.3}", orig_p, tot, f(orig_p));
        println!("- broken pass:   {}/{} = {:.3} (期待 ≈ 0)", brk_p, tot, f(brk_p));
        println!("- **repaired**:  {}/{} = **{:.3}**", rep_p, tot, f(rep_p));
        println!();
    }

    // cleanup
    let _ = std::fs::remove_dir_all(work_dir);
    std::fs::create_dir_all(work_dir).ok();
    println!("=== E118-LEAF-REPAIR-OUT-END ===");
    let _ = std::io::stdout().flush();
}
