// 実験No.30: 隣接行列重み付き SVD コンテキスト圧縮
//
// ─── 動機 ──────────────────────────────────────────────────────────
//
//   実験29 の問題点:
//     SVD が文を独立点として扱う
//     → 「〜ながら、〜た」などの節跨ぎ依存が失われる
//     → 同一文書内の連続文を切り離してしまう
//
// ─── 手法 ──────────────────────────────────────────────────────────
//
//   1. 隣接行列 A の構築
//      A[i,j] = α × seq(i,j) + (1-α) × jaccard_gram(i,j)
//
//      seq(i,j): 同文書内で連続 → exp(-|i-j|) の指数減衰
//                異文書           → 0
//
//      jaccard_gram(i,j): 文間の gram Jaccard 類似度
//
//   2. 度行列 D, ラプラシアン L = D - A
//
//   3. 隣接重み付き SVD 行列
//      M_adj[g,s] = M[g,s] × d_norm[s]
//      d_norm[s] = √(1 + Σⱼ A[s,j])  ← 度数で増幅
//
//   4. SVD on M_adj → PCA importance が構造を反映
//
//   5. 選択ペナルティ (グラフラプラシアン正則化)
//      continuity(s, selected) = Σⱼ∈selected A[s,j]
//      composite = idf_q(s) × pca_imp(s) × (1 + λ × continuity(s))
//      → 既選択文の近傍が優先される = 連続セグメント保持
//
// ─── 比較 ──────────────────────────────────────────────────────────
//
//   Mode A: 非圧縮 (exp28 ベースライン)
//   Mode B: SVD 圧縮 (exp29: 隣接なし)
//   Mode C: SVD + 隣接行列 (本実験)

use std::collections::{BTreeSet, HashMap};
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab, long_query_score, shorten};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

// ── ユーティリティ ───────────────────────────────────────────────
fn jaccard_bits(a: &DocBits, b: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..a.words.len().min(b.words.len()) {
        inter += (a.words[i] & b.words[i]).count_ones();
        union_ += (a.words[i] | b.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

fn norm(v: &[f32]) -> f32 { v.iter().map(|x| x * x).sum::<f32>().sqrt() }
fn normalize(v: &mut [f32]) { let n = norm(v); if n > 1e-12 { for x in v.iter_mut() { *x /= n; } } }

// ── SVD power iteration ─────────────────────────────────────────
struct SvdResult { sigma: Vec<f32>, v: Vec<Vec<f32>> }

fn svd_power(m: &[f32], rows: usize, cols: usize, rank: usize, iters: usize) -> SvdResult {
    let r = rank.min(rows).min(cols);
    let mut sigma = Vec::with_capacity(r);
    let mut v_vecs = Vec::with_capacity(r);
    let mut a = m.to_vec();

    for k in 0..r {
        let mut v = (0..cols).map(|j| (((j * 7 + k * 13 + 17) % 97) as f32 - 48.0)).collect::<Vec<_>>();
        normalize(&mut v);
        let mut u = vec![0.0f32; rows];
        let mut sig = 0.0f32;

        for _ in 0..iters {
            for i in 0..rows {
                u[i] = (0..cols).map(|j| a[i * cols + j] * v[j]).sum();
            }
            sig = norm(&u);
            if sig < 1e-12 { break; }
            for x in u.iter_mut() { *x /= sig; }
            for j in 0..cols {
                v[j] = (0..rows).map(|i| a[i * cols + j] * u[i]).sum();
            }
            let vn = norm(&v);
            if vn < 1e-12 { break; }
            for x in v.iter_mut() { *x /= vn; }
        }
        sigma.push(sig);
        v_vecs.push(v.clone());
        for i in 0..rows { for j in 0..cols { a[i * cols + j] -= sig * u[i] * v[j]; } }
    }
    SvdResult { sigma, v: v_vecs }
}

// ── 文分割 (句点 + 読点) ────────────────────────────────────────
// 文末区切り: 。！？…
// 節区切り: 、 (読点) — 最小長 >= 6文字の節のみ
fn split_sentences(text: &str) -> Vec<&str> {
    let hard = ['。', '！', '？', '…'];    // 文末 (必ず切る)
    let soft = ['、'];                     // 読点 (節が長い場合のみ切る)
    const MIN_CLAUSE_CHARS: usize = 6;

    let mut result = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();

    for (i, c) in &chars {
        let is_hard = hard.contains(c);
        let is_soft = soft.contains(c);
        if is_hard || is_soft {
            let end = i + c.len_utf8();
            let seg = text[start..end].trim();
            let seg_len = seg.chars().count();
            // 硬い区切り → 常に切る (最低4文字)
            // 柔らかい区切り → 節が長い場合のみ
            if is_hard && seg_len >= 4 {
                result.push(seg);
                start = end;
            } else if is_soft && seg_len >= MIN_CLAUSE_CHARS {
                result.push(seg);
                start = end;
            }
        }
    }
    let tail = text[start..].trim();
    if tail.chars().count() >= 4 { result.push(tail); }
    if result.is_empty() { result.push(text); }
    result
}

// ── 隣接行列構築 ─────────────────────────────────────────────────
fn build_adjacency(
    sentences: &[(&str, usize)], // (text, doc_idx)
    sent_bits: &[DocBits],
    alpha: f32, // seq 重みの割合
    decay: f32, // 距離減衰係数
) -> Vec<Vec<f32>> {
    let n = sentences.len();
    let mut a = vec![vec![0.0f32; n]; n];

    for i in 0..n {
        for j in (i + 1)..n {
            let (_, di) = sentences[i];
            let (_, dj) = sentences[j];

            // 逐次近接重み (同一文書内のみ)
            let seq_w = if di == dj {
                let dist = (i as isize - j as isize).unsigned_abs() as f32;
                (-(dist - 1.0) * decay).exp() // 隣接=1.0, 1離=exp(-decay), ...
            } else {
                0.0
            };

            // gram Jaccard 意味的近接
            let jac_w = jaccard_bits(&sent_bits[i], &sent_bits[j]);

            let w = alpha * seq_w + (1.0 - alpha) * jac_w;
            a[i][j] = w;
            a[j][i] = w;
        }
    }
    a
}

// ── nonce mask ──────────────────────────────────────────────────
fn build_nonce_mask(gram_lists: &[BTreeSet<String>], vocab: &Vocab) -> Vec<u64> {
    let mut df: HashMap<&str, u32> = HashMap::new();
    for gl in gram_lists { for g in gl { *df.entry(g.as_str()).or_default() += 1; } }
    let mut mask = vec![0u64; vocab.nw];
    for (i, term) in vocab.terms.iter().enumerate() {
        if df.get(term.as_str()).copied().unwrap_or(0) == 1 {
            mask[i / 64] |= 1u64 << (i % 64);
        }
    }
    mask
}

// ── 検索 (exp28/29 と同じ) ──────────────────────────────────────
fn retrieve<'a>(
    query: &str,
    texts: &[&'a str],
    doc_bits: &[DocBits],
    vocab: &Vocab,
    nonce_mask: &[u64],
    idf_lin: &[f32],
    max_docs: usize,
    cov_threshold: f32,
) -> Vec<(usize, &'a str, f32, u8, u32)> {
    let gq = gram_set(query);
    let q_size = gq.len();
    let qb = vocab.to_docbits(&gq);
    let is_long = q_size >= 20;
    let n = texts.len();

    let nonce_hits: Vec<u32> = doc_bits.iter().map(|db| {
        qb.words.iter().zip(&db.words).zip(nonce_mask)
            .map(|((q, d), nm)| (q & d & nm).count_ones()).sum()
    }).collect();
    let jaccards: Vec<f32> = doc_bits.iter().map(|db| jaccard_bits(&qb, db)).collect();
    let best_j = jaccards.iter().cloned().fold(0.0f32, f32::max);
    let adaptive_min = (best_j * 0.15).max(if is_long { 0.005 } else { 0.02 });

    let scores: Vec<f32> = if is_long {
        doc_bits.iter().map(|db| { let (sc, _, _) = long_query_score(&qb, db, &vocab.idf_sq, q_size); sc }).collect()
    } else { jaccards.clone() };

    let mut candidates: Vec<(usize, f32)> = (0..n)
        .filter(|&i| (scores[i] > 1e-9 || nonce_hits[i] > 0) && jaccards[i] >= adaptive_min)
        .map(|i| {
            let adj = if nonce_hits[i] > 0 { nonce_hits[i] as f32 * 10.0 + scores[i] } else { scores[i] };
            (i, adj)
        })
        .collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    candidates.truncate(max_docs * 3);

    let mut remaining = qb.words.clone();
    let q_total_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w];
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();

    let mut selected = Vec::new();
    let mut used = vec![false; candidates.len()];
    let mut cum_idf = 0.0f32;

    for _ in 0..max_docs {
        let best = candidates.iter().enumerate().filter(|(ci, _)| !used[*ci])
            .map(|(ci, (di, _))| {
                let db = &doc_bits[*di];
                let gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32; let mut bits = remaining[w] & db.words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                (ci, gain)
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        if let Some((bi, gain)) = best {
            if gain < 1e-9 { break; }
            let (di, _) = candidates[bi];
            for w in 0..vocab.nw { remaining[w] &= !doc_bits[di].words[w]; }
            cum_idf += gain;
            used[bi] = true;
            let tier: u8 = if nonce_hits[di] > 0 { 1 } else { 2 };
            selected.push((di, texts[di], jaccards[di], tier, nonce_hits[di]));
            if cum_idf / q_total_idf.max(1e-9) >= cov_threshold { break; }
        } else { break; }
    }
    selected
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
     .replace('\r', "\\r").replace('\t', "\\t")
}

fn divider() { println!("{}", "━".repeat(72)); }

// ── コンプレッサー (Mode B=plain SVD / Mode C=adjacency SVD) ───
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode { Plain, Adjacency }

fn compress_sentences(
    all_sentences: &[(&str, usize)],
    sent_bits: &[DocBits],
    qb: &DocBits,
    vocab: &Vocab,
    idf_lin: &[f32],
    cov_threshold: f32,
    mode: Mode,
) -> (Vec<usize>, f32) {
    let n_sents = all_sentences.len();
    if n_sents == 0 { return (vec![], 0.0); }

    // クエリ idf 合計
    let total_query_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w];
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();

    // 各文のクエリ IDF 覆い (PCA importance 計算の参考用 — 将来拡張のため保持)
    let _sent_query_idf: Vec<f32> = sent_bits.iter().map(|sb| {
        (0..vocab.nw).map(|w| {
            let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w] & sb.words[w];
            while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
        }).sum()
    }).collect();

    // active gram
    let active_grams: Vec<usize> = (0..vocab.terms.len())
        .filter(|&gi| { let w = gi / 64; let b = gi % 64;
            w < qb.words.len() && (qb.words[w] >> b) & 1 == 1 })
        .collect();
    let n_active = active_grams.len();
    if n_active == 0 { return (vec![], 0.0); }

    // ── 隣接行列 & 度数 (Mode C のみ) ──────────────────────────
    let adjacency = if mode == Mode::Adjacency {
        build_adjacency(all_sentences, sent_bits, 0.7, 1.0)
    } else {
        vec![vec![0.0f32; n_sents]; n_sents]
    };

    let degree: Vec<f32> = (0..n_sents).map(|i| adjacency[i].iter().sum()).collect();

    // ── IDF 重み付き gram×文 行列 ────────────────────────────────
    // Mode C: 度数で列をスケール M_adj[g,s] = M[g,s] × √(1 + degree[s])
    let mut mat = vec![0.0f32; n_active * n_sents];
    for (ri, &gi) in active_grams.iter().enumerate() {
        let w = gi / 64; let b = gi % 64;
        let idf_val = idf_lin[gi];
        for si in 0..n_sents {
            if w < sent_bits[si].words.len() && (sent_bits[si].words[w] >> b) & 1 == 1 {
                let deg_weight = if mode == Mode::Adjacency {
                    (1.0 + degree[si]).sqrt()
                } else { 1.0 };
                mat[ri * n_sents + si] = idf_val * deg_weight;
            }
        }
    }

    // ── SVD ──────────────────────────────────────────────────────
    let rank = n_sents.min(n_active).min(6);
    let svd = svd_power(&mat, n_active, n_sents, rank, 120);

    // ── PCA importance ──────────────────────────────────────────
    let mut pca_imp: Vec<f32> = vec![0.0; n_sents];
    for k in 0..svd.sigma.len() {
        for si in 0..n_sents { pca_imp[si] += svd.sigma[k] * svd.v[k][si].abs(); }
    }
    let max_imp = pca_imp.iter().cloned().fold(0.0f32, f32::max);
    if max_imp > 0.0 { for v in pca_imp.iter_mut() { *v /= max_imp; } }

    // ── greedy 選択 with optional adjacency continuity bonus ────
    //
    // Mode B (plain):
    //   composite = idf_gain × (0.5 + 0.5 × pca_imp)
    //   → IDF gain = 0 の文は選択されない (構造が切れる)
    //
    // Mode C (adjacency):
    //   composite = idf_gain × (0.5 + 0.5 × pca_imp)
    //             + γ × continuity × norm_idf
    //   → 隣接ボーナス加算: 既選択文の隣接文は IDF=0 でも引き込まれる
    //   norm_idf = Σ idf(g) for g in sent (文の総情報量)
    //   continuity = Σⱼ∈selected A[si, j]
    let gamma = if mode == Mode::Adjacency { 0.15f32 } else { 0.0f32 };

    // 各文の総 IDF (正規化用)
    let sent_total_idf: Vec<f32> = sent_bits.iter().map(|sb| {
        (0..vocab.nw).map(|w| {
            let base = w * 64; let mut s = 0.0f32; let mut bits = sb.words[w];
            while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
        }).sum()
    }).collect();

    let mut remaining_q = qb.words.clone();
    let mut selected: Vec<usize> = Vec::new();
    let mut cum_q_idf = 0.0f32;

    loop {
        // continuity bonus for each candidate
        let continuity: Vec<f32> = (0..n_sents).map(|si| {
            selected.iter().map(|&sj| adjacency[si][sj]).sum::<f32>()
        }).collect();

        // 未選択かつ gain > 0 の候補をスコアで並べる
        let mut cand_scores: Vec<(usize, f32)> = (0..n_sents)
            .filter(|si| !selected.contains(si))
            .map(|si| {
                let idf_gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining_q[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                // Mode B: 乗法 (IDF=0 の文は選択不可)
                // Mode C: 加法隣接ボーナス (IDF=0 でも隣接なら文脈として引き込む)
                let composite = idf_gain * (0.5 + 0.5 * pca_imp[si])
                    + gamma * continuity[si] * sent_total_idf[si];
                (si, composite)
            })
            .collect();
        cand_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        let best = cand_scores.first().copied();
        match best {
            None => break,
            Some((si, score)) if score < 1e-9 => { let _ = si; break; }
            Some((si, _)) => {
                // gain = remaining ∩ sent のIDF (除去前に計算)
                let gain_idf: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining_q[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                for w in 0..vocab.nw { remaining_q[w] &= !sent_bits[si].words[w]; }
                cum_q_idf += gain_idf;
                selected.push(si);
                if cum_q_idf / total_query_idf.max(1e-9) >= cov_threshold { break; }
            }
        }
    }

    selected.sort();
    let info_preserved = cum_q_idf / total_query_idf.max(1e-9);
    (selected, info_preserved)
}

// ── セグメント連続性評価 ─────────────────────────────────────────
// 選択された文集合において、同一文書内の連続セグメント数を計算
fn count_contiguous_segments(selected: &[usize], all_sentences: &[(&str, usize)]) -> usize {
    if selected.is_empty() { return 0; }
    let mut segments = 1;
    for w in selected.windows(2) {
        let (_, di) = all_sentences[w[0]];
        let (_, dj) = all_sentences[w[1]];
        // 同文書 & 連続でなければ新セグメント
        if di != dj || w[1] != w[0] + 1 { segments += 1; }
    }
    segments
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();
    let nonce_mask = build_nonce_mask(&gram_lists, &vocab);

    println!("=== 実験No.30: 隣接行列重み付き SVD コンテキスト圧縮 ===");
    println!("コーパス: {}文  語彙: {}  nw: {}\n", n, vocab.terms.len(), vocab.nw);

    let test_cases: &[(&str, &str, usize, f32)] = &[
        (
            "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
            "芥川龍之介の文学論・読書論", 4, 0.90,
        ),
        (
            "失恋 孤独 後悔 別れ",
            "芥川龍之介の感情・心情描写", 5, 0.80,
        ),
        (
            "子供の時の愛読書は西遊記が第一であった。比喩談としてこれほどの傑作は西洋には一つもないと思ふ",
            "芥川龍之介の文学論", 3, 0.95,
        ),
        (
            "金花は仕方なく後悔しながら頭を振つた",
            "芥川龍之介の心情描写", 4, 0.80,
        ),
    ];

    std::fs::create_dir_all(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../experiment-30/contexts")
    ).ok();

    let mut stat_b = CompStat::default();
    let mut stat_c = CompStat::default();

    for (qi, (query, domain, max_docs, cov_thr)) in test_cases.iter().enumerate() {
        divider();
        println!("【クエリ {}】{}", qi + 1, query);

        let retrieved = retrieve(
            query, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin,
            *max_docs, *cov_thr,
        );
        if retrieved.is_empty() { println!("  (ヒットなし)\n"); continue; }

        let mut all_sentences: Vec<(&str, usize)> = Vec::new();
        for (ri, (_, text, _, _, _)) in retrieved.iter().enumerate() {
            for s in split_sentences(text) { all_sentences.push((s, ri)); }
        }
        let n_sents = all_sentences.len();

        let sent_bits: Vec<DocBits> = all_sentences.iter()
            .map(|(s, _)| vocab.to_docbits(&gram_set(s)))
            .collect();
        let qb = vocab.to_docbits(&gram_set(query));

        let original_chars: usize = retrieved.iter().map(|(_, t, _, _, _)| t.chars().count()).sum();

        // ── 隣接行列を表示 ──────────────────────────────────────
        let adj = build_adjacency(&all_sentences, &sent_bits, 0.7, 1.0);
        println!("\n  ── 隣接行列 A[i,j] (α=0.7 seq + 0.3 gram) ──");
        print!("        ");
        for si in 0..n_sents { print!(" s{:<3}", si + 1); }
        println!();
        for si in 0..n_sents {
            print!("    s{}: ", si + 1);
            for sj in 0..n_sents {
                if si == sj { print!("  ─  "); }
                else { print!(" {:.2}", adj[si][sj]); }
            }
            let (text, doc_idx) = all_sentences[si];
            println!("  [doc{}] 「{}」", doc_idx + 1, shorten(text, 20));
        }
        println!();

        // ── Mode B: plain SVD ────────────────────────────────────
        let (sel_b, info_b) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Plain,
        );
        let chars_b: usize = sel_b.iter().map(|&si| all_sentences[si].0.chars().count()).sum();
        let segs_b = count_contiguous_segments(&sel_b, &all_sentences);

        // ── Mode C: adjacency SVD ────────────────────────────────
        let (sel_c, info_c) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Adjacency,
        );
        let chars_c: usize = sel_c.iter().map(|&si| all_sentences[si].0.chars().count()).sum();
        let segs_c = count_contiguous_segments(&sel_c, &all_sentences);

        println!("  ── 圧縮比較 ──");
        println!("    {:20}  {:>6}  {:>6}  {:>6}  {:>6}  {:>8}",
            "Mode", "文字数", "圧縮率", "情保率", "断片", "連続度");
        println!("    {:─<20}  {:─>6}  {:─>6}  {:─>6}  {:─>6}  {:─>8}", "", "", "", "", "", "");
        println!("    {:20}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8}",
            "A: 非圧縮", original_chars, 100.0, 100.0, retrieved.len(), "─");
        println!("    {:20}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}",
            "B: SVD plain",
            chars_b, chars_b as f32 / original_chars.max(1) as f32 * 100.0,
            info_b * 100.0, segs_b,
            1.0 - (segs_b as f32 / sel_b.len().max(1) as f32));
        println!("    {:20}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}",
            "C: SVD+隣接",
            chars_c, chars_c as f32 / original_chars.max(1) as f32 * 100.0,
            info_c * 100.0, segs_c,
            1.0 - (segs_c as f32 / sel_c.len().max(1) as f32));
        println!();

        // 選択文の表示
        println!("  ── Mode B 選択文 ──");
        for &si in &sel_b {
            let (sent, doc_idx) = all_sentences[si];
            println!("    [doc{}/s{}] 「{}」", doc_idx + 1, si + 1, sent);
        }
        println!();
        println!("  ── Mode C 選択文 (隣接重み付き) ──");
        for &si in &sel_c {
            let (sent, doc_idx) = all_sentences[si];
            println!("    [doc{}/s{}] 「{}」", doc_idx + 1, si + 1, sent);
        }
        println!();

        // 差分表示
        let diff_b: Vec<usize> = sel_b.iter().filter(|si| !sel_c.contains(si)).copied().collect();
        let diff_c: Vec<usize> = sel_c.iter().filter(|si| !sel_b.contains(si)).copied().collect();
        if !diff_b.is_empty() || !diff_c.is_empty() {
            println!("  ── 差分 (B→C の変化) ──");
            for &si in &diff_b {
                println!("    [-B] 「{}」", all_sentences[si].0);
            }
            for &si in &diff_c {
                println!("    [+C] 「{}」", all_sentences[si].0);
            }
            println!();
        }

        // JSON 出力 (LLM 比較用)
        let make_passages = |sel: &[usize]| -> String {
            sel.iter().map(|&si| {
                let (sent, doc_idx) = all_sentences[si];
                format!("[{}] {}", doc_idx + 1, sent)
            }).collect::<Vec<_>>().join("\n")
        };

        let system_msg = format!(
            "あなたは{}に詳しいアシスタントです。\n\
            ルール:\n\
            1. 回答は参照文書の記述のみに基づくこと。文書の表現をできるだけそのまま引用すること。\n\
            2. 独自の解釈・推測・修辞的表現を加えないこと。\n\
            3. クエリの語句が参照文書に見つからない場合、「○○は文書に記載なし」と明記すること。\n\
            4. 回答は簡潔に。",
            domain,
        );

        let ref_full: String = (1..=retrieved.len()).map(|i| format!("[{}]", i)).collect::<Vec<_>>().join("");
        let instruction = format!("上記{}を根拠として回答してください。使用した文書番号を末尾に記載してください。", ref_full);

        let json = serde_json_mini(&[
            ("query", &escape_json(query)),
            ("domain", &escape_json(domain)),
            ("original_chars", &original_chars.to_string()),
            ("chars_b", &chars_b.to_string()),
            ("chars_c", &chars_c.to_string()),
            ("info_b", &format!("{:.3}", info_b)),
            ("info_c", &format!("{:.3}", info_c)),
            ("segs_b", &segs_b.to_string()),
            ("segs_c", &segs_c.to_string()),
            ("continuity_b", &format!("{:.3}", 1.0 - segs_b as f32 / sel_b.len().max(1) as f32)),
            ("continuity_c", &format!("{:.3}", 1.0 - segs_c as f32 / sel_c.len().max(1) as f32)),
            ("system", &escape_json(&system_msg)),
            ("passages_full", &escape_json(&make_passages(&(0..n_sents).collect::<Vec<_>>()))),
            ("passages_b", &escape_json(&make_passages(&sel_b))),
            ("passages_c", &escape_json(&make_passages(&sel_c))),
            ("instruction", &escape_json(&instruction)),
        ]);

        let path = format!("{}/../../experiment-30/contexts/context_{}.json",
            env!("CARGO_MANIFEST_DIR"), qi + 1);
        std::fs::write(&path, &json).expect("JSON write failed");
        eprintln!("  wrote {}", path);

        stat_b.push(chars_b as f32 / original_chars.max(1) as f32, info_b, segs_b as f32 / sel_b.len().max(1) as f32);
        stat_c.push(chars_c as f32 / original_chars.max(1) as f32, info_c, segs_c as f32 / sel_c.len().max(1) as f32);
    }

    divider();
    println!("【総合統計 (4クエリ平均)】\n");
    println!("  {:20}  {:>8}  {:>8}  {:>8}",
        "", "圧縮率", "情報保持", "連続度");
    println!("  {:─<20}  {:─>8}  {:─>8}  {:─>8}", "", "", "", "");
    println!("  {:20}  {:>7.1}%  {:>7.1}%  {:>8}",
        "B: SVD plain",
        stat_b.avg_ratio() * 100.0, stat_b.avg_info() * 100.0, "─");
    println!("  {:20}  {:>7.1}%  {:>7.1}%  {:>7.3}",
        "C: SVD+隣接",
        stat_c.avg_ratio() * 100.0, stat_c.avg_info() * 100.0,
        1.0 - stat_c.avg_frag());
    println!();

    println!("  ── 連続度の解釈 ──");
    println!("    1.0 = 全選択文が1つの連続セグメント (完全に連続)");
    println!("    0.5 = 選択文の半分が断片化");
    println!("    0.0 = 全文が孤立した断片");
}

// ── 統計ヘルパー ─────────────────────────────────────────────────
#[derive(Default)]
struct CompStat { sum_ratio: f32, sum_info: f32, sum_frag: f32, n: usize }
impl CompStat {
    fn push(&mut self, ratio: f32, info: f32, frag: f32) {
        self.sum_ratio += ratio; self.sum_info += info;
        self.sum_frag += frag; self.n += 1;
    }
    fn avg_ratio(&self) -> f32 { if self.n == 0 { 0.0 } else { self.sum_ratio / self.n as f32 } }
    fn avg_info(&self)  -> f32 { if self.n == 0 { 0.0 } else { self.sum_info  / self.n as f32 } }
    fn avg_frag(&self)  -> f32 { if self.n == 0 { 0.0 } else { self.sum_frag  / self.n as f32 } }
}

// ── 最小 JSON 生成 ───────────────────────────────────────────────
fn serde_json_mini(fields: &[(&str, &str)]) -> String {
    let inner = fields.iter()
        .map(|(k, v)| {
            if v.chars().next().map(|c| c.is_ascii_digit() || c == '-').unwrap_or(false)
                && v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-')
            {
                format!("\"{}\":{}", k, v)
            } else {
                format!("\"{}\":\"{}\"", k, v)
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{}}}", inner)
}
