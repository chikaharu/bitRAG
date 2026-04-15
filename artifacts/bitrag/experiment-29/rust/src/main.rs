// 実験No.29: RAGコンテキスト圧縮 — SVD/PCA on bit matrices
//
// ─── 理論 ──────────────────────────────────────────────────────────
//
//   検索で得た k 文書の gram ビット行列 M ∈ {0,1}^{V×k} に対し
//   SVD: M = UΣV^T を計算。
//
//   圧縮戦略:
//     (A) 文レベル SVD 圧縮
//         文書を文に分割 → gram×文 行列 S に SVD
//         上位 r 特異ベクトルで情報量が最大の文を選択
//
//     (B) Gram-level PCA 圧縮
//         各 gram を PCA 主成分に射影 → 寄与度で gram を重み付け
//         低寄与 gram を含む部分文字列を省略
//
//     (C) Cross-doc 冗長除去
//         V^T の行ベクトル (文書の潜在表現) の cos 類似度で
//         冗長文書を検出・マージ
//
//   実装: 小行列 (k < 10 文, V < 数千 gram) なので power iteration で十分
//
// ─── 評価指標 ──────────────────────────────────────────────────────
//
//   1. 圧縮率 = compressed_tokens / original_tokens
//   2. 情報保持率 = preserved_gram_idf / total_gram_idf
//   3. LLM 応答品質 (後段で比較)

use std::collections::{BTreeSet, HashMap};
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    long_query_score, shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

fn jaccard(a: &DocBits, b: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..a.words.len().min(b.words.len()) {
        inter += (a.words[i] & b.words[i]).count_ones();
        union_ += (a.words[i] | b.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

// ── SVD via power iteration ─────────────────────────────────────
// M: dense f32 matrix [rows × cols], row-major
// Returns (U, sigma, V) truncated to rank r
fn svd_power(m: &[f32], rows: usize, cols: usize, rank: usize, iters: usize) -> SvdResult {
    let r = rank.min(rows).min(cols);
    let mut u_vecs: Vec<Vec<f32>> = Vec::with_capacity(r);
    let mut sigmas: Vec<f32> = Vec::with_capacity(r);
    let mut v_vecs: Vec<Vec<f32>> = Vec::with_capacity(r);

    // deflated copy
    let mut a: Vec<f32> = m.to_vec();

    for _ in 0..r {
        // random init for v
        let mut v = vec![0.0f32; cols];
        for (j, vj) in v.iter_mut().enumerate() {
            *vj = ((j * 7 + 13) % 97) as f32 - 48.0;
        }
        normalize(&mut v);

        let mut u = vec![0.0f32; rows];
        let mut sigma = 0.0f32;

        for _ in 0..iters {
            // u = A * v
            for i in 0..rows {
                u[i] = 0.0;
                for j in 0..cols {
                    u[i] += a[i * cols + j] * v[j];
                }
            }
            sigma = norm(&u);
            if sigma < 1e-12 { break; }
            for ui in u.iter_mut() { *ui /= sigma; }

            // v = A^T * u
            for j in 0..cols {
                v[j] = 0.0;
                for i in 0..rows {
                    v[j] += a[i * cols + j] * u[i];
                }
            }
            let vn = norm(&v);
            if vn < 1e-12 { break; }
            for vj in v.iter_mut() { *vj /= vn; }
        }

        u_vecs.push(u.clone());
        sigmas.push(sigma);
        v_vecs.push(v.clone());

        // deflate: A -= sigma * u * v^T
        for i in 0..rows {
            for j in 0..cols {
                a[i * cols + j] -= sigma * u[i] * v[j];
            }
        }
    }

    SvdResult { u: u_vecs, sigma: sigmas, v: v_vecs }
}

struct SvdResult {
    u: Vec<Vec<f32>>,     // left singular vectors [r][rows]
    sigma: Vec<f32>,      // singular values [r]
    v: Vec<Vec<f32>>,     // right singular vectors [r][cols]
}

fn norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

fn normalize(v: &mut [f32]) {
    let n = norm(v);
    if n > 1e-12 {
        for x in v.iter_mut() { *x /= n; }
    }
}

// ── 文分割 ──────────────────────────────────────────────────────
fn split_sentences(text: &str) -> Vec<&str> {
    let delimiters = ['。', '、', '！', '？', '…', '─'];
    let mut result = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if delimiters.contains(&c) {
            let end = i + c.len_utf8();
            let seg = text[start..end].trim();
            if !seg.is_empty() && seg.chars().count() >= 3 {
                result.push(seg);
            }
            start = end;
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() && tail.chars().count() >= 3 {
        result.push(tail);
    }
    if result.is_empty() {
        result.push(text);
    }
    result
}

// ── nonce mask ──────────────────────────────────────────────────
fn build_nonce_mask(gram_lists: &[BTreeSet<String>], vocab: &Vocab) -> Vec<u64> {
    let mut df: HashMap<&str, u32> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.as_str()).or_default() += 1; }
    }
    let mut mask = vec![0u64; vocab.nw];
    for (i, term) in vocab.terms.iter().enumerate() {
        if df.get(term.as_str()).copied().unwrap_or(0) == 1 {
            mask[i / 64] |= 1u64 << (i % 64);
        }
    }
    mask
}

// ── 検索 (exp28 から簡略化) ─────────────────────────────────────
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
            .map(|((q, d), nm)| (q & d & nm).count_ones())
            .sum()
    }).collect();

    let jaccards: Vec<f32> = doc_bits.iter().map(|db| jaccard(&qb, db)).collect();
    let best_j = jaccards.iter().cloned().fold(0.0f32, f32::max);
    let adaptive_min = (best_j * 0.15).max(if is_long { 0.005 } else { 0.02 });

    let scores: Vec<f32> = if is_long {
        doc_bits.iter().map(|db| {
            let (sc, _, _) = long_query_score(&qb, db, &vocab.idf_sq, q_size);
            sc
        }).collect()
    } else {
        jaccards.clone()
    };

    let mut candidates: Vec<(usize, f32)> = (0..n)
        .filter(|&i| (scores[i] > 1e-9 || nonce_hits[i] > 0) && jaccards[i] >= adaptive_min)
        .map(|i| {
            let adj = if nonce_hits[i] > 0 { nonce_hits[i] as f32 * 10.0 + scores[i] } else { scores[i] };
            (i, adj)
        })
        .collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    candidates.truncate(max_docs * 3);

    // greedy IDF² cover
    let mut remaining = qb.words.clone();
    let q_total_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64;
        let mut s = 0.0f32;
        let mut bits = qb.words[w];
        while bits != 0 {
            s += idf_lin[base + bits.trailing_zeros() as usize];
            bits &= bits - 1;
        }
        s
    }).sum();

    let mut selected = Vec::new();
    let mut used = vec![false; candidates.len()];
    let mut cum_idf = 0.0f32;

    for _ in 0..max_docs {
        let best = candidates.iter().enumerate()
            .filter(|(ci, _)| !used[*ci])
            .map(|(ci, (di, _))| {
                let db = &doc_bits[*di];
                let gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64;
                    let mut s = 0.0f32;
                    let mut bits = remaining[w] & db.words[w];
                    while bits != 0 {
                        s += idf_lin[base + bits.trailing_zeros() as usize];
                        bits &= bits - 1;
                    }
                    s
                }).sum();
                (ci, gain)
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        if let Some((bi, gain)) = best {
            if gain < 1e-9 { break; }
            let (di, _) = candidates[bi];
            for w in 0..vocab.nw {
                remaining[w] &= !doc_bits[di].words[w];
            }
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
    s.replace('\\', "\\\\")
     .replace('"', "\\\"")
     .replace('\n', "\\n")
     .replace('\r', "\\r")
     .replace('\t', "\\t")
}

fn divider() { println!("{}", "━".repeat(70)); }

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();
    let nonce_mask = build_nonce_mask(&gram_lists, &vocab);

    println!("=== 実験No.29: RAGコンテキスト圧縮 (SVD/PCA on bit matrices) ===");
    println!("コーパス: {}文  語彙: {}  nw: {}\n", n, vocab.terms.len(), vocab.nw);

    let test_cases: &[(&str, &str, usize, f32)] = &[
        (
            "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
            "芥川龍之介の文学論",
            4, 0.90,
        ),
        (
            "失恋 孤独 後悔 別れ",
            "芥川龍之介の感情描写",
            5, 0.80,
        ),
        (
            "子供の時の愛読書は西遊記が第一であった。比喩談としてこれほどの傑作は西洋には一つもないと思ふ",
            "芥川龍之介の文学論",
            3, 0.95,
        ),
    ];

    // ── 全体圧縮率統計 ──────────────────────────────────────────
    let mut total_original_chars = 0usize;
    let mut total_compressed_chars = 0usize;
    let mut total_info_preserved = 0.0f32;
    let mut total_queries = 0usize;

    std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/../../experiment-29/contexts")).ok();

    for (qi, (query, domain, max_docs, cov_thr)) in test_cases.iter().enumerate() {
        divider();
        println!("【クエリ {}】{}", qi + 1, query);
        println!();

        let retrieved = retrieve(
            query, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin,
            *max_docs, *cov_thr,
        );

        if retrieved.is_empty() {
            println!("  (ヒットなし)\n");
            continue;
        }

        // ── (A) 文レベル分割 ─────────────────────────────────────
        println!("  ── 検索結果 ({} 文書) ──", retrieved.len());
        let mut all_sentences: Vec<(&str, usize)> = Vec::new(); // (sentence, doc_idx)
        for (ri, (di, text, jac, tier, nce)) in retrieved.iter().enumerate() {
            let sents = split_sentences(text);
            println!("    [{}] (tier={}, J={:.4}, nce={}) {} → {}文に分割",
                ri + 1, tier, jac, nce, shorten(text, 30), sents.len());
            for s in &sents {
                println!("        「{}」", shorten(s, 40));
            }
            for s in sents {
                all_sentences.push((s, ri));
            }
        }
        println!();

        let n_sents = all_sentences.len();
        if n_sents == 0 { continue; }

        // ── gram ビット行列構築 (V × n_sents) ───────────────────
        let sent_grams: Vec<BTreeSet<String>> = all_sentences.iter()
            .map(|(s, _)| gram_set(s))
            .collect();
        let sent_bits: Vec<DocBits> = sent_grams.iter()
            .map(|gl| vocab.to_docbits(gl))
            .collect();

        // クエリ gram
        let qg = gram_set(query);
        let qb = vocab.to_docbits(&qg);

        // 各文の IDF 合計 (クエリとの共通 gram の IDF)
        let sent_query_idf: Vec<f32> = sent_bits.iter().map(|sb| {
            (0..vocab.nw).map(|w| {
                let base = w * 64;
                let mut s = 0.0f32;
                let mut bits = qb.words[w] & sb.words[w];
                while bits != 0 {
                    s += idf_lin[base + bits.trailing_zeros() as usize];
                    bits &= bits - 1;
                }
                s
            }).sum()
        }).collect();

        // 各文の総 IDF
        let sent_total_idf: Vec<f32> = sent_bits.iter().map(|sb| {
            (0..vocab.nw).map(|w| {
                let base = w * 64;
                let mut s = 0.0f32;
                let mut bits = sb.words[w];
                while bits != 0 {
                    s += idf_lin[base + bits.trailing_zeros() as usize];
                    bits &= bits - 1;
                }
                s
            }).sum()
        }).collect();

        let total_query_idf: f32 = (0..vocab.nw).map(|w| {
            let base = w * 64;
            let mut s = 0.0f32;
            let mut bits = qb.words[w];
            while bits != 0 {
                s += idf_lin[base + bits.trailing_zeros() as usize];
                bits &= bits - 1;
            }
            s
        }).sum();

        // ── (B) SVD on IDF-weighted gram × sentence matrix ─────
        // 行: クエリに含まれる gram (active)
        // 列: 文
        // 値: idf(g) × bit(g, sent)
        let active_grams: Vec<usize> = (0..vocab.terms.len())
            .filter(|&gi| {
                let w = gi / 64;
                let b = gi % 64;
                w < qb.words.len() && (qb.words[w] >> b) & 1 == 1
            })
            .collect();
        let n_active = active_grams.len();

        println!("  ── SVD 分析 ──");
        println!("    行列サイズ: {}(active gram) × {}(文)", n_active, n_sents);

        if n_active == 0 || n_sents == 0 {
            println!("    (空行列 → スキップ)\n");
            continue;
        }

        // 行列構築 [n_active × n_sents], row-major
        let mut mat = vec![0.0f32; n_active * n_sents];
        for (ri, &gi) in active_grams.iter().enumerate() {
            let w = gi / 64;
            let b = gi % 64;
            let idf_val = idf_lin[gi];
            for si in 0..n_sents {
                if w < sent_bits[si].words.len() && (sent_bits[si].words[w] >> b) & 1 == 1 {
                    mat[ri * n_sents + si] = idf_val;
                }
            }
        }

        // SVD
        let rank = n_sents.min(n_active).min(5);
        let svd = svd_power(&mat, n_active, n_sents, rank, 100);

        println!("    特異値: {:?}", svd.sigma.iter().map(|s| format!("{:.2}", s)).collect::<Vec<_>>());

        // エネルギー分布
        let total_energy: f32 = svd.sigma.iter().map(|s| s * s).sum();
        let mut cum_energy = 0.0f32;
        println!("    エネルギー分布:");
        for (k, &s) in svd.sigma.iter().enumerate() {
            cum_energy += s * s;
            let pct = cum_energy / total_energy.max(1e-9) * 100.0;
            let bar_len = (pct / 5.0) as usize;
            println!("      σ_{}: {:.2}  累積: {:.1}%  {}",
                k + 1, s, pct, "█".repeat(bar_len));
        }
        println!();

        // ── (C) PCA-based sentence importance ──────────────────
        // 各文の "PCA importance" = Σ_k σ_k × |v_k[sent]|
        // = 文が主要成分にどれだけ寄与するか
        let mut sent_importance: Vec<f32> = vec![0.0; n_sents];
        for k in 0..svd.sigma.len() {
            for si in 0..n_sents {
                sent_importance[si] += svd.sigma[k] * svd.v[k][si].abs();
            }
        }

        // 正規化
        let max_imp = sent_importance.iter().cloned().fold(0.0f32, f32::max);
        if max_imp > 0.0 {
            for imp in sent_importance.iter_mut() { *imp /= max_imp; }
        }

        println!("  ── 文の PCA importance ──");
        for (si, (sent, doc_idx)) in all_sentences.iter().enumerate() {
            let bar_len = (sent_importance[si] * 20.0) as usize;
            println!("    [{}/文{}] imp={:.3}  idf_q={:.1}  {}  「{}」",
                doc_idx + 1, si + 1,
                sent_importance[si],
                sent_query_idf[si],
                "█".repeat(bar_len),
                shorten(sent, 30));
        }
        println!();

        // ── (D) 圧縮戦略: IDF×PCA importance による文選択 ───────
        // 複合スコア = idf_query_coverage × pca_importance
        let mut sent_scores: Vec<(usize, f32)> = (0..n_sents)
            .map(|si| {
                let composite = sent_query_idf[si] * (0.5 + 0.5 * sent_importance[si]);
                (si, composite)
            })
            .collect();
        sent_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        // greedy 文選択 (IDF coverage ベース)
        let mut remaining_q = qb.words.clone();
        let mut selected_sents: Vec<usize> = Vec::new();
        let mut cum_q_idf = 0.0f32;

        for (si, _score) in &sent_scores {
            let gain: f32 = (0..vocab.nw).map(|w| {
                let base = w * 64;
                let mut s = 0.0f32;
                let mut bits = remaining_q[w] & sent_bits[*si].words[w];
                while bits != 0 {
                    s += idf_lin[base + bits.trailing_zeros() as usize];
                    bits &= bits - 1;
                }
                s
            }).sum();

            if gain < 1e-9 { continue; }
            for w in 0..vocab.nw {
                remaining_q[w] &= !sent_bits[*si].words[w];
            }
            cum_q_idf += gain;
            selected_sents.push(*si);
            if cum_q_idf / total_query_idf.max(1e-9) >= *cov_thr { break; }
        }

        // 文書順にソート
        selected_sents.sort();

        let info_preserved = cum_q_idf / total_query_idf.max(1e-9);
        let original_chars: usize = retrieved.iter().map(|(_, t, _, _, _)| t.chars().count()).sum();
        let compressed_chars: usize = selected_sents.iter()
            .map(|&si| all_sentences[si].0.chars().count())
            .sum();
        let compression_ratio = compressed_chars as f32 / original_chars.max(1) as f32;

        println!("  ── 圧縮結果 ──");
        println!("    元のコンテキスト: {} 文字 ({} 文書)",
            original_chars, retrieved.len());
        println!("    圧縮コンテキスト: {} 文字 ({} 文)", 
            compressed_chars, selected_sents.len());
        println!("    圧縮率: {:.1}%", compression_ratio * 100.0);
        println!("    情報保持率 (IDF coverage): {:.1}%", info_preserved * 100.0);
        println!();

        println!("  ── 選択された文 ──");
        for &si in &selected_sents {
            let (sent, doc_idx) = all_sentences[si];
            println!("    [doc{}] 「{}」", doc_idx + 1, sent);
        }
        println!();

        // ── (E) Full vs Compressed 比較用 JSON 出力 ─────────────
        let original_text: String = retrieved.iter()
            .enumerate()
            .map(|(ri, (_, text, _, tier, nce))| {
                let tier_str = if *tier == 1 {
                    format!("確定(nonce×{})", nce)
                } else {
                    "近似".to_string()
                };
                format!("[{}] (tier={}) {}", ri + 1, tier_str, text)
            })
            .collect::<Vec<_>>()
            .join("\n");

        let compressed_text: String = selected_sents.iter()
            .map(|&si| {
                let (sent, doc_idx) = all_sentences[si];
                format!("[{}] {}", doc_idx + 1, sent)
            })
            .collect::<Vec<_>>()
            .join("\n");

        let system_msg = format!(
            "あなたは{}に詳しいアシスタントです。\n\
            ルール:\n\
            1. 回答は参照文書の記述のみに基づくこと。文書の表現をできるだけそのまま引用すること。\n\
            2. 独自の解釈・推測・修辞的表現を加えないこと。\n\
            3. クエリの語句が参照文書に見つからない場合、「○○は文書に記載なし」と明記すること。\n\
            4. 回答は簡潔に。\n\
            検索カバレッジ: {:.0}%",
            domain, info_preserved * 100.0,
        );

        let mut used_docs: Vec<usize> = selected_sents.iter()
            .map(|&si| all_sentences[si].1 + 1)
            .collect();
        used_docs.sort();
        used_docs.dedup();
        let ref_list: String = used_docs.iter()
            .map(|i| format!("[{}]", i))
            .collect::<Vec<_>>()
            .join("");
        let instruction = format!(
            "上記{}を根拠として回答してください。回答の末尾に使用した文書番号を記載してください。",
            ref_list
        );

        let json = format!(
            r#"{{"query":"{}","domain":"{}","original_chars":{},"compressed_chars":{},"compression_ratio":{:.3},"info_preserved":{:.3},"n_sents_original":{},"n_sents_compressed":{},"svd_sigma":[{}],"system":"{}","passages_full":"{}","passages_compressed":"{}","instruction":"{}"}}"#,
            escape_json(query),
            escape_json(domain),
            original_chars,
            compressed_chars,
            compression_ratio,
            info_preserved,
            n_sents,
            selected_sents.len(),
            svd.sigma.iter().map(|s| format!("{:.3}", s)).collect::<Vec<_>>().join(","),
            escape_json(&system_msg),
            escape_json(&original_text),
            escape_json(&compressed_text),
            escape_json(&instruction),
        );

        let path = format!("{}/../../experiment-29/contexts/context_{}.json",
            env!("CARGO_MANIFEST_DIR"), qi + 1);
        std::fs::write(&path, &json).expect("JSON write failed");
        eprintln!("  wrote {}", path);

        // ── SVD cross-doc redundancy 分析 ────────────────────────
        if retrieved.len() > 1 {
            println!("  ── Cross-doc 冗長性 (V^T cos類似度) ──");
            for i in 0..retrieved.len().min(n_sents) {
                for j in (i+1)..retrieved.len().min(n_sents) {
                    let cos: f32 = svd.v.iter()
                        .map(|vk| vk[i] * vk[j])
                        .sum::<f32>() / (
                            svd.v.iter().map(|vk| vk[i] * vk[i]).sum::<f32>().sqrt()
                            * svd.v.iter().map(|vk| vk[j] * vk[j]).sum::<f32>().sqrt()
                        ).max(1e-12);
                    println!("    文{} ↔ 文{}: cos={:.3}", i+1, j+1, cos);
                }
            }
            println!();
        }

        total_original_chars += original_chars;
        total_compressed_chars += compressed_chars;
        total_info_preserved += info_preserved;
        total_queries += 1;
    }

    // ── 総合統計 ─────────────────────────────────────────────────
    divider();
    println!("【総合統計】");
    println!("  平均圧縮率: {:.1}%",
        total_compressed_chars as f32 / total_original_chars.max(1) as f32 * 100.0);
    println!("  平均情報保持率: {:.1}%",
        total_info_preserved / total_queries.max(1) as f32 * 100.0);
    println!();

    // 速度測定
    use std::time::Instant;
    let reps = 1000;
    let q = test_cases[0].0;
    let t = Instant::now();
    for _ in 0..reps {
        let ret = retrieve(q, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin, 4, 0.90);
        let _sents: Vec<_> = ret.iter().flat_map(|(_, t, _, _, _)| split_sentences(t)).collect();
    }
    let us = t.elapsed().as_micros();
    println!("  検索+分割: {:.1}µs/クエリ ({} 回)", us as f32 / reps as f32, reps);
}
