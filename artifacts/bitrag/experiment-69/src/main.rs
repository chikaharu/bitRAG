/// E69-γ: xcorr 非線形射影による文脈圧縮
///
/// 設計:
///   ctx_summary = OR( DocBits(para_i) )  ← 全段落の gram 集約
///   γ(para_j) = xcorr_to_score( xcorr_idf(para_j, ctx_summary), decay=0.5 )
///
/// γ スコアは「段落が文脈全体とどれだけ非線形共鳴するか」を測る。
/// IDF² 単独の Greedy Set Cover (現行 bitrag-planner) と比較する。
///
/// 使い方:
///   cargo run --bin gamma -- <input.txt> [ratio]
///   ratio: 圧縮率 (デフォルト 0.15)
///
/// 出力:
///   experiment-69/results/result.md
///   experiment-69/results/gamma_vs_idf2.md (比較表)

use bitrag_core::{
    bitset::DocBits,
    eval::greedy_cover_idf,
    idf::Vocab,
    ngram::gram_set,
};
use std::collections::BTreeSet;
use std::fmt::Write as FmtWrite;
use std::io::Read;

const DECAY: f32 = 0.5;
const MAX_K: usize = 4;
const OUT_DIR: &str = "artifacts/bitrag/experiment-69/results";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = if args.len() >= 2 {
        std::fs::read_to_string(&args[1]).expect("ファイル読み込みエラー")
    } else {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).unwrap();
        s
    };
    let ratio: f32 = args.get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.15);

    std::fs::create_dir_all(OUT_DIR).ok();

    // ── 1. 段落分割 ──────────────────────────────────────────────
    let paras: Vec<&str> = text
        .split("\n\n")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let n = paras.len();
    println!("段落数: {n}");

    // ── 2. nibble gram セット ────────────────────────────────────
    let gram_lists: Vec<BTreeSet<String>> = paras
        .iter()
        .map(|p| gram_set(p))
        .collect();

    // ── 3. Vocab (IDF²) ──────────────────────────────────────────
    let vocab = Vocab::build(&gram_lists, n, 0);
    let idf_sq = &vocab.idf_sq;

    // ── 4. DocBits per paragraph ──────────────────────────────────
    let para_bits: Vec<DocBits> = gram_lists
        .iter()
        .map(|gl| vocab.to_docbits(gl))
        .collect();

    // ── 5. context summary = OR of all DocBits ───────────────────
    let nw = vocab.nw;
    let mut ctx_words = vec![0u64; nw];
    for db in &para_bits {
        for i in 0..nw {
            ctx_words[i] |= db.words[i];
        }
    }
    let ctx_bits = DocBits { words: ctx_words.clone(), nw };

    // ctx 全IDF² (正規化用)
    let ctx_total_idf: f32 = (0..nw).map(|w| {
        let base = w * 64;
        let mut s = 0.0f32;
        let mut bits = ctx_bits.words[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            s += idf_sq[base + pos];
            bits &= bits - 1;
        }
        s
    }).sum();

    // ── 6. γ スコア: xcorr_idf → xcorr_to_score ──────────────────
    let mut gamma_scores: Vec<(usize, f32)> = para_bits
        .iter()
        .enumerate()
        .map(|(i, pb)| {
            let xc = pb.xcorr_idf(&ctx_bits, idf_sq, MAX_K);
            let score = DocBits::xcorr_to_score(&xc, DECAY, ctx_total_idf);
            (i, score)
        })
        .collect();

    // ── 7. γ 選択: score 降順で chars 目標まで ───────────────────
    let target_chars = (text.len() as f32 * ratio) as usize;
    gamma_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    let mut gamma_sel: Vec<usize> = Vec::new();
    let mut covered = 0usize;
    for &(i, _) in &gamma_scores {
        if covered >= target_chars { break; }
        gamma_sel.push(i);
        covered += paras[i].len();
    }
    gamma_sel.sort();

    // ── 8. IDF² Greedy Set Cover (比較用) ────────────────────────
    // クエリ = 全 gram の union
    let mut q_words = vec![0u64; nw];
    for db in &para_bits {
        for i in 0..nw { q_words[i] |= db.words[i]; }
    }
    let query_bits = DocBits { words: q_words, nw };

    let idf2_result = greedy_cover_idf(
        &query_bits,
        &para_bits,
        idf_sq,
        n,
    );
    let mut idf2_sel: Vec<usize> = Vec::new();
    let mut idf2_covered = 0usize;
    for (i, _, _) in &idf2_result {
        if idf2_covered >= target_chars { break; }
        idf2_sel.push(*i);
        idf2_covered += paras[*i].len();
    }
    idf2_sel.sort();

    // ── 9. 結果出力 ───────────────────────────────────────────────
    let gamma_chars: usize = gamma_sel.iter().map(|&i| paras[i].len()).sum();
    let idf2_chars: usize = idf2_sel.iter().map(|&i| paras[i].len()).sum();

    println!(
        "γ 選択: {} 段落 / {} chars ({:.1}%)",
        gamma_sel.len(), gamma_chars,
        gamma_chars as f32 / text.len() as f32 * 100.0
    );
    println!(
        "IDF² 選択: {} 段落 / {} chars ({:.1}%)",
        idf2_sel.len(), idf2_chars,
        idf2_chars as f32 / text.len() as f32 * 100.0
    );

    // ── result.md ─────────────────────────────────────────────────
    let mut out = String::new();
    writeln!(out, "# E69-γ xcorr 非線形射影圧縮\n").ok();
    writeln!(out, "**日付**: 2026-04-16  ").ok();
    writeln!(out, "**入力**: {} chars / {} 段落  ", text.len(), n).ok();
    writeln!(out, "**圧縮率目標**: {:.0}%\n", ratio * 100.0).ok();

    writeln!(out, "## γ スコア全段落\n").ok();
    writeln!(out, "| # | γ score | chars | 先頭40文字 |").ok();
    writeln!(out, "|---|---------|-------|-----------|").ok();

    let mut ranked = gamma_scores.clone();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    for (rank, &(i, score)) in ranked.iter().enumerate() {
        let preview: String = paras[i].chars().take(40).collect();
        let preview = preview.replace('\n', " ").replace('|', "｜");
        let sel_mark = if gamma_sel.contains(&i) { "★" } else { "" };
        writeln!(out, "| {rank} {sel_mark} | {score:.4} | {} | {} |",
            paras[i].len(), preview).ok();
    }

    writeln!(out, "\n## 比較: γ vs IDF² 選択段落\n").ok();
    writeln!(out, "| 段落# | γ | IDF² | 先頭60文字 |").ok();
    writeln!(out, "|-------|---|------|-----------|").ok();
    for i in 0..n {
        let in_g = gamma_sel.contains(&i);
        let in_d = idf2_sel.contains(&i);
        if in_g || in_d {
            let preview: String = paras[i].chars().take(60).collect();
            let preview = preview.replace('\n', " ").replace('|', "｜");
            writeln!(out, "| {i} | {} | {} | {} |",
                if in_g { "★" } else { "　" },
                if in_d { "★" } else { "　" },
                preview).ok();
        }
    }

    writeln!(out, "\n## γ 選択テキスト\n").ok();
    for &i in &gamma_sel {
        writeln!(out, "<!-- P{i} γ={:.4} -->", {
            gamma_scores.iter().find(|&&(j,_)| j==i).map(|&(_,s)| s).unwrap_or(0.0)
        }).ok();
        writeln!(out, "{}\n", paras[i]).ok();
        writeln!(out, "---\n").ok();
    }

    writeln!(out, "\n## IDF² 選択テキスト\n").ok();
    for &i in &idf2_sel {
        writeln!(out, "<!-- P{i} -->\n{}\n\n---\n", paras[i]).ok();
    }

    let result_path = format!("{OUT_DIR}/result.md");
    std::fs::write(&result_path, &out).unwrap();
    println!("→ {result_path}");

    // ── γ_scores.tsv ─────────────────────────────────────────────
    let mut tsv = String::from("rank\tpara_idx\tgamma_score\tchars\n");
    for (rank, &(i, score)) in ranked.iter().enumerate() {
        writeln!(tsv, "{rank}\t{i}\t{score:.6}\t{}", paras[i].len()).ok();
    }
    let tsv_path = format!("{OUT_DIR}/gamma_scores.tsv");
    std::fs::write(&tsv_path, &tsv).unwrap();
    println!("→ {tsv_path}");
}
