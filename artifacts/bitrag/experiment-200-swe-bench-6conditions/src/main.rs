// E200 main.rs — SWE-bench × 6 条件コーパス driver
// 公理 A0: f32/f64 禁止。

mod corpus;
mod eval;
mod retrieval;

use corpus::{build_corpus, CorpusMode, Sample};
use eval::ConditionStats;
use retrieval::nibble_retrieve;

const TOP_K: usize = 50;

/// dummy fixture: M1 で実データに置き換えるまで動作確認用
fn load_dummy_samples() -> Vec<Sample> {
    let mut out = Vec::new();
    for i in 0..8u32 {
        let buggy = format!(
            "fn f{i}() {{\n    let x: i32 = \"oops\";\n    println!(\"{{}}\", x);\n}}\n",
            i = i
        )
        .into_bytes();
        let fixed = format!(
            "fn f{i}() {{\n    let x: i32 = 42;\n    println!(\"{{}}\", x);\n}}\n",
            i = i
        )
        .into_bytes();
        out.push(Sample {
            id: format!("dummy_{:02}", i),
            buggy,
            fixed,
        });
    }
    out
}

fn run_condition(label: &str, samples: &[Sample], mode: CorpusMode, with_query: bool) -> ConditionStats {
    let mut stats = ConditionStats::new();
    for q in samples {
        let corpus = build_corpus(samples, mode, with_query, &q.id);
        if corpus.is_empty() {
            continue;
        }
        let top = nibble_retrieve(&corpus, &q.buggy, TOP_K);
        stats.update(&q.id, &top);
    }
    println!("{}", stats.to_tsv(label));
    stats
}

fn main() {
    let samples = load_dummy_samples();
    println!("# E200 6-condition retrieval (dummy fixture, N={})", samples.len());

    let _a0 = run_condition("A-0", &samples, CorpusMode::A, false);
    let _a1 = run_condition("A-1", &samples, CorpusMode::A, true);
    let _b0 = run_condition("B-0", &samples, CorpusMode::B, false);
    let _b1 = run_condition("B-1", &samples, CorpusMode::B, true);
    let _c0 = run_condition("C-0", &samples, CorpusMode::C, false);
    let _c1 = run_condition("C-1", &samples, CorpusMode::C, true);
}
