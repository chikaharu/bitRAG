// E176b: ハイブリッドモジュール bit 軸
//
// 目的: V=65536 の n-gram bit 軸の末尾に NDOC 個のモジュールタグ bit を
//       追加した拡張行列 A' = V + NDOC を構築し,
//       「モジュール bit のみ立てた疎入力」で argmax(A'·b') が
//       該当 doc を返せるかを検証する。
//
// 構成:
//   既存 doc[i] (V bit, 4-gram hash bucket) の末尾に
//   bit (V + i) を 1 にした拡張 doc を作る (= モジュールタグ bit)。
//
// 検証:
//   1. 単独   b' = e_g                     → argmax = g か (perfect recall)
//   2. k組合せ b' = OR_{g∈S} e_g (|S|=k)   → top-k ⊇ S か
//   3. OR vs XOR 合成の比較
//   4. n-gram ノイズ耐性 (ランダム n-gram bit を ρ 比率で混入)
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit (n-gram 部分)
const NDOC: usize = 16;            // 行数 (検索対象ドキュメント数)
const WORDS_EXT: usize = WORDS + (NDOC + 63) / 64;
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

// ── 拡張ビットマップ操作 ───────────────────────────
#[inline] fn embed_ngram(d: &Bitmap) -> BitmapExt {
    let mut o = [0u64; WORDS_EXT];
    o[..WORDS].copy_from_slice(d);
    o
}
#[inline] fn set_tag(b: &mut BitmapExt, doc_id: usize) {
    let pos = V + doc_id;
    b[pos >> 6] |= 1u64 << (pos & 63);
}
fn build_docs_ext(docs: &[Bitmap]) -> Vec<BitmapExt> {
    (0..NDOC).map(|i| {
        let mut e = embed_ngram(&docs[i]);
        set_tag(&mut e, i);
        e
    }).collect()
}

// b' = OR_{g∈S} e_g (タグ bit のみ)
fn input_or(s: &[usize]) -> BitmapExt {
    let mut b = [0u64; WORDS_EXT];
    for &g in s { set_tag(&mut b, g); }
    b
}
// b' = XOR_{g∈S} e_g (タグ bit のみ → S が distinct なら OR と同一)
fn input_xor(s: &[usize]) -> BitmapExt {
    let mut b = [0u64; WORDS_EXT];
    for &g in s {
        let pos = V + g;
        b[pos >> 6] ^= 1u64 << (pos & 63);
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

// LFSR-like Rng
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

// n-gram 部分にランダム bit を density 比率で立てる (タグ bit には触れない)
fn add_ngram_noise(b: &mut BitmapExt, density_per_million: u64, rng: &mut Rng) -> u32 {
    let mut added = 0u32;
    for w in 0..WORDS {
        for bit in 0..64 {
            if rng.rand_range(1_000_000) < density_per_million {
                let m = 1u64 << bit;
                if (b[w] & m) == 0 { added += 1; }
                b[w] |= m;
            }
        }
    }
    added
}

// ─────────────────────────────────────────────────────
// 評価ルーチン
// ─────────────────────────────────────────────────────

fn eval_single(docs_ext: &[BitmapExt]) {
    let mut succ = 0u64;
    let mut sum_gap: i64 = 0;
    for g in 0..NDOC {
        let b = input_or(&[g]);
        let s = score(docs_ext, &b);
        let amax = topk(&s, 1)[0];
        if amax == g { succ += 1; }
        let mut other = i64::MIN;
        for j in 0..NDOC { if j != g && s[j] > other { other = s[j]; } }
        sum_gap += s[g] - other;
    }
    println!("  単独 b' = e_g (perfect recall 期待):");
    println!("    argmax = g       : {}/{} ({}%)  平均 gap = {}",
             succ, NDOC, succ * 100 / NDOC as u64, sum_gap / NDOC as i64);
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

// 全 k-組合せ exhaustive 評価 (NDOC small なので全 C(NDOC,k) を回せる)
fn eval_combinations(docs_ext: &[BitmapExt], k: usize, mode: &str) -> (u64, u64, i64) {
    let mut succ_full = 0u64; // top-k = S 完全包含
    let mut total = 0u64;
    let mut sum_gap_in_out: i64 = 0;
    for s_set in enum_combinations(NDOC, k) {
        let b = match mode {
            "OR"  => input_or(&s_set),
            "XOR" => input_xor(&s_set),
            _ => unreachable!(),
        };
        let sc = score(docs_ext, &b);
        let tk = topk(&sc, k);
        let inter = tk.iter().filter(|&&x| s_set.contains(&x)).count();
        if inter == k { succ_full += 1; }
        let mut s_in: i64 = 0;
        let mut s_out_max: i64 = i64::MIN;
        for i in 0..NDOC {
            if s_set.contains(&i) { s_in += sc[i]; }
            else if sc[i] > s_out_max { s_out_max = sc[i]; }
        }
        let avg_in = s_in / k as i64;
        if s_out_max != i64::MIN { sum_gap_in_out += avg_in - s_out_max; }
        total += 1;
    }
    let avg_gap = if total == 0 { 0 } else { sum_gap_in_out / total as i64 };
    (succ_full, total, avg_gap)
}

fn eval_noise_robustness(docs_ext: &[BitmapExt], k: usize, seed: u64, n_trials: usize) {
    let densities_ppm: [u64; 6] = [0, 100, 1_000, 10_000, 50_000, 200_000]; // 0%, 0.01%, 0.1%, 1%, 5%, 20%
    println!("  n-gram ノイズ耐性 (k={}, n_trials={} 各 density):", k, n_trials);
    println!("    density(ppm) | added(平均) | top-k=S率 | top-1∈S率");
    for &dppm in &densities_ppm {
        let mut succ_full = 0u64;
        let mut succ_argmax = 0u64;
        let mut sum_added: u64 = 0;
        let mut rng = Rng::new(seed.wrapping_add(dppm).wrapping_mul(0x9e37_79b9));
        for _ in 0..n_trials {
            // ランダム k-部分集合
            let mut s_set: Vec<usize> = (0..NDOC).collect();
            for i in 0..k {
                let j = i + (rng.rand_range((NDOC - i) as u64) as usize);
                s_set.swap(i, j);
            }
            let s_set: Vec<usize> = s_set.into_iter().take(k).collect();
            let mut b = input_or(&s_set);
            sum_added += add_ngram_noise(&mut b, dppm, &mut rng) as u64;
            let sc = score(docs_ext, &b);
            let tk = topk(&sc, k);
            let inter = tk.iter().filter(|&&x| s_set.contains(&x)).count();
            if inter == k { succ_full += 1; }
            if s_set.contains(&tk[0]) { succ_argmax += 1; }
        }
        println!("    {:>7}     | {:>9}   | {:>4}/{}   | {:>4}/{}",
                 dppm, sum_added / n_trials as u64,
                 succ_full, n_trials, succ_argmax, n_trials);
    }
}

fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}, V={}, V'_logical=V+NDOC={}, V'_padded={}) ══════",
             label, n, seg_w, NDOC, V, V + NDOC, V_EXT);
    println!("  注: V'_padded は u64 word 境界に揃えた格納幅 (= WORDS_EXT*64)。");
    println!("       タグ bit は V..V+NDOC のみに立ち, V+NDOC..V'_padded は常に 0 (and_pop に寄与しない)。");
    let docs = build_docs(&chars);
    let docs_ext = build_docs_ext(&docs);
    let pop: Vec<u32> = docs_ext.iter().map(pop_ext).collect();
    println!("  docs_ext popcount min/max = {}/{}",
             pop.iter().min().unwrap(), pop.iter().max().unwrap());

    println!("\n─── 単独 (k=1) ───");
    eval_single(&docs_ext);

    println!("\n─── 組合せ exhaustive (OR vs XOR) ───");
    println!("    k | C(N,k) | OR top-k=S | XOR top-k=S | OR avg_gap(in-out) | XOR avg_gap");
    let kmax = NDOC.min(10);
    for k in 1..=kmax {
        let (or_succ, total, or_gap) = eval_combinations(&docs_ext, k, "OR");
        let (xor_succ, _, xor_gap)  = eval_combinations(&docs_ext, k, "XOR");
        println!("   {:>2} | {:>6} | {:>5}/{:<6} | {:>5}/{:<6} | {:>+10}        | {:>+10}",
                 k, total, or_succ, total, xor_succ, total, or_gap, xor_gap);
    }

    println!("\n─── n-gram ノイズ耐性 ───");
    eval_noise_robustness(&docs_ext, 1, 0xa176_b001, 500);
    eval_noise_robustness(&docs_ext, 2, 0xa176_b002, 500);
    eval_noise_robustness(&docs_ext, NDOC / 2, 0xa176_b003, 500);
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
    println!("=== E176b-OUT-START ハイブリッドモジュール bit 軸 (V'=V+NDOC 拡張行列) ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}, V'=V+NDOC={} bit", N_GRAM, V, NDOC, V_EXT);
    println!("公理 A0 遵守: u64 / i64 / u8 / usize のみ。f32/f64 不使用。");

    let corpus = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "rust".to_string());
    println!("\n[corpus selector] BITRAG_CORPUS = {}", corpus);
    match corpus.as_str() {
        "law" => run_corpus("法律", &load_law()),
        "rust" => run_corpus("GitHubRust", &load_rust()),
        "mixture" => run_corpus("Mixture", &load_mixture()),
        _ => panic!("unknown corpus: {}", corpus),
    }

    println!("\n=== E176b-OUT-END ===");
}
