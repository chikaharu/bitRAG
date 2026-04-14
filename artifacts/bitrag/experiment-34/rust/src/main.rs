/// 実験No.34: 聖書4言語コーパスのスパース読込・検索ベンチ
///
/// 英語(KJV) / スペイン語(RVR) / 中国語(CUV) / 日本語(口語訳)
/// 各コーパスを SparseDocBits + InvertedIndex に変換し
/// ビルド時間・メモリ・クエリ速度・検索品質を計測する

use std::collections::BTreeSet;
use std::time::Instant;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::sparse::{SparseDocBits, InvertedIndex};

const TOP_K: usize = 5;

struct Corpus {
    lang:    &'static str,
    file:    &'static str,
    queries: &'static [&'static str],
}

const CORPORA: &[Corpus] = &[
    Corpus {
        lang:    "EN (KJV)",
        file:    "corpus_en.txt",
        queries: &[
            "In the beginning God created heaven earth",
            "love your enemies do good",
            "wisdom understanding knowledge",
            "blessed are the meek",
        ],
    },
    Corpus {
        lang:    "ES (Reina-Valera 1909)",
        file:    "corpus_es.txt",
        queries: &[
            "principio Dios cielos tierra",
            "amaras al Senor tu Dios",
            "bienaventurados los mansos",
            "fe esperanza amor",
        ],
    },
    Corpus {
        lang:    "ZH (和合本)",
        file:    "corpus_zh.txt",
        queries: &[
            "起初神創造天地",
            "愛人如己",
            "智慧聰明知識",
            "耶穌基督救主",
        ],
    },
    Corpus {
        lang:    "JA (口語訳)",
        file:    "corpus_ja.txt",
        queries: &[
            "はじめに神は天と地とを創造された",
            "神はそのひとり子を賜わった",
            "知恵と悟りと知識",
            "愛は忍耐強く情け深い",
        ],
    },
];

fn main() {
    println!("=== 実験No.34: 聖書4言語 スパース読込・検索ベンチ ===\n");

    for corpus in CORPORA {
        run_corpus(corpus.lang, corpus.file, corpus.queries);
        println!();
    }
}

fn run_corpus(lang: &str, file: &str, queries: &[&str]) {
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[{}]", lang);

    // 読込
    let t0 = Instant::now();
    let sentences = load_corpus(file);
    let n = sentences.len();
    let load_ms = t0.elapsed().as_millis();

    // gram抽出 + Vocab構築
    let t1 = Instant::now();
    let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gram_set(s)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let nw   = vocab.nw;
    let vsz  = nw * 64;
    let gram_ms = t1.elapsed().as_millis();

    // SparseDocBits 変換
    let t2 = Instant::now();
    let docs_dense: Vec<bitrag_core::DocBits> = gsets.iter()
        .map(|gs| vocab.to_docbits(gs))
        .collect();
    let docs_sparse: Vec<SparseDocBits> = docs_dense.iter()
        .map(|db| SparseDocBits::from_dense(&db.words))
        .collect();
    let sparse_ms = t2.elapsed().as_millis();

    // InvertedIndex 構築
    let t3 = Instant::now();
    let index = InvertedIndex::build(&docs_sparse, vsz, &vocab.idf_sq);
    let idx_ms = t3.elapsed().as_millis();

    let total_ms = load_ms + gram_ms + sparse_ms + idx_ms;

    // メモリ概算
    let stats = index.stats();
    let doc_mem_kb = docs_sparse.iter().map(|d| d.memory_bytes()).sum::<usize>() / 1024;
    let idx_mem_kb = stats.mem_bytes / 1024;
    let avg_gram   = docs_sparse.iter().map(|d| d.count()).sum::<usize>() / n.max(1);

    println!("  節数       : {:>7}", n);
    println!("  語彙       : {:>7} gram  u64幅={}", vocab.terms.len(), nw);
    println!("  avg gram/節: {:>7}", avg_gram);
    println!("  読込       : {:>5}ms", load_ms);
    println!("  gram抽出   : {:>5}ms", gram_ms);
    println!("  疎変換     : {:>5}ms", sparse_ms);
    println!("  IDX構築    : {:>5}ms", idx_ms);
    println!("  合計       : {:>5}ms", total_ms);
    println!("  文書メモリ : {:>5}KB", doc_mem_kb);
    println!("  インデックス: {:>4}KB", idx_mem_kb);
    println!("  計         : {:>5}KB  ({:.1}MB)",
        doc_mem_kb + idx_mem_kb,
        (doc_mem_kb + idx_mem_kb) as f64 / 1024.0);
    println!("  postings   : {}  avg_df={:.2}", stats.total_postings, stats.avg_df);
    println!();

    // クエリ検索
    for &q in queries {
        let qgs = gram_set(q);
        let qdb = vocab.to_docbits(&qgs);
        let qsp = SparseDocBits::from_dense(&qdb.words);

        // 100回計測平均
        let reps = 100usize;
        let t4 = Instant::now();
        for _ in 0..reps {
            let _ = index.query_jaccard_idf(&qsp, &vocab.idf_sq, TOP_K);
        }
        let q_us = t4.elapsed().as_nanos() as f64 / (reps as f64 * 1000.0);

        let results = index.query_jaccard_idf(&qsp, &vocab.idf_sq, TOP_K);

        let oov = qgs.iter().filter(|g| !vocab.idx.contains_key(g.as_str())).count();
        let q_disp: String = q.chars().take(38).collect();
        println!("  Q: 「{}」", q_disp);
        println!("     grams={}  OOV={}  {:.2}µs  {}件ヒット",
            qgs.len(), oov, q_us, results.len());

        if results.is_empty() {
            println!("     → OOVのためヒットなし");
        } else {
            for (doc_id, score) in &results {
                let text: String = sentences[*doc_id as usize].chars().take(58).collect();
                println!("     [{:5}] {:.4}  {}", doc_id, score, text);
            }
        }
        println!();
    }
}
