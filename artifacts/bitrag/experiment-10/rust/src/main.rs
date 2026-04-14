// 実験No.10: char-bitset + popcount による S 行列高速化
//
// 三つのアプローチを比較する:
//   HashSet:  Jaccard を HashSet<char> で計算（ヒープ確保あり）
//   BitFloat: Jaccard を u64 + popcount で計算（float 出力）
//   BitInt:   threshold 判定を整数のみで完結（浮動小数点ゼロ）
//
// 全 N 回の S 行列構築を計時して高速化率を測定する

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

const ITERS: u64 = 20_000;
const THRESHOLD: f64 = 0.40;
// 0.4 = 2/5 → threshold 判定: popcount(a&b)*5 >= 2*popcount(a|b)
const TH_NUM: u32 = 2;
const TH_DEN: u32 = 5;

// ── テキスト処理 ──────────────────────────────────────────────────

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len()-n).map(|i| ch[i..i+n].iter().collect()).collect()
}

fn grams(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [1usize, 2, 3] {
        for x in ngrams(&text.replace(' ', ""), n) { g.insert(x); }
    }
    g
}

// ── HashSet Jaccard（従来手法） ───────────────────────────────────

fn jaccard_hashset(a: &str, b: &str) -> f64 {
    let ca: HashSet<char> = a.chars().collect();
    let cb: HashSet<char> = b.chars().collect();
    let i = ca.intersection(&cb).count();
    let u = ca.union(&cb).count();
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

fn s_matrix_hashset(qg: &[String], vocab: &[String], thresh: f64) -> Vec<Vec<f64>> {
    qg.iter().map(|q|
        vocab.iter().map(|v| {
            let j = jaccard_hashset(q, v);
            if j >= thresh { j } else { 0.0 }
        }).collect()
    ).collect()
}

// ── char → bit 符号化 ──────────────────────────────────────────────

fn build_char_map(grams: &[&str]) -> HashMap<char, u8> {
    let mut chars: BTreeSet<char> = BTreeSet::new();
    for g in grams { for c in g.chars() { chars.insert(c); } }
    chars.into_iter().enumerate().map(|(i, c)| (c, i as u8)).collect()
}

fn to_bits(gram: &str, char_map: &HashMap<char, u8>) -> u64 {
    gram.chars().fold(0u64, |acc, c| {
        acc | char_map.get(&c).map_or(0, |&b| 1u64 << b)
    })
}

// ── BitFloat Jaccard（popcount → float） ─────────────────────────

#[inline(always)]
fn jaccard_bits_f(a: u64, b: u64) -> f64 {
    let inter = (a & b).count_ones();
    let union = (a | b).count_ones();
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn s_matrix_bitfloat(
    qbits: &[u64], vbits: &[u64], thresh: f64
) -> Vec<Vec<f64>> {
    qbits.iter().map(|&qa|
        vbits.iter().map(|&vb| {
            let j = jaccard_bits_f(qa, vb);
            if j >= thresh { j } else { 0.0 }
        }).collect()
    ).collect()
}

// ── BitInt threshold 判定（浮動小数点なし） ───────────────────────

#[inline(always)]
fn jaccard_bits_int_check(a: u64, b: u64) -> bool {
    // popcount(a & b) / popcount(a | b) >= TH_NUM / TH_DEN
    // ⟺ popcount(a & b) * TH_DEN >= TH_NUM * popcount(a | b)
    let inter = (a & b).count_ones();
    let union = (a | b).count_ones();
    inter * TH_DEN >= TH_NUM * union
}

fn s_matrix_bitint(
    qbits: &[u64], vbits: &[u64]
) -> Vec<Vec<bool>> {
    qbits.iter().map(|&qa|
        vbits.iter().map(|&vb| jaccard_bits_int_check(qa, vb)).collect()
    ).collect()
}

// ── ベンチマーク ──────────────────────────────────────────────────

fn bench_hashset(qg: &[String], vocab: &[String]) -> (f64, Vec<Vec<f64>>) {
    let result = s_matrix_hashset(qg, vocab, THRESHOLD);
    let t0 = Instant::now();
    for _ in 0..ITERS {
        let _ = s_matrix_hashset(qg, vocab, THRESHOLD);
    }
    (t0.elapsed().as_secs_f64(), result)
}

fn bench_bitfloat(qbits: &[u64], vbits: &[u64]) -> (f64, Vec<Vec<f64>>) {
    let result = s_matrix_bitfloat(qbits, vbits, THRESHOLD);
    let t0 = Instant::now();
    for _ in 0..ITERS {
        let _ = s_matrix_bitfloat(qbits, vbits, THRESHOLD);
    }
    (t0.elapsed().as_secs_f64(), result)
}

fn bench_bitint(qbits: &[u64], vbits: &[u64]) -> (f64, Vec<Vec<bool>>) {
    let result = s_matrix_bitint(qbits, vbits);
    let t0 = Instant::now();
    for _ in 0..ITERS {
        let _ = s_matrix_bitint(qbits, vbits);
    }
    (t0.elapsed().as_secs_f64(), result)
}

// ── スコアリング（検証用） ────────────────────────────────────────

fn build_idf(docs: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = docs.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for doc in docs { for g in doc { *df.entry(g.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, f)| (g, ((n+1.0)/(f as f64+1.0)).ln() + 1.0))
        .collect()
}

fn score_from_s_float(
    s_row: &[f64], doc_vocab_mask: &[bool], vocab: &[String], idf: &HashMap<String, f64>
) -> f64 {
    // 各行の非ゼロ S 値に対して、doc に対応する vocab が存在すれば IDF で重み
    s_row.iter().zip(doc_vocab_mask.iter()).zip(vocab.iter())
        .filter(|((_, &in_doc), _)| in_doc)
        .map(|((s, _), v)| s * idf.get(v).copied().unwrap_or(0.0))
        .fold(0.0f64, f64::max)
}

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",
        "水滸伝 の 英雄 たち",
        "西遊記 は 旅 と 冒険",
        "比喩 と 象徴 の 物語",
        "芥川 の 文学 的 比喩 表現",
        "水滸 の 戦士 と 遊記",
        "ノイズ だ これは 無関係",
    ];

    let query = "水滸伝 西遊記 比喩";
    let doc_grams: Vec<BTreeSet<String>> = texts.iter().map(|t| grams(t)).collect();
    let idf = build_idf(&doc_grams);

    // vocab
    let vocab: Vec<String> = {
        let mut v: BTreeSet<String> = BTreeSet::new();
        for dg in &doc_grams { for g in dg { v.insert(g.clone()); } }
        v.into_iter().collect()
    };

    // クエリgram（2字以上）
    let all_gq = grams(query);
    let qg_list: Vec<String> = all_gq.iter()
        .filter(|g| g.chars().count() >= 2)
        .cloned().collect();

    // ── char-bitset の構築 ──────────────────────────────────────
    let all_gram_strs: Vec<&str> = qg_list.iter()
        .chain(vocab.iter())
        .map(|s| s.as_str())
        .collect();
    let char_map = build_char_map(&all_gram_strs);
    let unique_chars = char_map.len();

    println!("=== 実験No.10: popcount による S 行列高速化 ===");
    println!("クエリgram(≥2字): {}  vocab: {}  ユニーク文字数: {}",
        qg_list.len(), vocab.len(), unique_chars);

    if unique_chars > 64 {
        println!("⚠ ユニーク文字数が 64 を超えています（{}）。複数 u64 が必要。", unique_chars);
        println!("  今回は実行を続けますが、オーバーフローに注意。");
    } else {
        println!("✓ 全文字が単一 u64 ({}bit) に収まります。", unique_chars);
    }
    println!();

    // bitmask 変換
    let qbits: Vec<u64> = qg_list.iter().map(|g| to_bits(g, &char_map)).collect();
    let vbits: Vec<u64> = vocab.iter().map(|g| to_bits(g, &char_map)).collect();

    // bitmask の一覧表示
    println!("── gram → bitmask（上位5件） ──");
    for (g, &b) in qg_list.iter().zip(qbits.iter()).take(5) {
        println!("  {:<10} 0x{:016x}  popcount={}", g, b, b.count_ones());
    }
    println!();

    // ── ベンチマーク ──────────────────────────────────────────
    println!("── ベンチマーク（S 行列 × {} 回） ──", ITERS);
    let (t_hs, s_hs) = bench_hashset(&qg_list, &vocab);
    println!("  HashSet  : {:.3}s  ({:.0} ns/matrix)", t_hs, t_hs / ITERS as f64 * 1e9);
    let (t_bf, s_bf) = bench_bitfloat(&qbits, &vbits);
    println!("  BitFloat : {:.3}s  ({:.0} ns/matrix)  speedup={:.1}x",
        t_bf, t_bf / ITERS as f64 * 1e9, t_hs / t_bf);
    let (t_bi, s_bi) = bench_bitint(&qbits, &vbits);
    println!("  BitInt   : {:.3}s  ({:.0} ns/matrix)  speedup={:.1}x",
        t_bi, t_bi / ITERS as f64 * 1e9, t_hs / t_bi);
    println!();

    // ── 一致確認 ─────────────────────────────────────────────
    println!("── HashSet vs BitFloat の一致確認 ──");
    let mut max_diff = 0.0f64;
    let mut mismatch = 0usize;
    for (i, (row_hs, row_bf)) in s_hs.iter().zip(s_bf.iter()).enumerate() {
        for (j, (&hs, &bf)) in row_hs.iter().zip(row_bf.iter()).enumerate() {
            let diff = (hs - bf).abs();
            if diff > 1e-12 { mismatch += 1; }
            if diff > max_diff { max_diff = diff; }
            let _ = (i, j);
        }
    }
    println!("  最大誤差: {:.2e}  不一致セル数: {}", max_diff, mismatch);

    println!();
    println!("── HashSet vs BitInt (threshold判定) の一致確認 ──");
    let mut int_mismatch = 0usize;
    for (row_hs, row_bi) in s_hs.iter().zip(s_bi.iter()) {
        for (&hs, &bi) in row_hs.iter().zip(row_bi.iter()) {
            let hs_bool = hs > 0.0;  // HashSet で threshold 通過したか
            if hs_bool != bi { int_mismatch += 1; }
        }
    }
    println!("  整数 threshold と float threshold の不一致セル数: {}", int_mismatch);
    println!();

    // ── スコアリング比較（結果が同じか） ─────────────────────
    // ドキュメントの vocab 存在マスク
    let doc_masks: Vec<Vec<bool>> = doc_grams.iter().map(|dg|
        vocab.iter().map(|v| dg.contains(v)).collect()
    ).collect();

    println!("── スコアリング結果（HashSet vs BitFloat） ──");
    println!("{:<4} {:>10}  {:>10}  text", "rank", "HashSet", "BitFloat");
    let mut rows: Vec<(usize, f64, f64)> = (0..texts.len()).map(|i| {
        let hs_score: f64 = s_hs.iter().map(|row|
            score_from_s_float(row, &doc_masks[i], &vocab, &idf)
        ).sum();
        let bf_score: f64 = s_bf.iter().map(|row|
            score_from_s_float(row, &doc_masks[i], &vocab, &idf)
        ).sum();
        (i, hs_score, bf_score)
    }).collect();
    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    for (rank, (i, hs, bf)) in rows.iter().enumerate() {
        let marker = if (hs - bf).abs() < 1e-10 { "✓" } else { "✗" };
        println!("{:<4} {:>10.3}  {:>10.3}  {} {}", rank+1, hs, bf, marker, texts[*i]);
    }

    println!();
    println!("── 速度まとめ ──");
    println!("  S行列サイズ: {} × {} = {} セル", qg_list.len(), vocab.len(), qg_list.len()*vocab.len());
    println!("  HashSet/cell : {:.1} ns", t_hs / (ITERS * qg_list.len() as u64 * vocab.len() as u64) as f64 * 1e9);
    println!("  BitFloat/cell: {:.1} ns", t_bf / (ITERS * qg_list.len() as u64 * vocab.len() as u64) as f64 * 1e9);
    println!("  BitInt/cell  : {:.1} ns", t_bi / (ITERS * qg_list.len() as u64 * vocab.len() as u64) as f64 * 1e9);
}
