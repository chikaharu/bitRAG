// E176d: ノイズに強いタグ bit 多重符号化 (k-of-M)
//
// 目的: E176b の 1-of-N 直交タグを w-of-M 冗長符号 (random sparse code) に
//       拡張し, ノイズ耐性 (n-gram bit, タグ bit-flip) の改善を測る。
//
// 構成:
//   doc[i] には V 部分の n-gram bitmap に加え, タグ領域 V..V+M に
//   ランダムに weight w 本の bit (=「コードワード c_i」) を立てる。
//   入力 b' = OR_{g∈S} c_g (+ノイズ).
//
// 評価:
//   1. (M, w) スイープでコードワードの最小 Hamming 距離を測定
//   2. 単独 / k 組合せ recall (ノイズなし)
//   3. n-gram ノイズ density スイープでの top-k=S 率
//   4. タグ領域の bit-flip 数 (0,1,2,3) スイープでの top-k=S 率
//   5. 軸拡張コスト V'-V = M と耐性のトレードオフ表
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit (n-gram 部分)
const NDOC: usize = 16;
const M_MAX: usize = 256;          // 評価する最大タグ幅
const WORDS_EXT: usize = WORDS + (M_MAX + 63) / 64;
const V_EXT: usize = WORDS_EXT * 64;

type Bitmap = [u64; WORDS];
type BitmapExt = [u64; WORDS_EXT];

#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_ext(b: &BitmapExt) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop_ext(a: &BitmapExt, b: &BitmapExt) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS_EXT { s += (a[w] & b[w]).count_ones(); }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM { set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM])); }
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
fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC).map(|i| {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ── 拡張ビットマップ (n-gram + タグ) ───────────────
#[inline] fn embed_ngram(d: &Bitmap) -> BitmapExt {
    let mut o = [0u64; WORDS_EXT];
    o[..WORDS].copy_from_slice(d);
    o
}
#[inline] fn set_tag_bit(b: &mut BitmapExt, m: usize, idx: usize) {
    debug_assert!(idx < m);
    let pos = V + idx;
    b[pos >> 6] |= 1u64 << (pos & 63);
}
#[inline] fn flip_tag_bit(b: &mut BitmapExt, m: usize, idx: usize) {
    debug_assert!(idx < m);
    let pos = V + idx;
    b[pos >> 6] ^= 1u64 << (pos & 63);
}

// ── LFSR-like Rng ─────────────────────────────────
struct Rng { s: u64 }
impl Rng {
    fn new(seed: u64) -> Self { Rng { s: seed.wrapping_add(0x9e3779b97f4a7c15) } }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn rand_range(&mut self, n: u64) -> u64 { self.next() % n }
}

// ── ランダム w-of-M コード生成 ─────────────────────
// 各 doc に重み w のランダム部分集合を割り当て (重複 bit は再抽選)
fn gen_codes(m: usize, w: usize, seed: u64) -> Vec<Vec<usize>> {
    // 直交ベースライン: M >= NDOC かつ w==1 のとき, doc i → slot i (= E176b と同等)
    if w == 1 && m >= NDOC {
        return (0..NDOC).map(|i| vec![i]).collect();
    }
    let mut rng = Rng::new(seed);
    let mut codes: Vec<Vec<usize>> = Vec::with_capacity(NDOC);
    for _ in 0..NDOC {
        let mut bits: Vec<usize> = (0..m).collect();
        // Fisher-Yates shuffle で先頭 w 本を採用
        for i in 0..w {
            let j = i + (rng.rand_range((m - i) as u64) as usize);
            bits.swap(i, j);
        }
        let mut cw: Vec<usize> = bits.into_iter().take(w).collect();
        cw.sort();
        codes.push(cw);
    }
    codes
}

fn hamming(a: &[usize], b: &[usize]) -> usize {
    // |a Δ b| (a, b は sorted)
    let mut i = 0; let mut j = 0; let mut sym = 0;
    while i < a.len() && j < b.len() {
        if a[i] == b[j] { i += 1; j += 1; }
        else if a[i] < b[j] { sym += 1; i += 1; }
        else { sym += 1; j += 1; }
    }
    sym + (a.len() - i) + (b.len() - j)
}

fn min_pairwise_hamming(codes: &[Vec<usize>]) -> (usize, usize, usize) {
    // returns (min_d, max_overlap, avg_overlap*100)
    let mut min_d = usize::MAX;
    let mut max_ov = 0usize;
    let mut sum_ov = 0usize;
    let mut pairs = 0usize;
    let w = codes[0].len();
    for i in 0..codes.len() {
        for j in (i + 1)..codes.len() {
            let d = hamming(&codes[i], &codes[j]);
            let ov = w - d / 2; // |a∩b| = (|a|+|b|-|aΔb|)/2 = w - d/2
            if d < min_d { min_d = d; }
            if ov > max_ov { max_ov = ov; }
            sum_ov += ov; pairs += 1;
        }
    }
    let avg_ov_x100 = sum_ov * 100 / pairs.max(1);
    (min_d, max_ov, avg_ov_x100)
}

// 拡張 doc bitmap (n-gram + コードワード)
fn build_docs_ext(docs: &[Bitmap], codes: &[Vec<usize>], m: usize) -> Vec<BitmapExt> {
    (0..NDOC).map(|i| {
        let mut e = embed_ngram(&docs[i]);
        for &b in &codes[i] { set_tag_bit(&mut e, m, b); }
        e
    }).collect()
}

// 入力 b' = OR_{g∈S} c_g
fn input_or_codes(s: &[usize], codes: &[Vec<usize>], m: usize) -> BitmapExt {
    let mut b = [0u64; WORDS_EXT];
    for &g in s {
        for &bit in &codes[g] { set_tag_bit(&mut b, m, bit); }
    }
    b
}

fn score(docs_ext: &[BitmapExt], b: &BitmapExt) -> Vec<i64> {
    (0..NDOC).map(|i| and_pop_ext(&docs_ext[i], b) as i64).collect()
}
fn topk(s: &[i64], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..NDOC).collect();
    idx.sort_by(|&a, &b| s[b].cmp(&s[a]).then(a.cmp(&b)));
    idx.truncate(k);
    idx
}

// n-gram 部分 (V bit) にランダム bit を density 比率で立てる
fn add_ngram_noise(b: &mut BitmapExt, density_per_million: u64, rng: &mut Rng) -> u32 {
    let mut added = 0u32;
    for w in 0..WORDS {
        for bit in 0..64 {
            if rng.rand_range(1_000_000) < density_per_million {
                let mask = 1u64 << bit;
                if (b[w] & mask) == 0 { added += 1; }
                b[w] |= mask;
            }
        }
    }
    added
}

// タグ領域内でランダムに n_flip 本の bit を反転
fn flip_tag_noise(b: &mut BitmapExt, m: usize, n_flip: usize, rng: &mut Rng) {
    if n_flip == 0 || m == 0 { return; }
    // 重複なし抽出
    let mut chosen: Vec<usize> = Vec::with_capacity(n_flip);
    let mut tries = 0;
    while chosen.len() < n_flip && tries < n_flip * 16 {
        let idx = rng.rand_range(m as u64) as usize;
        if !chosen.contains(&idx) { chosen.push(idx); }
        tries += 1;
    }
    for idx in chosen { flip_tag_bit(b, m, idx); }
}

// ─────────────────────────────────────────────────────
// 評価ルーチン
// ─────────────────────────────────────────────────────

fn eval_single(docs_ext: &[BitmapExt], codes: &[Vec<usize>], m: usize) -> (u64, i64) {
    let mut succ = 0u64;
    let mut sum_gap: i64 = 0;
    for g in 0..NDOC {
        let b = input_or_codes(&[g], codes, m);
        let s = score(docs_ext, &b);
        let amax = topk(&s, 1)[0];
        if amax == g { succ += 1; }
        let mut other = i64::MIN;
        for j in 0..NDOC { if j != g && s[j] > other { other = s[j]; } }
        sum_gap += s[g] - other;
    }
    (succ, sum_gap / NDOC as i64)
}

fn eval_combinations(docs_ext: &[BitmapExt], codes: &[Vec<usize>], m: usize, k: usize) -> (u64, u64) {
    let mut succ_full = 0u64;
    let mut total = 0u64;
    let combos = enum_combinations(NDOC, k);
    for s_set in combos {
        let b = input_or_codes(&s_set, codes, m);
        let sc = score(docs_ext, &b);
        let tk = topk(&sc, k);
        let inter = tk.iter().filter(|&&x| s_set.contains(&x)).count();
        if inter == k { succ_full += 1; }
        total += 1;
    }
    (succ_full, total)
}

fn enum_combinations(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    if k == 0 { out.push(Vec::new()); return out; }
    if k > n { return out; }
    let mut s: Vec<usize> = (0..k).collect();
    loop {
        out.push(s.clone());
        let mut i = k;
        loop {
            if i == 0 { return out; }
            i -= 1;
            if s[i] != i + n - k {
                s[i] += 1;
                for j in (i + 1)..k { s[j] = s[j - 1] + 1; }
                break;
            }
        }
    }
}

fn eval_ngram_noise(
    docs_ext: &[BitmapExt], codes: &[Vec<usize>], m: usize,
    k: usize, seed: u64, n_trials: usize,
) -> Vec<(u64, u64, u64)> {
    // returns Vec of (dppm, succ_full, succ_argmax) over fixed density set
    let densities: [u64; 6] = [0, 100, 1_000, 10_000, 50_000, 200_000];
    let mut out = Vec::new();
    for &dppm in &densities {
        let mut succ_full = 0u64;
        let mut succ_argmax = 0u64;
        let mut rng = Rng::new(seed.wrapping_add(dppm).wrapping_mul(0x9e37_79b9));
        for _ in 0..n_trials {
            let mut s_set: Vec<usize> = (0..NDOC).collect();
            for i in 0..k {
                let j = i + (rng.rand_range((NDOC - i) as u64) as usize);
                s_set.swap(i, j);
            }
            let s_set: Vec<usize> = s_set.into_iter().take(k).collect();
            let mut b = input_or_codes(&s_set, codes, m);
            let _ = add_ngram_noise(&mut b, dppm, &mut rng);
            let sc = score(docs_ext, &b);
            let tk = topk(&sc, k);
            let inter = tk.iter().filter(|&&x| s_set.contains(&x)).count();
            if inter == k { succ_full += 1; }
            if s_set.contains(&tk[0]) { succ_argmax += 1; }
        }
        out.push((dppm, succ_full, succ_argmax));
    }
    out
}

fn eval_flip_noise(
    docs_ext: &[BitmapExt], codes: &[Vec<usize>], m: usize,
    k: usize, seed: u64, n_trials: usize,
) -> Vec<(usize, u64, u64)> {
    // returns Vec of (n_flip, succ_full, succ_argmax)
    let flips: [usize; 5] = [0, 1, 2, 3, 4];
    let mut out = Vec::new();
    for &nf in &flips {
        let mut succ_full = 0u64;
        let mut succ_argmax = 0u64;
        let mut rng = Rng::new(seed.wrapping_add(nf as u64).wrapping_mul(0xa5a5_5a5a));
        for _ in 0..n_trials {
            let mut s_set: Vec<usize> = (0..NDOC).collect();
            for i in 0..k {
                let j = i + (rng.rand_range((NDOC - i) as u64) as usize);
                s_set.swap(i, j);
            }
            let s_set: Vec<usize> = s_set.into_iter().take(k).collect();
            let mut b = input_or_codes(&s_set, codes, m);
            flip_tag_noise(&mut b, m, nf, &mut rng);
            let sc = score(docs_ext, &b);
            let tk = topk(&sc, k);
            let inter = tk.iter().filter(|&&x| s_set.contains(&x)).count();
            if inter == k { succ_full += 1; }
            if s_set.contains(&tk[0]) { succ_argmax += 1; }
        }
        out.push((nf, succ_full, succ_argmax));
    }
    out
}

// ─────────────────────────────────────────────────────
// (M, w) スイープ実行
// ─────────────────────────────────────────────────────

fn run_config(label: &str, docs: &[Bitmap], m: usize, w: usize, seed: u64) {
    let codes = gen_codes(m, w, seed);
    let (min_d, max_ov, avg_ov_x100) = min_pairwise_hamming(&codes);
    let docs_ext = build_docs_ext(docs, &codes, m);
    let (succ_single, gap_single) = eval_single(&docs_ext, &codes, m);

    println!("\n──── [{}] M={}, w={} (cost = M*NDOC = {} bit, axes V'-V = {}) ────",
             label, m, w, m * NDOC, m);
    println!("  code 統計: min Hamming d = {}, max pairwise overlap = {}, avg overlap×100 = {}",
             min_d, max_ov, avg_ov_x100);
    println!("  訂正可能 bit 反転 (理論) ⌊(d-1)/2⌋ = {}", min_d.saturating_sub(1) / 2);
    println!("  単独 recall (k=1, no noise): {}/{}, gap平均 = {}", succ_single, NDOC, gap_single);

    // k 組合せ recall (no noise) — 軽く k=1,2,4,8 に絞る
    print!("  組合せ recall (no noise) k:rate ");
    for &k in &[1usize, 2, 4, 8] {
        if k > NDOC { continue; }
        let (succ, total) = eval_combinations(&docs_ext, &codes, m, k);
        print!(" k={}={}/{}", k, succ, total);
    }
    println!();

    // n-gram noise sweep (k=NDOC/2 で 1 例)
    let k_focus = NDOC / 2;
    let ng = eval_ngram_noise(&docs_ext, &codes, m, k_focus, seed ^ 0x176d_0001, 300);
    println!("  n-gram noise k={} (300 trials):", k_focus);
    println!("    density(ppm) | top-k=S | top-1∈S");
    for (d, sf, sa) in &ng {
        println!("    {:>7}      | {:>3}/300 | {:>3}/300", d, sf, sa);
    }

    // tag bit-flip sweep (k=2 で 1 例)
    let k_flip = 2;
    let fl = eval_flip_noise(&docs_ext, &codes, m, k_flip, seed ^ 0x176d_0002, 300);
    println!("  tag bit-flip noise k={} (300 trials):", k_flip);
    println!("    n_flip | top-k=S | top-1∈S");
    for (nf, sf, sa) in &fl {
        println!("    {:>4}   | {:>3}/300 | {:>3}/300", nf, sf, sa);
    }
}

fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}, V={}, M_MAX={}, V'_padded={}) ══════",
             label, n, seg_w, NDOC, V, M_MAX, V_EXT);
    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(|d| d.iter().map(|w| w.count_ones()).sum()).collect();
    println!("  docs n-gram popcount min/max = {}/{}",
             pop.iter().min().unwrap(), pop.iter().max().unwrap());

    // ベースライン (E176b 相当): M=NDOC=16, w=1
    println!("\n=== ベースライン (E176b 相当: 1-of-N 直交) ===");
    run_config(label, &docs, NDOC, 1, 0xb176_b001);

    // 冗長符号: M ∈ {32, 64, 128, 256}, w ∈ {4, 8, 16}
    println!("\n=== 冗長符号スイープ ===");
    let m_list: [usize; 4] = [32, 64, 128, 256];
    let w_list: [usize; 3] = [4, 8, 16];
    for &m in &m_list {
        for &w in &w_list {
            if w > m { continue; }
            run_config(label, &docs, m, w, 0xb176_d000 ^ (m as u64) ^ ((w as u64) << 16));
        }
    }
}

// ── コーパス ─────────────────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t); s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub).unwrap()
            .filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
            }
        }
    }
    s
}
fn load_mixture() -> String {
    let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s
}

fn main() {
    println!("=== E176d-OUT-START 冗長タグ符号 (k-of-M) 評価 ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}, M_MAX={}, V'_padded={} bit",
             N_GRAM, V, NDOC, M_MAX, V_EXT);
    println!("公理 A0 遵守: u64 / i64 / u8 / usize のみ。f32/f64 不使用。");

    let corpus = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "rust".to_string());
    println!("\n[corpus selector] BITRAG_CORPUS = {}", corpus);
    match corpus.as_str() {
        "law" => run_corpus("法律", &load_law()),
        "rust" => run_corpus("GitHubRust", &load_rust()),
        "mixture" => run_corpus("Mixture", &load_mixture()),
        _ => panic!("unknown corpus: {}", corpus),
    }

    println!("\n=== E176d-OUT-END ===");
}
