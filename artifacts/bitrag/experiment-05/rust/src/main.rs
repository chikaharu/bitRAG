use std::time::Instant;

// ── テキストとgram ──────────────────────────────────────────────────

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < n { return vec![]; }
    (0..=chars.len() - n)
        .map(|i| chars[i..i + n].iter().collect())
        .collect()
}

fn grams(text: &str) -> Vec<String> {
    let mut g = std::collections::BTreeSet::new();
    for n in [1usize, 2, 3] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g.into_iter().collect()
}

// ── vocab / bitvec ─────────────────────────────────────────────────

fn build_vocab(grams_list: &[Vec<String>]) -> Vec<String> {
    let mut set = std::collections::BTreeSet::new();
    for gs in grams_list { for g in gs { set.insert(g.clone()); } }
    set.into_iter().collect()
}

fn to_u8_vec(gs: &[String], index: &std::collections::HashMap<String, usize>, d: usize) -> Vec<u8> {
    let mut v = vec![0u8; d];
    for g in gs { if let Some(&i) = index.get(g) { v[i] = 1; } }
    v
}

fn to_u64_vec(gs: &[String], index: &std::collections::HashMap<String, usize>, d: usize) -> Vec<u64> {
    let words = (d + 63) / 64;
    let mut v = vec![0u64; words];
    for g in gs {
        if let Some(&i) = index.get(g) {
            v[i / 64] |= 1u64 << (i % 64);
        }
    }
    v
}

// ── スコアリング関数 ───────────────────────────────────────────────

#[inline(always)]
fn popcount_u8(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).map(|(x, y)| (x & y) as usize).sum()
}

#[inline(always)]
fn popcount_u64(a: &[u64], b: &[u64]) -> usize {
    a.iter().zip(b).map(|(x, y)| (x & y).count_ones() as usize).sum()
}

// AVX2: コンパイラの自動ベクタライズに任せる（portable SIMD）
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn popcount_avx2(a: &[u64], b: &[u64]) -> usize {
    a.iter().zip(b).map(|(x, y)| (x & y).count_ones() as usize).sum()
}

// ── ベンチマーク ───────────────────────────────────────────────────

const LOOPS: usize = 100_000;

fn bench<F: Fn() -> usize>(name: &str, texts: &[&str], f: F) -> Vec<usize> {
    // ウォームアップ
    for _ in 0..1000 { let _ = f(); }

    let start = Instant::now();
    let mut score = 0;
    for _ in 0..LOOPS { score = f(); }
    let elapsed = start.elapsed();

    println!("{:<12}: {:.4} µs/iter  (total: {:.4} sec)",
        name,
        elapsed.as_secs_f64() * 1e6 / LOOPS as f64,
        elapsed.as_secs_f64());
    let _ = score;
    texts.iter().map(|_| 0).collect() // dummy
}

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",
        "タイトル 作品 断片",
        "西遊記 は 旅 と 冒険",
        "ノイズ だ これは 無関係",
    ];
    let gs_list: Vec<Vec<String>> = texts.iter().map(|t| grams(t)).collect();
    let query = "水滸伝 西遊記";
    let gq = grams(query);

    let vocab = build_vocab(&gs_list);
    let d = vocab.len();
    let index: std::collections::HashMap<String, usize> =
        vocab.iter().cloned().enumerate().map(|(i, g)| (g, i)).collect();

    // u8 ベクトル
    let u8_vecs: Vec<Vec<u8>>   = gs_list.iter().map(|g| to_u8_vec(g,  &index, d)).collect();
    let u8_q = to_u8_vec(&gq, &index, d);

    // u64 ベクトル
    let u64_vecs: Vec<Vec<u64>> = gs_list.iter().map(|g| to_u64_vec(g, &index, d)).collect();
    let u64_q = to_u64_vec(&gq, &index, d);

    println!("=== bitRAG SIMD ベンチマーク ({} iter) ===", LOOPS);
    println!("vocab size: {}  query grams: {}", d, gq.len());
    println!();

    // ── u8 ──
    println!("[u8 popcount]");
    let start = Instant::now();
    for _ in 0..LOOPS {
        for vi in &u8_vecs { let _ = popcount_u8(&u8_q, vi); }
    }
    let t_u8 = start.elapsed();
    println!("  {:.4} µs/iter", t_u8.as_secs_f64() * 1e6 / LOOPS as f64);

    // ── u64 ──
    println!("[u64 popcount]");
    let start = Instant::now();
    for _ in 0..LOOPS {
        for vi in &u64_vecs { let _ = popcount_u64(&u64_q, vi); }
    }
    let t_u64 = start.elapsed();
    println!("  {:.4} µs/iter", t_u64.as_secs_f64() * 1e6 / LOOPS as f64);

    // ── AVX2 ──
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        println!("[AVX2 popcount]");
        let start = Instant::now();
        for _ in 0..LOOPS {
            for vi in &u64_vecs {
                let _ = unsafe { popcount_avx2(&u64_q, vi) };
            }
        }
        let t_avx2 = start.elapsed();
        println!("  {:.4} µs/iter", t_avx2.as_secs_f64() * 1e6 / LOOPS as f64);
        println!();
        println!("=== 速度比 ===");
        println!("  u8   : 1.00x (基準)");
        println!("  u64  : {:.2}x", t_u8.as_secs_f64() / t_u64.as_secs_f64());
        println!("  AVX2 : {:.2}x", t_u8.as_secs_f64() / t_avx2.as_secs_f64());
    } else {
        println!("[AVX2 非対応環境]");
        println!();
        println!("=== 速度比 ===");
        println!("  u8  : 1.00x (基準)");
        println!("  u64 : {:.2}x", t_u8.as_secs_f64() / t_u64.as_secs_f64());
    }

    println!();
    println!("=== 順位確認（u64スコア） ===");
    let mut scored: Vec<(usize, usize)> = u64_vecs.iter().enumerate()
        .map(|(i, vi)| { let k = popcount_u64(&u64_q, vi); (i, k * k) })
        .collect();
    scored.sort_by_key(|&(_, s)| std::cmp::Reverse(s));
    for (i, s) in &scored {
        println!("  Bit: {:>4} | {}", s, texts[*i]);
    }
}
