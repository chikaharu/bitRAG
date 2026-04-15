// 実験No.28: bitRAG → LLMコンテキスト生成パイプライン
//
// ─── パイプライン ─────────────────────────────────────────────────
//
//   query
//     │
//     ├─[短クエリ |Q|<20gram]──→ ナンス tier-1 + common Jaccard tier-2
//     │                           + xcorr K=1 OOV近傍
//     │
//     └─[長クエリ |Q|≥20gram]──→ IDF² coverage score (long_query_score)
//                                  + ナンス tier-1 優先
//     │
//     ↓
//   top-k 候補 (スコア付き)
//     │
//     ↓
//   greedy set cover (IDF² 加重) → 最小カバー集合
//     │
//     ↓
//   コンテキスト文字列生成
//     ┌──────────────────────────────────────────────────────┐
//     │ [SYSTEM] ...                                          │
//     │ [CONTEXT]                                             │
//     │   [1] (cov=0.86, tier=nonce) ...文書1...             │
//     │   [2] (cov=0.92, tier=common) ...文書2...            │
//     │ [QUERY] ...クエリ...                                  │
//     │ [INSTRUCTION] 上記[1][2]を根拠として回答してください │
//     └──────────────────────────────────────────────────────┘

use std::collections::HashMap;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    long_query_score, shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

// ── 文書エントリ ──────────────────────────────────────────────────
#[derive(Debug)]
struct RetrievedDoc<'a> {
    text: &'a str,
    score: f32,
    coverage: f32,
    tier: u8,
    nonce_hits: u32,
    new_coverage: f32,
    jaccard: f32,
}

// ── コンテキスト生成結果 ──────────────────────────────────────────
struct RagContext {
    system: String,
    passages: Vec<String>,
    query: String,
    instruction: String,
    total_coverage: f32,
    n_docs: usize,
}

impl RagContext {
    fn render(&self) -> String {
        let mut s = String::new();
        s.push_str(&self.system);
        s.push('\n');
        s.push_str("[CONTEXT]\n");
        for p in &self.passages {
            s.push_str(p);
            s.push('\n');
        }
        s.push_str("[QUERY]\n");
        s.push_str(&self.query);
        s.push('\n');
        s.push_str("[INSTRUCTION]\n");
        s.push_str(&self.instruction);
        s
    }

    fn token_estimate(&self) -> usize {
        // 日本語: 約2文字/token 概算
        self.render().chars().count() / 2
    }
}

// ── Jaccard (binary) ─────────────────────────────────────────────
fn jaccard(a: &DocBits, b: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..a.nw {
        inter  += (a.words[i] & b.words[i]).count_ones();
        union_ += (a.words[i] | b.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

// ── nonce mask 構築 ───────────────────────────────────────────────
fn build_nonce_mask(
    gram_lists: &[std::collections::BTreeSet<String>],
    vocab: &Vocab,
) -> Vec<u64> {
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

// ── メインパイプライン ────────────────────────────────────────────
fn retrieve_and_generate<'a>(
    query: &str,
    texts: &[&'a str],
    doc_bits: &[DocBits],
    vocab: &Vocab,
    nonce_mask: &[u64],
    idf_lin: &[f32],
    max_docs: usize,
    cov_threshold: f32,
) -> (Vec<RetrievedDoc<'a>>, f32) {
    let gq = gram_set(query);
    let q_size = gq.len();
    let qb = vocab.to_docbits(&gq);
    let is_long = q_size >= 20;

    // ── ステップ1: 各文書のスコアを計算 ──────────────────────────
    let n = texts.len();

    // ナンス一致数
    let nonce_hits: Vec<u32> = doc_bits.iter().map(|db| {
        qb.words.iter().zip(&db.words).zip(nonce_mask)
            .map(|((q, d), nm)| (q & d & nm).count_ones())
            .sum()
    }).collect();

    // スコア計算
    let (scores, covs): (Vec<f32>, Vec<f32>) = if is_long {
        doc_bits.iter().map(|db| {
            let (sc, cov, _) = long_query_score(&qb, db, &vocab.idf_sq, q_size);
            (sc, cov)
        }).unzip()
    } else {
        doc_bits.iter().map(|db| {
            let j = jaccard(&qb, db);
            let inter: u32 = qb.words.iter().zip(&db.words)
                .map(|(q,d)| (q&d).count_ones()).sum();
            let cov = inter as f32 / q_size.max(1) as f32;
            (j, cov)
        }).unzip()
    };

    // ── ステップ2: tier 分類 & ランキング ────────────────────────
    // tier-1: nonce_hits > 0  → H(D|g)=0 で確定
    // tier-2: nonce_hits = 0  → common gram で近似
    let jaccards: Vec<f32> = doc_bits.iter().map(|db| jaccard(&qb, db)).collect();

    let best_jaccard = jaccards.iter().cloned().fold(0.0f32, f32::max);
    let adaptive_min = (best_jaccard * 0.15).max(if is_long { 0.005 } else { 0.02 });

    let mut candidates: Vec<(usize, f32, f32, u8)> = (0..n)
        .filter(|&i| scores[i] > 1e-9 || nonce_hits[i] > 0)
        .filter(|&i| jaccards[i] >= adaptive_min)
        .map(|i| {
            let tier: u8 = if nonce_hits[i] > 0 && jaccards[i] >= adaptive_min { 1 } else { 2 };
            let adj_score = if tier == 1 {
                nonce_hits[i] as f32 * 10.0 + scores[i]
            } else {
                scores[i]
            };
            (i, adj_score, covs[i], tier)
        })
        .collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    // ── ステップ3: greedy IDF² set cover ─────────────────────────
    let top_n = candidates.len().min(max_docs * 3);
    let cand_bits: Vec<&DocBits> = candidates[..top_n].iter()
        .map(|(i, _, _, _)| &doc_bits[*i])
        .collect();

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

    let mut selected: Vec<RetrievedDoc> = Vec::new();
    let mut used = vec![false; top_n];
    let mut cum_idf = 0.0f32;

    for _ in 0..max_docs {
        // 最大 IDF² 貢献の候補を選択
        let best = cand_bits.iter().enumerate()
            .filter(|(i, _)| !used[*i])
            .map(|(i, db)| {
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
                (i, gain)
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        if let Some((bi, gain)) = best {
            if gain < 1e-9 { break; }

            let (orig_idx, adj_score, cov, tier) = candidates[bi];
            // remaining から除去
            for w in 0..vocab.nw {
                remaining[w] &= !cand_bits[bi].words[w];
            }
            cum_idf += gain;
            used[bi] = true;

            let new_cov = cum_idf / q_total_idf.max(1e-9);
            selected.push(RetrievedDoc {
                text: texts[orig_idx],
                score: adj_score,
                coverage: cov,
                tier,
                nonce_hits: nonce_hits[orig_idx],
                new_coverage: new_cov,
                jaccard: jaccards[orig_idx],
            });

            if new_cov >= cov_threshold { break; }
        } else {
            break;
        }
    }

    let final_cov = cum_idf / q_total_idf.max(1e-9);
    (selected, final_cov)
}

// ── LLM コンテキスト文字列を組み立て ─────────────────────────────
fn build_context(
    query: &str,
    docs: &[RetrievedDoc],
    total_cov: f32,
    domain_hint: &str,
) -> RagContext {
    let system = format!(
        "[SYSTEM]\nあなたは{}に詳しいアシスタントです。\n以下の参照文書を根拠として回答してください。文書にない情報は「文書に記載なし」と明記してください。\n(検索カバレッジ: {:.0}%)",
        domain_hint,
        total_cov * 100.0,
    );

    let passages: Vec<String> = docs.iter().enumerate().map(|(i, doc)| {
        let tier_label = if doc.tier == 1 {
            format!("tier=確定(nonce×{})", doc.nonce_hits)
        } else {
            "tier=近似".to_string()
        };
        let cov_bar_len = (doc.new_coverage * 20.0).round() as usize;
        let cov_bar = format!("{}{}",
            "█".repeat(cov_bar_len.min(20)),
            "░".repeat(20usize.saturating_sub(cov_bar_len)));
        format!("  [{}] ({}, cov→{:.0}% [{}])\n      {}",
            i + 1,
            tier_label,
            doc.new_coverage * 100.0,
            cov_bar,
            doc.text,
        )
    }).collect();

    let ref_list = (1..=docs.len())
        .map(|i| format!("[{}]", i))
        .collect::<Vec<_>>()
        .join("");

    let instruction = format!(
        "上記{}を根拠として、以下の質問に日本語で回答してください。\n回答の末尾に使用した文書番号を記載してください。",
        ref_list,
    );

    RagContext {
        system,
        passages,
        query: format!("{}", query),
        instruction,
        total_coverage: total_cov,
        n_docs: docs.len(),
    }
}

// ── JSON 出力 (LLM パイプライン用) ───────────────────────────────
fn write_json_contexts(
    test_cases: &[(&str, &str, usize, f32)],
    texts: &[&str],
    doc_bits: &[DocBits],
    vocab: &Vocab,
    nonce_mask: &[u64],
    idf_lin: &[f32],
    out_dir: &str,
) {
    std::fs::create_dir_all(out_dir).ok();

    for (qi, (query, domain, max_docs, cov_thr)) in test_cases.iter().enumerate() {
        let (docs, total_cov) = retrieve_and_generate(
            query, texts, doc_bits, vocab, nonce_mask, idf_lin,
            *max_docs, *cov_thr,
        );
        let ctx = build_context(query, &docs, total_cov, domain);

        let system_msg = format!(
            "あなたは{}に詳しいアシスタントです。\n\
            ルール:\n\
            1. 回答は参照文書の記述のみに基づくこと。文書の表現をできるだけそのまま引用すること。\n\
            2. 独自の解釈・推測・修辞的表現を加えないこと。\n\
            3. クエリの語句が参照文書に見つからない場合、「○○は文書に記載なし」と明記すること。\n\
            4. 回答は簡潔に。\n\
            検索カバレッジ: {:.0}%",
            domain, total_cov * 100.0,
        );

        let mut passages_text = String::new();
        for (i, doc) in docs.iter().enumerate() {
            let tier_str = if doc.tier == 1 {
                format!("確定(nonce×{})", doc.nonce_hits)
            } else {
                "近似".to_string()
            };
            passages_text.push_str(&format!(
                "[{}] (tier={}, cov={:.0}%) {}\n",
                i + 1, tier_str, doc.new_coverage * 100.0, doc.text
            ));
        }

        let ref_list: String = (1..=docs.len())
            .map(|i| format!("[{}]", i))
            .collect::<Vec<_>>()
            .join("");

        // JSON 出力
        let json = format!(
            r#"{{"query":"{}","domain":"{}","coverage":{},"n_docs":{},"system":"{}","passages":"{}","instruction":"上記{}を根拠として回答してください。回答の末尾に使用した文書番号を記載してください。","token_estimate":{}}}"#,
            escape_json(query),
            escape_json(domain),
            format!("{:.3}", total_cov),
            docs.len(),
            escape_json(&system_msg),
            escape_json(&passages_text.trim()),
            ref_list,
            ctx.token_estimate(),
        );

        let path = format!("{}/context_{}.json", out_dir, qi + 1);
        std::fs::write(&path, &json).expect("JSON write failed");
        eprintln!("  wrote {}", path);
    }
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

    println!("=== 実験No.28: bitRAG → LLM コンテキスト生成パイプライン ===");
    println!("コーパス: {}文  語彙: {}  nw: {}",  n, vocab.terms.len(), vocab.nw);
    println!();

    // ── テストクエリ群 ────────────────────────────────────────────
    let test_cases: &[(&str, &str, usize, f32)] = &[
        // (query, domain_hint, max_docs, cov_threshold)
        (
            "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
            "芥川龍之介の文学論・読書論",
            4, 0.90,
        ),
        (
            "西遊記 水滸伝 愛読書",
            "芥川龍之介の愛読書・中国文学",
            5, 0.85,
        ),
        (
            "失恋 孤独 後悔 別れ",
            "芥川龍之介の感情・心情描写",
            5, 0.80,
        ),
        (
            "子供の時の愛読書は西遊記が第一であった。比喩談としてこれほどの傑作は西洋には一つもないと思ふ",
            "芥川龍之介の文学論",
            3, 0.95,
        ),
    ];

    for (qi, (query, domain, max_docs, cov_thr)) in test_cases.iter().enumerate() {
        divider();
        println!("【クエリ {}】{}", qi + 1, query);
        println!("  設定: max_docs={}, cov_threshold={:.0}%, domain={}",
            max_docs, cov_thr * 100.0, domain);
        println!();

        let (docs, total_cov) = retrieve_and_generate(
            query, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin,
            *max_docs, *cov_thr,
        );

        // 検索ステップ表示
        println!("  ─ 検索ステップ ─────────────────────────────────────────");
        println!("  {:>4}  {:>5}  {:>4}  {:>4}  {:>7}  {:>7}  文書",
            "step", "score", "tier", "nce", "jaccard", "new_cov");
        println!("  ──────────────────────────────────────────────────────────────────");
        for (si, doc) in docs.iter().enumerate() {
            println!("  {:>4}  {:>5.1}  {:>4}  {:>4}  {:>6.4}  {:>6.1}%  {}",
                si + 1,
                doc.score,
                doc.tier,
                doc.nonce_hits,
                doc.jaccard,
                doc.new_coverage * 100.0,
                shorten(doc.text, 34));
        }
        println!("  最終カバレッジ: {:.1}%  ({}文書選択)",
            total_cov * 100.0, docs.len());
        println!();

        // LLM コンテキスト生成
        let ctx = build_context(query, &docs, total_cov, domain);
        println!("  ─ 生成コンテキスト ─────────────────────────────────────");
        println!("{}", ctx.render());
        println!();
        println!("  推定トークン数: {} token (日本語 2文字/token 概算)",
            ctx.token_estimate());
        println!();
    }

    // ── パイプライン全体の統計 ────────────────────────────────────
    divider();
    println!("【パイプライン統計】");
    println!();

    use std::time::Instant;
    let reps = 1000;
    let q = test_cases[0].0;

    let t = Instant::now();
    for _ in 0..reps {
        let _ = retrieve_and_generate(
            q, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin, 4, 0.90,
        );
    }
    let us = t.elapsed().as_micros();

    println!("  検索+カバー+コンテキスト生成: {:.1}µs/クエリ ({} 回)", 
        us as f32 / reps as f32, reps);
    println!();

    // ── JSON 出力モード ────────────────────────────────────────────
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--json") {
        let out_dir = format!("{}/../../experiment-28/contexts", env!("CARGO_MANIFEST_DIR"));
        println!();
        println!("  JSON 出力: {}", out_dir);
        write_json_contexts(
            test_cases, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin, &out_dir,
        );
        println!("  完了: {} 件のコンテキスト JSON を出力", test_cases.len());
    }
}
