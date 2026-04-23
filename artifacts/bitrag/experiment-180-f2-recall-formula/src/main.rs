// E180: F2 単独 recall の予測式
//
// 目的:
//   E174d の F2 単独 逆引き recall を 3 コーパス × 複数 NDOC で測定し、
//   recall@10 を説明する単純式 (単指標) の R² を比較する。
//
//   入力候補: seg_w, NDOC, chars, doc 平均 popcount, 文字 1-gram H, 4-gram H
//
// 公理 A0: 行列演算は f32/f64 不使用 (u64 / i64 / i128 / u8 / usize)。
//          R² の集計は別工程 (sweep.sh の awk) で行う。
//
// 出力:
//   1 行 CSV: `CSV180\tcorpus\tNDOC\tchars\tseg_w\tpop_avg\tH1_mb\tH4_mb\tr1\tr5\tr10\tgt10`
//     ※ H?_mb は 1000 倍 milli-bit 整数 (= round(H * 1000))
//   特異 → `SINGULAR180\tcorpus\tNDOC` のみ出力。

use std::collections::HashMap;
use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64; // 65536 bit
const NDOC: usize = 16;      // sweep.sh が sed で書き換える
const NDOC_U: u32 = NDOC as u32;

type Bitmap = [u64; WORDS];

// ── ビット操作 ─────────────────────────────────────────────
#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline] fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] ^ b[w]).count_ones(); }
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

// ── 線形再現可能な擬似乱数 (LFSR-like, u64 のみ) ───────────────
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

// ──────────────────────────────────────────────────────────────
// 整数 log2 (q16 固定小数)
// ──────────────────────────────────────────────────────────────
//   入力 x ∈ u64 (>=1)
//   出力 round(log2(x) * 2^16) ∈ u64
fn log2_q16(x: u64) -> u64 {
    if x <= 1 { return 0; }
    let m: u32 = 63 - x.leading_zeros();
    let int_part: u64 = (m as u64) << 16;
    // y = x / 2^m * 2^32 ∈ [2^32, 2^33)
    let mut y: u128 = if m >= 32 {
        (x as u128) >> (m - 32)
    } else {
        (x as u128) << (32 - m)
    };
    let mut frac: u64 = 0;
    let two_q32: u128 = 2u128 << 32; // 2.0 in q32
    for i in 0..16 {
        // y in q32 ∈ [1.0, 2.0). Square: y^2 in q64; >>32 → q32 ∈ [1.0, 4.0)
        y = (y * y) >> 32;
        if y >= two_q32 {
            frac |= 1u64 << (15 - i);
            y >>= 1;
        }
    }
    int_part | frac
}

// q16 -> milli-bit (1000 倍整数, round)
#[inline] fn q16_to_mb(v: u64) -> u64 { (v.saturating_mul(1000) + (1 << 15)) >> 16 }

// 文字 1-gram エントロピー (milli-bit)
fn entropy1_mb(chars: &[char]) -> u64 {
    let mut counts: HashMap<char, u64> = HashMap::new();
    for &c in chars { *counts.entry(c).or_insert(0) += 1; }
    let n = chars.len() as u64;
    if n <= 1 { return 0; }
    // H = log2 N - (1/N) Σ count_i * log2 count_i  (in q16)
    let log2n = log2_q16(n);
    let mut acc_q16: u128 = 0;
    for &c in counts.values() {
        acc_q16 += (c as u128) * (log2_q16(c) as u128);
    }
    let term: u64 = (acc_q16 / n as u128) as u64;
    let h_q16 = log2n.saturating_sub(term);
    q16_to_mb(h_q16)
}

// 文字 4-gram エントロピー (milli-bit)
fn entropy4_mb(chars: &[char]) -> u64 {
    if chars.len() < N_GRAM { return 0; }
    let mut counts: HashMap<u128, u64> = HashMap::new();
    for i in 0..=chars.len() - N_GRAM {
        let key = (chars[i] as u128)
            | ((chars[i + 1] as u128) << 32)
            | ((chars[i + 2] as u128) << 64)
            | ((chars[i + 3] as u128) << 96);
        *counts.entry(key).or_insert(0) += 1;
    }
    let n = (chars.len() - N_GRAM + 1) as u64;
    if n <= 1 { return 0; }
    let log2n = log2_q16(n);
    let mut acc_q16: u128 = 0;
    for &c in counts.values() {
        acc_q16 += (c as u128) * (log2_q16(c) as u128);
    }
    let term: u64 = (acc_q16 / n as u128) as u64;
    let h_q16 = log2n.saturating_sub(term);
    q16_to_mb(h_q16)
}

// ──────────────────────────────────────────────────────────────
// GF(2) 疑似逆 (NDOC ≤ 32)
// ──────────────────────────────────────────────────────────────
type Row = u32;
type Mat = [Row; NDOC];
fn mat_zero() -> Mat { [0; NDOC] }
fn mat_id() -> Mat {
    let mut m = mat_zero();
    for i in 0..NDOC { m[i] = 1u32 << i; }
    m
}
fn mat_eq(a: &Mat, b: &Mat) -> bool { a == b }

fn mat_inv_f2(a: &Mat) -> Option<Mat> {
    let mut m = *a;
    let mut inv = mat_id();
    for col in 0..NDOC {
        let mut piv = None;
        for r in col..NDOC {
            if (m[r] >> col) & 1 == 1 { piv = Some(r); break; }
        }
        let p = piv?;
        if p != col { m.swap(col, p); inv.swap(col, p); }
        for r in 0..NDOC {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}

fn build_aat_f2(docs: &[Bitmap]) -> Mat {
    let mut m = mat_zero();
    for i in 0..NDOC {
        let mut row = 0u32;
        for j in 0..NDOC {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 { row |= 1u32 << j; }
        }
        m[i] = row;
    }
    m
}

type APlusF2 = Vec<u32>;

fn build_pinv_f2(docs: &[Bitmap], inv_aat: &Mat) -> APlusF2 {
    let mut out: APlusF2 = vec![0u32; V];
    for i in 0..NDOC {
        let row_i = inv_aat[i];
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                out[v] ^= row_i;
                word &= word - 1;
            }
        }
    }
    out
}

// ──────────────────────────────────────────────────────────────
// 逆引き recall@k
// ──────────────────────────────────────────────────────────────

fn random_subset(b: &Bitmap, keep_prob_inv: u64, rng: &mut Rng) -> Bitmap {
    let mut out: Bitmap = [0u64; WORDS];
    for w in 0..WORDS {
        let mut bits = b[w];
        let mut keep = 0u64;
        while bits != 0 {
            let bit = bits.trailing_zeros();
            if rng.rand_range(keep_prob_inv) == 0 {
                keep |= 1u64 << bit;
            }
            bits &= bits - 1;
        }
        out[w] = keep;
    }
    out
}

fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> [i64; NDOC] {
    let mut s = [0i64; NDOC];
    for i in 0..NDOC { s[i] = and_pop(&docs[i], b) as i64; }
    s
}

fn topk(s: &[i64; NDOC], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..NDOC).collect();
    idx.sort_by(|&a, &b| s[b].cmp(&s[a]));
    idx.truncate(k);
    idx
}

fn reconstruct_b_f2(pinv: &APlusF2, q: &[i64; NDOC]) -> Bitmap {
    let mut qb = 0u32;
    for j in 0..NDOC {
        if q[j] & 1 == 1 { qb |= 1u32 << j; }
    }
    let mut out: Bitmap = [0u64; WORDS];
    for v in 0..V {
        let inner = pinv[v] & qb;
        if inner.count_ones() & 1 == 1 {
            out[v >> 6] |= 1u64 << (v & 63);
        }
    }
    out
}

fn jaccard_pct(a: &[usize], b: &[usize]) -> u32 {
    let sa: std::collections::BTreeSet<_> = a.iter().copied().collect();
    let sb: std::collections::BTreeSet<_> = b.iter().copied().collect();
    let inter = sa.intersection(&sb).count();
    let uni = sa.union(&sb).count();
    if uni == 0 { 0 } else { ((inter * 100) / uni) as u32 }
}

// 戻り値: (recall@1%, recall@5%, recall@10%, gt-in-top10%)
fn evaluate_recall_f2(docs: &[Bitmap], pinv_f2: &APlusF2,
                      n_queries: usize, seed: u64) -> (u64, u64, u64, u64) {
    let mut rng = Rng::new(seed);
    let (mut s_t1, mut s_t5, mut s_t10) = (0u64, 0u64, 0u64);
    let mut s_full = 0u64;
    let kk5 = std::cmp::min(5, NDOC);
    let kk10 = std::cmp::min(10, NDOC);
    for _ in 0..n_queries {
        let g = rng.rand_range(NDOC_U as u64) as usize;
        let b = random_subset(&docs[g], 2, &mut rng);
        let q = score_a_dot_b(docs, &b);
        let true_top1  = topk(&q, 1);
        let true_top5  = topk(&q, kk5);
        let true_top10 = topk(&q, kk10);
        let bhat = reconstruct_b_f2(pinv_f2, &q);
        let q_hat = score_a_dot_b(docs, &bhat);
        let r_top1  = topk(&q_hat, 1);
        let r_top5  = topk(&q_hat, kk5);
        let r_top10 = topk(&q_hat, kk10);
        s_t1  += jaccard_pct(&true_top1,  &r_top1) as u64;
        s_t5  += jaccard_pct(&true_top5,  &r_top5) as u64;
        s_t10 += jaccard_pct(&true_top10, &r_top10) as u64;
        if r_top10.contains(&g) { s_full += 1; }
    }
    let n = n_queries as u64;
    (s_t1 / n, s_t5 / n, s_t10 / n, s_full * 100 / n)
}

// ──────────────────────────────────────────────────────────────
// Self-test (簡略 — log2_q16 と F2 反転のみ)
// ──────────────────────────────────────────────────────────────
fn self_tests() -> bool {
    println!("─── self-tests ───");
    let mut ok = true;
    // log2_q16: 整数のべき
    let cases: &[(u64, u64)] = &[(1, 0), (2, 1 << 16), (4, 2 << 16), (256, 8 << 16), (65536, 16 << 16)];
    for &(x, want) in cases {
        let got = log2_q16(x);
        let pass = got == want;
        println!("  log2_q16({}) = {} (want {}): {}", x, got, want, if pass {"✓"} else {"✗"});
        ok &= pass;
    }
    // log2_q16(3) ≈ 1.585 → q16 ≈ 103872 (1.585 * 65536), milli-bit ≈ 1585
    let g3 = log2_q16(3);
    let mb3 = q16_to_mb(g3);
    let pass = mb3 >= 1583 && mb3 <= 1587;
    println!("  log2_q16(3) milli-bit = {} (want 1583..1587): {}", mb3, if pass {"✓"} else {"✗"});
    ok &= pass;
    // 単位元 F2 反転
    let id = mat_id();
    let inv = mat_inv_f2(&id).expect("id 反転");
    let pass = mat_eq(&id, &inv);
    println!("  単位 F2 行列の逆 = 単位: {}", if pass {"✓"} else {"✗"});
    ok &= pass;
    ok
}

// ──────────────────────────────────────────────────────────────
// コーパス
// ──────────────────────────────────────────────────────────────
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

fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}) ══════", label, n, seg_w, NDOC);

    // コーパス指標 (NDOC とは独立)
    let h1_mb = entropy1_mb(&chars);
    let h4_mb = entropy4_mb(&chars);
    println!("  H_1 = {} milli-bit, H_4 = {} milli-bit", h1_mb, h4_mb);

    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(pop_bm).collect();
    let pop_min = *pop.iter().min().unwrap();
    let pop_max = *pop.iter().max().unwrap();
    let pop_avg: u64 = pop.iter().map(|&x| x as u64).sum::<u64>() / NDOC as u64;
    println!("  popcount min/max/avg = {}/{}/{}", pop_min, pop_max, pop_avg);

    let aat_f2 = build_aat_f2(&docs);
    let inv_aat_f2 = mat_inv_f2(&aat_f2);
    if inv_aat_f2.is_none() {
        println!("  ✗ AAᵀ mod 2 特異 — 計測スキップ");
        println!("SINGULAR180\t{}\t{}", label, NDOC);
        return;
    }
    let inv = inv_aat_f2.unwrap();
    let pinv_f2 = build_pinv_f2(&docs, &inv);
    let (r1, r5, r10, gt10) = evaluate_recall_f2(&docs, &pinv_f2, 200, 0xc0de);
    println!("  recall@1 = {}%, @5 = {}%, @10 = {}%, GT@10 = {}%", r1, r5, r10, gt10);

    // 1 行 CSV (TAB 区切り) — sweep.sh が grep で抽出
    println!("CSV180\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
             label, NDOC, n, seg_w, pop_avg, h1_mb, h4_mb, r1, r5, r10, gt10);
}

fn main() {
    println!("=== E180-OUT-START F2 単独 recall の予測式 ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}", N_GRAM, V, NDOC);
    println!("公理 A0: 行列演算は f64 不使用 (集計は別工程)。");

    let ok = self_tests();
    println!("\nself-tests: {}", if ok { "✓ PASS" } else { "✗ FAIL" });

    let sel = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "law".to_string());
    println!("\n[corpus selector] BITRAG_CORPUS = {}", sel);
    match sel.as_str() {
        "law"     => run_corpus("law",     &load_law()),
        "rust"    => run_corpus("rust",    &load_rust()),
        "mixture" => run_corpus("mixture", &load_mixture()),
        _ => panic!("unknown BITRAG_CORPUS: {}", sel),
    }
    println!("\n=== E180-OUT-END ===");
}
