// E162-qlen-sweep: XOR vs AND accuracy as query length increases
// Fixed: N=4, WORDS=1024, NSEG=8, K=7
// Sweep: qlen ∈ {40, 80, 160, 320}

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const K_OFFSETS: usize = 7;

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] & b[i]; } r
}
#[inline] fn bxor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] ^ b[i]; } r
}

#[inline] fn score_and(q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(q, s)) }
#[inline] fn score_xor(q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&bxor(q, s)) }

fn argmax_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate()
        .map(|(i, s)| (i, f(q, s)))
        .max_by_key(|&(_, sc)| sc)
        .map(|(i, _)| i).unwrap_or(0)
}
fn argmin_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate()
        .map(|(i, s)| (i, f(q, s)))
        .min_by_key(|&(_, sc)| sc)
        .map(|(i, _)| i).unwrap_or(0)
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n { return build_bitmap(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn hit_wrap(src_pos: usize, start: usize, end: usize, n: usize) -> bool {
    if end <= n { src_pos >= start && src_pos < end }
    else { src_pos >= start || src_pos < end - n }
}

struct SegInfo {
    segs: Vec<Bitmap>,
    starts: Vec<usize>,
    ends: Vec<usize>,
}
fn build_segs(chars: &[char], offset: usize) -> SegInfo {
    let n = chars.len(); let seg_w = n / NSEG;
    let mut starts = vec![]; let mut ends = vec![]; let mut segs = vec![];
    for i in 0..NSEG {
        let s = (offset + i * seg_w) % n;
        let elen = if i == NSEG-1 { n - i*seg_w } else { seg_w };
        starts.push(s); ends.push(s + elen);
        segs.push(build_bitmap_wrap(chars, s, s + elen));
    }
    SegInfo { segs, starts, ends }
}

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w>>7, seg_w>>6, seg_w>>5, seg_w>>4, seg_w>>3, seg_w>>2]
}

fn read_repo(repo: &str) -> String {
    let dir = format!("/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus/{}", repo);
    let mut s = String::new();
    let mut entries: Vec<_> = fs::read_dir(&dir).unwrap()
        .filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
        }
    }
    s
}

fn run_sweep(chars: &[char], qlen: usize) -> (f64, f64, f64, f64) {
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    let all_segs: Vec<SegInfo> = offsets.iter().map(|&off| build_segs(chars, off)).collect();

    let half = qlen / 2;
    let mut queries: Vec<(usize, String)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..2 {
            let center = (2*i+1)*n/(2*NSEG);
            let off = j * 31;
            let s = center.saturating_sub(half).saturating_add(off).min(n.saturating_sub(qlen));
            let e = (s + qlen).min(n);
            if e > s + N { queries.push(((s+e)/2, chars[s..e].iter().collect())); }
        }
    }
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1;

    let mut hits_and = [0u32; K_OFFSETS];
    let mut hits_xor = [0u32; K_OFFSETS];
    let mut per_q_and = vec![0u32; queries.len()];
    let mut per_q_xor = vec![0u32; queries.len()];

    for (qi, (src_pos, q)) in queries.iter().enumerate() {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        for (k, si) in all_segs.iter().enumerate() {
            let pred_and = argmax_score(&si.segs, &qbm, score_and);
            let pred_xor = argmin_score(&si.segs, &qbm, score_xor);
            if hit_wrap(*src_pos, si.starts[pred_and], si.ends[pred_and], n) {
                hits_and[k] += 1; per_q_and[qi] += 1;
            }
            if hit_wrap(*src_pos, si.starts[pred_xor], si.ends[pred_xor], n) {
                hits_xor[k] += 1; per_q_xor[qi] += 1;
            }
        }
    }

    let mut maj_and = 0u32; let mut maj_xor = 0u32;
    for qi in 0..queries.len() {
        if per_q_and[qi] as usize >= majority { maj_and += 1; }
        if per_q_xor[qi] as usize >= majority { maj_xor += 1; }
    }

    let avg_and = hits_and.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let avg_xor = hits_xor.iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
    let maj_and_pct = 100.0 * maj_and as f64 / total as f64;
    let maj_xor_pct = 100.0 * maj_xor as f64 / total as f64;

    (avg_and, avg_xor, maj_and_pct, maj_xor_pct)
}

fn main() {
    println!("=== E162-qlen-sweep-OUT-START ===\n");
    println!("Config: N={}, WORDS={} ({}bit), NSEG={}, K={}", N, WORDS, WORDS*64, NSEG, K_OFFSETS);

    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut corpus = String::new();
    println!("\n─── Corpus ───");
    for r in &repos {
        let t = read_repo(r);
        println!("  {:<12} chars={}", r, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    println!("  total={} seg_w={}\n", n, seg_w);

    let qlens: &[usize] = &[40, 80, 160, 320];

    println!("─── Query Length Sweep (N=4 fixed) ───");
    println!("  {:>6} │ {:>8} {:>8} │ {:>8} {:>8}",
        "qlen", "AND_avg", "XOR_avg", "AND_maj", "XOR_maj");
    println!("  ───────┼─────────────────┼─────────────────");

    let mut results: Vec<(usize, f64, f64, f64, f64)> = Vec::new();

    for &qlen in qlens {
        let (avg_and, avg_xor, maj_and, maj_xor) = run_sweep(&chars, qlen);
        println!("  {:>6} │ {:>7.1}% {:>7.1}% │ {:>7.1}% {:>7.1}%",
            qlen, avg_and, avg_xor, maj_and, maj_xor);
        results.push((qlen, avg_and, avg_xor, maj_and, maj_xor));
    }

    println!("\n─── XOR Gap vs AND (majority accuracy) ───");
    println!("  {:>6} │ {:>8} │ {:>8} │ {:>+8}", "qlen", "AND_maj%", "XOR_maj%", "gap");
    for &(qlen, _, _, maj_and, maj_xor) in &results {
        let gap = maj_xor - maj_and;
        println!("  {:>6} │ {:>7.1}% │ {:>7.1}% │ {:>+7.1}%", qlen, maj_and, maj_xor, gap);
    }

    println!("\n─── Density Info (avg set bits in query bitmap) ───");
    println!("  qlen  │ approx_ngrams │ density(%)");
    for &qlen in qlens {
        let approx = qlen.saturating_sub(N - 1);
        let density_pct = (1.0 - (-(approx as f64) / (WORDS*64) as f64).exp()) * 100.0;
        println!("  {:>6} │ {:>13} │ {:>7.2}%", qlen, approx, density_pct);
    }

    println!("\n=== E162-qlen-sweep-OUT-END ===");

    let out = {
        let mut s = String::new();
        s.push_str("=== E162-qlen-sweep ===\n\n");
        s.push_str(&format!("Config: N={}, WORDS={} ({}bit), NSEG={}, K={}\n\n", N, WORDS, WORDS*64, NSEG, K_OFFSETS));
        s.push_str("Query Length Sweep (N=4 fixed)\n");
        s.push_str(&format!("  {:>6} | {:>8} {:>8} | {:>8} {:>8}\n", "qlen","AND_avg","XOR_avg","AND_maj","XOR_maj"));
        s.push_str("  -------+-----------------+-----------------\n");
        for &(qlen, avg_and, avg_xor, maj_and, maj_xor) in &results {
            s.push_str(&format!("  {:>6} | {:>7.1}% {:>7.1}% | {:>7.1}% {:>7.1}%\n",
                qlen, avg_and, avg_xor, maj_and, maj_xor));
        }
        s.push_str("\nXOR Gap vs AND (majority accuracy)\n");
        s.push_str(&format!("  {:>6} | {:>8} | {:>8} | {:>+8}\n","qlen","AND_maj%","XOR_maj%","gap"));
        for &(qlen, _, _, maj_and, maj_xor) in &results {
            let gap = maj_xor - maj_and;
            s.push_str(&format!("  {:>6} | {:>7.1}% | {:>7.1}% | {:>+7.1}%\n", qlen, maj_and, maj_xor, gap));
        }
        s
    };
    fs::write("results/result.txt", &out).expect("write results");
}
