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

fn main() {
    println!("=== E117-LEAF-OUT-START ===");
    println!("# E117: Leaf 単位の 1024 bit fingerprint (Brace/Paren/Bracket/Stmt × 4 帯)");
    println!();
    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs(dir, 200);
    println!("コーパス: {} files from {}", files.len(), dir);
    println!();

    let mut leaves: Vec<Leaf> = Vec::new();
    for (fid, path) in files.iter().enumerate() {
        if let Ok(bytes) = fs::read(path) {
            let mut ls = extract_leaves(&bytes, fid);
            leaves.append(&mut ls);
        }
    }

    // basic stats per kind
    println!("## Leaf 件数・平均長 (per kind)");
    println!();
    println!("| Kind | count | avg_len | max_len | avg_depth |");
    println!("|------|-------|---------|---------|-----------|");
    for k in [LeafKind::Brace, LeafKind::Paren, LeafKind::Bracket, LeafKind::Stmt] {
        let sub: Vec<&Leaf> = leaves.iter().filter(|l| l.kind == k).collect();
        let n = sub.len();
        if n == 0 {
            println!("| {} | 0 | - | - | - |", k.label());
            continue;
        }
        let avg = sub.iter().map(|l| l.content.len()).sum::<usize>() / n;
        let mx = sub.iter().map(|l| l.content.len()).max().unwrap();
        let ad = sub.iter().map(|l| l.depth as usize).sum::<usize>() as f64 / n as f64;
        println!("| {} | {} | {} | {} | {:.2} |", k.label(), n, avg, mx, ad);
    }
    println!();

    // round-trip: for each leaf, find top-1 nearest among all OTHER leaves
    // (excluding leaves from same file to avoid trivial self-match).
    // Measure: kind-match rate, parent-path-suffix match rate (k-last), depth diff.
    println!("## Round-trip top-1 検索 (file-out, leaf-out 自分自身除く)");
    println!();
    println!("計測: 各 leaf について、同じファイル由来の leaf を除外した top-1 を検索");
    println!();

    // Sample to keep runtime bounded
    let sample_n = leaves.len().min(2000);
    let stride = (leaves.len() / sample_n.max(1)).max(1);
    let mut indices: Vec<usize> = (0..leaves.len()).step_by(stride).take(sample_n).collect();
    if indices.is_empty() { indices.push(0); }

    let mut total = 0usize;
    let mut kind_hits = 0usize;
    let mut parent_kind_hits = 0usize; // last parent kind
    let mut path_full_hits = 0usize;   // full path equal
    let mut depth_diff_sum: i64 = 0;
    let mut per_kind: [(usize, usize); 4] = [(0,0); 4]; // (count, kind_hits)

    for &qi in &indices {
        let q = &leaves[qi];
        let mut best: Option<(u32, usize)> = None;
        for (ci, c) in leaves.iter().enumerate() {
            if c.file_id == q.file_id { continue; }
            let s = total_score(&q.fp, &c.fp);
            if best.map_or(true, |(bs, _)| s > bs) {
                best = Some((s, ci));
            }
        }
        if let Some((_, ci)) = best {
            let c = &leaves[ci];
            total += 1;
            per_kind[q.kind.idx()].0 += 1;
            if c.kind == q.kind {
                kind_hits += 1;
                per_kind[q.kind.idx()].1 += 1;
            }
            // parent kind = last of parent_path
            let qpk = q.parent_path.last().copied();
            let cpk = c.parent_path.last().copied();
            if qpk == cpk { parent_kind_hits += 1; }
            if q.parent_path == c.parent_path { path_full_hits += 1; }
            depth_diff_sum += (q.depth as i64 - c.depth as i64).abs();
        }
    }

    println!("- サンプル数: {}", total);
    if total > 0 {
        println!("- **kind 一致率**: {}/{} = **{:.3}**", kind_hits, total, kind_hits as f64 / total as f64);
        println!("- **直接親 kind 一致率**: {}/{} = **{:.3}**", parent_kind_hits, total, parent_kind_hits as f64 / total as f64);
        println!("- **完全 path 一致率**: {}/{} = **{:.3}**", path_full_hits, total, path_full_hits as f64 / total as f64);
        println!("- **平均 depth 差**: {:.3}", depth_diff_sum as f64 / total as f64);
    }
    println!();
    println!("### kind 別 top-1 一致率");
    println!();
    println!("| Kind | sampled | kind-hits | rate |");
    println!("|------|---------|-----------|------|");
    for k in [LeafKind::Brace, LeafKind::Paren, LeafKind::Bracket, LeafKind::Stmt] {
        let (n, h) = per_kind[k.idx()];
        let r = if n == 0 { 0.0 } else { h as f64 / n as f64 };
        println!("| {} | {} | {} | {:.3} |", k.label(), n, h, r);
    }
    println!();

    // ---- band-only ablation ----
    println!("## 帯ごとの ablation (各帯1つだけで top-1 検索)");
    println!();
    println!("| 帯 | 用途 | kind-hits | rate |");
    println!("|----|------|-----------|------|");
    let band_label = ["content (bits 0..256)", "child (256..512)", "path (512..768)", "ops/struct (768..1024)"];
    for band in 0..4 {
        let mut hits = 0usize; let mut tot = 0usize;
        for &qi in &indices {
            let q = &leaves[qi];
            let mut best: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q.file_id { continue; }
                let bs = score_bands(&q.fp, &c.fp);
                let s = bs[band];
                if best.map_or(true, |(prev, _)| s > prev) {
                    best = Some((s, ci));
                }
            }
            if let Some((_, ci)) = best {
                tot += 1;
                if leaves[ci].kind == q.kind { hits += 1; }
            }
        }
        let r = if tot == 0 { 0.0 } else { hits as f64 / tot as f64 };
        println!("| {} | {} | {} | {:.3} |", band, band_label[band], hits, r);
    }
    println!();

    // ---- Part 2: kind-fixed search ablation ----
    println!("## Part 2: kind 固定検索 (同 kind に絞った top-1)");
    println!();
    println!("評価軸: 完全 path 一致率 / 平均 depth 差 (kind は固定なので 1.0 自明)");
    println!();
    println!("| 帯 (kind 固定) | path-hits | path-rate | avg depth diff |");
    println!("|----------------|-----------|-----------|----------------|");
    let band_names = ["all 4 帯", "0:content", "1:child", "2:path", "3:ops/struct"];
    for sel in 0..5 {
        let mut path_hits = 0usize;
        let mut depth_sum: i64 = 0;
        let mut tot = 0usize;
        for &qi in &indices {
            let q = &leaves[qi];
            let mut best: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q.file_id { continue; }
                if c.kind != q.kind { continue; } // kind 固定
                let s = if sel == 0 {
                    total_score(&q.fp, &c.fp)
                } else {
                    let bs = score_bands(&q.fp, &c.fp);
                    bs[sel - 1]
                };
                if best.map_or(true, |(prev, _)| s > prev) {
                    best = Some((s, ci));
                }
            }
            if let Some((_, ci)) = best {
                let c = &leaves[ci];
                tot += 1;
                if q.parent_path == c.parent_path { path_hits += 1; }
                depth_sum += (q.depth as i64 - c.depth as i64).abs();
            }
        }
        let pr = if tot == 0 { 0.0 } else { path_hits as f64 / tot as f64 };
        let dd = if tot == 0 { 0.0 } else { depth_sum as f64 / tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} |", band_names[sel], path_hits, pr, dd);
    }
    println!();

    // ---- Part 3: NGRAM sweep × leaf (kind-fixed, full 4-band) ----
    println!("## Part 3: NGRAM スイープ × leaf (kind 固定、全 4 帯使用)");
    println!();
    println!("band 0 (content bloom) の NGRAM を変えて再計算、他帯はそのまま");
    println!();
    println!("| NGRAM | path-hits | path-rate | avg depth diff |");
    println!("|-------|-----------|-----------|----------------|");
    for &ng in NGRAM_SWEEP {
        recompute_band0(&mut leaves, ng);
        let mut path_hits = 0usize;
        let mut depth_sum: i64 = 0;
        let mut tot = 0usize;
        for &qi in &indices {
            let q_fp = leaves[qi].fp;
            let q_kind = leaves[qi].kind;
            let q_path = leaves[qi].parent_path.clone();
            let q_depth = leaves[qi].depth;
            let q_file = leaves[qi].file_id;
            let mut best: Option<(u32, usize)> = None;
            for (ci, c) in leaves.iter().enumerate() {
                if c.file_id == q_file { continue; }
                if c.kind != q_kind { continue; }
                let s = total_score(&q_fp, &c.fp);
                if best.map_or(true, |(prev, _)| s > prev) {
                    best = Some((s, ci));
                }
            }
            if let Some((_, ci)) = best {
                let c = &leaves[ci];
                tot += 1;
                if q_path == c.parent_path { path_hits += 1; }
                depth_sum += (q_depth as i64 - c.depth as i64).abs();
            }
        }
        let pr = if tot == 0 { 0.0 } else { path_hits as f64 / tot as f64 };
        let dd = if tot == 0 { 0.0 } else { depth_sum as f64 / tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} |", ng, path_hits, pr, dd);
    }
    // restore default NGRAM
    recompute_band0(&mut leaves, NGRAM);
    println!();

    println!("=== E117-LEAF-OUT-END ===");
}
