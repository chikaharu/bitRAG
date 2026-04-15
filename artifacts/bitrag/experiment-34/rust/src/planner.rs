// bitrag-planner — Planning Context Compressor
//
// ファイル群をコーパスとしてインデックス化し、クエリに対して
// Greedy Set Cover を実行してトークン予算内の圧縮コンテキストを返す。
//
// 入力 (stdin JSON):
//   {
//     "query":  "タスク依頼文",
//     "files":  [{"path": "...", "content": "..."}],
//     "ratio":  0.10
//   }
//
// 出力 (stdout JSON):
//   {
//     "selected":      [{"sentence","file_path","start_line","char_count","token_count"}],
//     "input_chars":   1234,
//     "output_chars":  123,
//     "actual_ratio":  0.10
//   }

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read};
use serde::{Deserialize, Serialize};
use bitrag_core::gram_set;

// ── 入出力型 ────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct FileInput {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct PlannerInput {
    query: String,
    files: Vec<FileInput>,
    ratio: f64,
}

#[derive(Serialize)]
struct SelectedSentence {
    sentence: String,
    file_path: String,
    start_line: usize,
    char_count: usize,
    token_count: usize,
}

#[derive(Serialize)]
struct PlannerOutput {
    selected: Vec<SelectedSentence>,
    input_chars: usize,
    output_chars: usize,
    actual_ratio: f64,
    /// IDF²加重クエリカバレッジ (0.0〜1.0)
    /// 圧縮後コンテキストがクエリのgramをどれだけ網羅しているかの指標
    query_coverage: f64,
}

// ── 文分割 ─────────────────────────────────────────────────────────
//
// Markdown / コードファイル向け: 空行で段落分割し、
// 各段落の最初の行番号を記録する。

struct Chunk {
    text: String,
    file_path: String,
    start_line: usize,
}

fn split_into_chunks(content: &str, file_path: &str) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut current_lines: Vec<&str> = Vec::new();
    let mut chunk_start_line = 1usize;
    let mut current_line_num = 1usize;

    for line in content.lines() {
        if line.trim().is_empty() {
            if !current_lines.is_empty() {
                let text = current_lines.join("\n");
                let char_count = text.chars().count();
                if char_count >= 4 {
                    chunks.push(Chunk {
                        text,
                        file_path: file_path.to_string(),
                        start_line: chunk_start_line,
                    });
                }
                current_lines.clear();
            }
            chunk_start_line = current_line_num + 1;
        } else {
            if current_lines.is_empty() {
                chunk_start_line = current_line_num;
            }
            current_lines.push(line);
        }
        current_line_num += 1;
    }

    if !current_lines.is_empty() {
        let text = current_lines.join("\n");
        let char_count = text.chars().count();
        if char_count >= 4 {
            chunks.push(Chunk {
                text,
                file_path: file_path.to_string(),
                start_line: chunk_start_line,
            });
        }
    }

    chunks
}

// ── 簡易 Vocab (bitrag-core の Vocab ラッパー) ──────────────────────

struct PlannerVocab {
    idx: HashMap<String, usize>,
    idf_sq: Vec<f32>,
    nw: usize,
}

impl PlannerVocab {
    fn build(texts: &[&str]) -> Self {
        let n = texts.len();
        let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

        let mut df: HashMap<String, usize> = HashMap::new();
        for gl in &gram_lists {
            for g in gl { *df.entry(g.clone()).or_default() += 1; }
        }

        let mut terms: Vec<String> = df.keys().cloned().collect();
        terms.sort();
        let idx: HashMap<String, usize> = terms.iter().enumerate()
            .map(|(i, t)| (t.clone(), i)).collect();

        let nw = (terms.len() + 63) / 64;
        let vocab_sz = nw * 64;

        let mut idf_sq = vec![0.0f32; vocab_sz];
        for (g, &d) in &df {
            if let Some(&i) = idx.get(g) {
                let idf = ((n as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0;
                idf_sq[i] = idf * idf;
            }
        }

        Self { idx, idf_sq, nw }
    }

    fn to_bits(&self, grams: &BTreeSet<String>) -> Vec<u64> {
        let mut words = vec![0u64; self.nw];
        for g in grams {
            if let Some(&i) = self.idx.get(g) {
                words[i / 64] |= 1u64 << (i % 64);
            }
        }
        words
    }
}

// ── Greedy Set Cover (トークン予算方式) ──────────────────────────────

/// Greedy Set Cover with token budget.
/// Returns (selected_indices, query_coverage).
///
/// query_coverage = IDF²加重カバレッジ (0.0〜1.0)
///   = Σ_{g ∈ query ∩ selected} idf(g)² / Σ_{g ∈ query} idf(g)²
///
/// remaining の消費量で自然に追跡できるため追加コストなし。
fn greedy_cover_budget(
    query_bits: &[u64],
    chunk_bits: &[Vec<u64>],
    idf_sq: &[f32],
    nw: usize,
    char_counts: &[usize],
    total_chars: usize,
    budget_ratio: f64,
) -> (Vec<usize>, f64) {
    // floor を使って budget_chars を厳密に制限する (selected_chars <= budget_chars を保証)
    let budget_chars = (total_chars as f64 * budget_ratio).floor() as usize;

    // クエリ全体の IDF² 和 (分母)
    let q_total_idf_sq: f32 = (0..nw).map(|w| {
        let base = w * 64;
        let mut s = 0.0f32;
        let mut bits = query_bits[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            if base + pos < idf_sq.len() { s += idf_sq[base + pos]; }
            bits &= bits - 1;
        }
        s
    }).sum();

    let mut remaining = query_bits.to_vec();
    let mut used = vec![false; chunk_bits.len()];
    let mut selected = Vec::new();
    let mut selected_chars = 0usize;

    loop {
        // 残余予算に収まるチャンクのみ候補にする
        // → selected_chars + char_counts[i] <= budget_chars を満たす場合だけ選択
        let best = chunk_bits.iter().enumerate()
            .filter(|(i, _)| !used[*i] && selected_chars + char_counts[*i] <= budget_chars)
            .map(|(i, db)| {
                let gain: f32 = (0..nw).map(|w| {
                    let base = w * 64;
                    let mut s = 0.0f32;
                    let mut bits = remaining[w] & db[w];
                    while bits != 0 {
                        let pos = bits.trailing_zeros() as usize;
                        if base + pos < idf_sq.len() {
                            s += idf_sq[base + pos];
                        }
                        bits &= bits - 1;
                    }
                    s
                }).sum::<f32>();
                (i, gain)
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        match best {
            Some((bi, gain)) if gain > 1e-9 => {
                // remaining から選択済み gram を消去
                for w in 0..nw {
                    remaining[w] &= !chunk_bits[bi][w];
                }
                used[bi] = true;
                selected.push(bi);
                selected_chars += char_counts[bi];
            }
            _ => break,
        }
    }

    // カバレッジ = (クエリ IDF² 合計 - 未カバー残余 IDF² 合計) / クエリ IDF² 合計
    let remaining_idf_sq: f32 = (0..nw).map(|w| {
        let base = w * 64;
        let mut s = 0.0f32;
        let mut bits = remaining[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            if base + pos < idf_sq.len() { s += idf_sq[base + pos]; }
            bits &= bits - 1;
        }
        s
    }).sum();

    let query_coverage = if q_total_idf_sq > 1e-9 {
        ((q_total_idf_sq - remaining_idf_sq) / q_total_idf_sq).clamp(0.0, 1.0) as f64
    } else {
        0.0
    };

    (selected, query_coverage)
}

// ── メイン ─────────────────────────────────────────────────────────

pub fn run() {
    let mut stdin_buf = String::new();
    io::stdin().read_to_string(&mut stdin_buf).expect("stdin 読み込み失敗");

    let input: PlannerInput = serde_json::from_str(&stdin_buf)
        .expect("JSON パースエラー");

    let ratio = input.ratio.clamp(0.01, 1.0);

    // 全ファイルをチャンク分割
    let mut all_chunks: Vec<Chunk> = Vec::new();
    for file in &input.files {
        let chunks = split_into_chunks(&file.content, &file.path);
        all_chunks.extend(chunks);
    }

    if all_chunks.is_empty() {
        let out = PlannerOutput {
            selected: vec![],
            input_chars: 0,
            output_chars: 0,
            actual_ratio: 0.0,
            query_coverage: 0.0,
        };
        println!("{}", serde_json::to_string(&out).unwrap());
        return;
    }

    let total_chars: usize = all_chunks.iter().map(|c| c.text.chars().count()).sum();
    let texts: Vec<&str> = all_chunks.iter().map(|c| c.text.as_str()).collect();
    let char_counts: Vec<usize> = all_chunks.iter().map(|c| c.text.chars().count()).collect();

    // Vocab 構築
    let vocab = PlannerVocab::build(&texts);

    // クエリ bitset
    let query_grams = gram_set(&input.query);
    let query_bits = vocab.to_bits(&query_grams);

    // 各チャンクの bitset
    let chunk_bits: Vec<Vec<u64>> = texts.iter()
        .map(|t| vocab.to_bits(&gram_set(t)))
        .collect();

    // Greedy Set Cover (トークン予算方式)
    let (selected_indices, query_coverage) = greedy_cover_budget(
        &query_bits,
        &chunk_bits,
        &vocab.idf_sq,
        vocab.nw,
        &char_counts,
        total_chars,
        ratio,
    );

    // 選択結果をソート (ファイル・行番号順)
    let mut sorted_indices = selected_indices.clone();
    sorted_indices.sort_by_key(|&i| (&all_chunks[i].file_path, all_chunks[i].start_line));

    let mut output_chars = 0usize;
    let selected: Vec<SelectedSentence> = sorted_indices.iter().map(|&i| {
        let chunk = &all_chunks[i];
        let char_count = chunk.text.chars().count();
        let token_count = (char_count as f64 / 3.5).ceil() as usize;
        output_chars += char_count;
        SelectedSentence {
            sentence: chunk.text.clone(),
            file_path: chunk.file_path.clone(),
            start_line: chunk.start_line,
            char_count,
            token_count,
        }
    }).collect();

    let actual_ratio = if total_chars > 0 {
        output_chars as f64 / total_chars as f64
    } else {
        0.0
    };

    let out = PlannerOutput {
        selected,
        input_chars: total_chars,
        output_chars,
        actual_ratio,
        query_coverage,
    };

    println!("{}", serde_json::to_string(&out).unwrap());
}
