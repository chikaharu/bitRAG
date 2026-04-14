// 実験No.17: M^k 冪乗伝播の全段追跡
//
// M¹[q][i]    = jaccard(G_q, G_i)                     bitset popcount
// M^k[q][j]   = Σ_i  M^(k-1)[q][i] × M_doc[i][j]     行列積で1ホップ追加
//
// 観測:
//   1) 各ホップで新たに score > 0 になった文書数 (wave front)
//   2) トップランクの入れ替わり (rank shift)
//   3) スコアベクトルの収束 (Σ変化)
//   4) OOV クエリ別のホップ到達文書数の推移

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::time::Instant;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

struct Bitset { words: Vec<u64> }
impl Bitset {
    fn new(n: usize) -> Self { Self { words: vec![0u64; n] } }
    fn set(&mut self, i: usize) { self.words[i / 64] |= 1u64 << (i % 64); }
    fn jaccard(&self, o: &Self) -> f32 {
        let (mut inter, mut union) = (0u32, 0u32);
        for (a, b) in self.words.iter().zip(&o.words) {
            inter += (a & b).count_ones();
            union += (a | b).count_ones();
        }
        if union == 0 { 0.0 } else { inter as f32 / union as f32 }
    }
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

// 全文書スコアの変化量 (L1)
fn l1_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum()
}

// ランクリスト (score > 0 のインデックスを降順)
fn rank_list(scores: &[f32]) -> Vec<usize> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9)
        .map(|(i, &s)| (s, i)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.iter().map(|(_, i)| *i).collect()
}

// Spearman 順位相関 (top-K)
fn rank_corr(a: &[usize], b: &[usize], k: usize) -> f64 {
    let ka: Vec<usize> = a.iter().take(k).cloned().collect();
    let get_rank = |list: &[usize], doc: usize| -> Option<usize> {
        list.iter().position(|&x| x == doc)
    };
    let mut d2_sum = 0.0f64;
    let mut n = 0;
    for &doc in &ka {
        if let (Some(ra), Some(rb)) = (get_rank(a, doc), get_rank(b, doc)) {
            let d = ra as f64 - rb as f64;
            d2_sum += d * d;
            n += 1;
        }
    }
    if n < 2 { return 0.0; }
    1.0 - 6.0 * d2_sum / (n as f64 * (n as f64 * n as f64 - 1.0))
}

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n = texts.len();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

    // 語彙構築
    let mut vocab_set: BTreeSet<String> = BTreeSet::new();
    for gl in &gram_lists { for g in gl { vocab_set.insert(g.clone()); } }
    let vocab: Vec<String> = vocab_set.into_iter().collect();
    let gram_idx: HashMap<&str, usize> =
        vocab.iter().enumerate().map(|(i, g)| (g.as_str(), i)).collect();
    let nw = (vocab.len() + 63) / 64;

    // 全文書 bitset
    let doc_bits: Vec<Bitset> = gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nw);
        for g in gl { if let Some(&i) = gram_idx.get(g.as_str()) { b.set(i); } }
        b
    }).collect();

    // M_doc 事前計算
    let t0 = Instant::now();
    let mut m_doc: Vec<f32> = vec![0.0; n * n];
    for i in 0..n {
        for j in i..n {
            let s = doc_bits[i].jaccard(&doc_bits[j]);
            m_doc[i * n + j] = s;
            m_doc[j * n + i] = s;
        }
    }
    eprintln!("M_doc: {}ms", t0.elapsed().as_millis());

    // 1ホップ追加: v_next[j] = Σ_i v[i] × M_doc[i][j]
    let propagate = |v: &[f32]| -> Vec<f32> {
        let mut out = vec![0.0f32; n];
        for i in 0..n {
            if v[i] < 1e-9 { continue; }
            let row = &m_doc[i * n..(i + 1) * n];
            for j in 0..n { out[j] += v[i] * row[j]; }
        }
        out
    };

    // ── クエリ定義 ─────────────────────────────────────────────────
    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅",   "完全OOV (17/18 gram がOOV)"),
        ("失恋 西遊記",      "部分OOV (失恋=OOV, 西遊記=in-vocab)"),
        ("後悔 別れ",        "低OOV   (助詞接続gramのみOOV)"),
        ("子供 愛読書 愛",   "低OOV   (in-vocab gram 多め)"),
    ];

    println!("=== 実験No.17: M^k 冪乗伝播の全段追跡 ===");
    println!("コーパス: {}文  語彙: {}  nwords: {}", n, vocab.len(), nw);
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let oov_n = gq.iter().filter(|g| !gram_idx.contains_key(g.as_str())).count();

        let mut qb = Bitset::new(nw);
        for g in &gq { if let Some(&i) = gram_idx.get(g.as_str()) { qb.set(i); } }

        // M¹
        let m1: Vec<f32> = doc_bits.iter().map(|db| qb.jaccard(db)).collect();

        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("クエリ: \"{}\"  ({})", q_text, label);
        println!("  |G_q|={}  OOV={}", gq.len(), oov_n);
        println!();

        // ホップごとに伝播し観測
        let max_hop = 6usize;
        let mut hops: Vec<Vec<f32>> = Vec::with_capacity(max_hop + 1);
        hops.push(m1.clone());
        for _ in 1..=max_hop {
            let prev = hops.last().unwrap();
            hops.push(propagate(prev));
        }

        // ── 到達文書数・wave front ─────────────────────────────────
        println!("  k  到達文書  新規救済  Σscore    L1変化  rank@10 corr");
        println!("  ─────────────────────────────────────────────────────");
        let mut prev_reached: BTreeSet<usize> = BTreeSet::new();
        let mut prev_scores: Vec<f32> = vec![0.0; n];
        let mut prev_rank: Vec<usize> = vec![];
        for (k, scores) in hops.iter().enumerate() {
            let reached: BTreeSet<usize> = scores.iter().enumerate()
                .filter(|(_, &s)| s > 1e-9).map(|(i, _)| i).collect();
            let new_rescued = reached.difference(&prev_reached).count();
            let total_score: f32 = scores.iter().sum();
            let diff = if k == 0 { 0.0 } else { l1_diff(scores, &prev_scores) };
            let rank = rank_list(scores);
            let corr = if k == 0 { 1.0 } else { rank_corr(&rank, &prev_rank, 10) };
            println!("  {}  {:>5}      {:>4}     {:>8.4}  {:>8.4}  {:.3}",
                k + 1, reached.len(), new_rescued, total_score, diff, corr);
            prev_reached = reached;
            prev_scores = scores.clone();
            prev_rank = rank;
        }
        println!();

        // ── 各ホップ top-5 ─────────────────────────────────────────
        println!("  ── 各ホップ top-5 ────────────────────────────────────");
        for (k, scores) in hops.iter().enumerate() {
            let rank = rank_list(scores);
            if rank.is_empty() { continue; }
            println!("  M^{}:", k + 1);
            for &i in rank.iter().take(5) {
                println!("    [{:.5}] {}", scores[i], shorten(texts[i], 52));
            }
            println!();
        }

        // ── 文書追跡: M¹=0 だった文書がどのホップで浮上したか ─────
        let rescued_docs: Vec<(usize, usize)> = {
            let m1_zero: BTreeSet<usize> = hops[0].iter().enumerate()
                .filter(|(_, &s)| s < 1e-9).map(|(i, _)| i).collect();
            let mut first_hop: Vec<(usize, usize)> = vec![];
            for i in &m1_zero {
                for (k, scores) in hops.iter().enumerate().skip(1) {
                    if scores[*i] > 1e-9 {
                        first_hop.push((*i, k + 1));
                        break;
                    }
                }
            }
            // ホップ k別にグルーピング
            first_hop.sort_by_key(|(_, k)| *k);
            first_hop
        };

        println!("  ── OOV 文書の初登場ホップ (上位スコア順, M^6 時点) ──");
        println!("  ホップ  M^6 score  文書");
        println!("  ──────────────────────────────────────────────────────");
        let m6 = hops.last().unwrap();
        let mut rescue_by_score: Vec<(f32, usize, usize)> = rescued_docs.iter()
            .map(|(i, k)| (m6[*i], *i, *k)).collect();
        rescue_by_score.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        for (score, i, k) in rescue_by_score.iter().take(10) {
            println!("    k={:>2}  [{:.5}]  {}", k, score, shorten(texts[*i], 45));
        }
        println!();
    }

    // ── 収束解析: ランクが安定するのは何ホップ目か? ───────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[収束解析: rank@10 の Spearman 相関 by クエリ]");
    println!();
    println!("クエリ \\ (k→k+1)  M1→2  M2→3  M3→4  M4→5  M5→6");
    println!("─────────────────────────────────────────────────────");
    for (q_text, _) in queries {
        let gq = gram_set(q_text);
        let mut qb = Bitset::new(nw);
        for g in &gq { if let Some(&i) = gram_idx.get(g.as_str()) { qb.set(i); } }
        let m1: Vec<f32> = doc_bits.iter().map(|db| qb.jaccard(db)).collect();
        let mut hops = vec![m1];
        for _ in 0..5 { let p = hops.last().unwrap().clone(); hops.push(propagate(&p)); }
        let corrs: Vec<f64> = (0..5).map(|k| {
            let ra = rank_list(&hops[k]);
            let rb = rank_list(&hops[k + 1]);
            rank_corr(&ra, &rb, 10)
        }).collect();
        let name: String = q_text.chars().take(10).collect();
        println!("  {:12}       {:.3}  {:.3}  {:.3}  {:.3}  {:.3}",
            name, corrs[0], corrs[1], corrs[2], corrs[3], corrs[4]);
    }
    println!();
    println!("[解釈]");
    println!("  相関 > 0.95 = ランクがほぼ固定 (収束)");
    println!("  相関 < 0.5  = 大きく入れ替わり中");
    println!();

    // ── M_doc の冪乗: 文書空間の性質 ────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[M_doc の固有構造: 行和の分布 = 文書の \"ハブ度\"]");
    println!();
    let row_sums: Vec<f32> = (0..n).map(|i|
        m_doc[i * n..(i + 1) * n].iter().sum()
    ).collect();
    let mut hub_rank: Vec<(f32, usize)> = row_sums.iter().enumerate()
        .map(|(i, &s)| (s, i)).collect();
    hub_rank.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("  ハブ度 top-10 (M_doc 行和 = 他文書への接続強度):");
    for (s, i) in hub_rank.iter().take(10) {
        println!("    [{:.3}] {}", s, shorten(texts[*i], 55));
    }
    println!();
    let avg: f32 = row_sums.iter().sum::<f32>() / n as f32;
    let max: f32 = row_sums.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let min: f32 = row_sums.iter().cloned().fold(f32::INFINITY, f32::min);
    println!("  行和: min={:.4}  avg={:.4}  max={:.4}", min, avg, max);
    println!("  → ハブ文書は M^k で \"増幅器\" として機能する");
}
