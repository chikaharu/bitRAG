// E200 main.rs — SWE-bench × 6 条件 × クエリ augment driver
// 公理 A0: f32/f64 禁止。

mod corpus;
mod dataset;
mod eval;
mod retrieval;

use std::env;
use std::fs::{create_dir_all, File};
use std::io::Write;
use std::path::Path;

use corpus::{build_corpus, CorpusMode, QueryAugment, Sample};
use eval::ConditionStats;
use retrieval::nibble_retrieve;

const TOP_K: usize = 50;

fn load_dummy_samples() -> Vec<Sample> {
    let mut out = Vec::new();
    for i in 0..8u32 {
        let buggy = format!(
            "fn f{i}() {{\n    let x: i32 = \"oops\";\n    println!(\"{{}}\", x);\n}}\n",
            i = i
        ).into_bytes();
        let fixed = format!(
            "fn f{i}() {{\n    let x: i32 = 42;\n    println!(\"{{}}\", x);\n}}\n",
            i = i
        ).into_bytes();
        out.push(Sample { id: format!("dummy_{:02}", i), buggy, fixed });
    }
    out
}

fn run_condition(
    label: &str,
    samples: &[Sample],
    mode: CorpusMode,
    with_query: bool,
    aug: QueryAugment,
    out: &mut dyn Write,
) -> std::io::Result<ConditionStats> {
    let mut stats = ConditionStats::new();
    for q in samples {
        let corpus = build_corpus(samples, mode, with_query, &q.id, aug);
        if corpus.is_empty() { continue; }
        let top = nibble_retrieve(&corpus, &q.buggy, TOP_K);
        stats.update(&q.id, &top);
    }
    let line = stats.to_tsv(label);
    println!("{}", line);
    writeln!(out, "{}", line)?;
    Ok(stats)
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = env::args().collect();
    let mut dataset_kind = "dummy".to_string();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dataset" => {
                if i + 1 >= args.len() { eprintln!("--dataset needs value"); std::process::exit(2); }
                dataset_kind = args[i + 1].clone();
                i += 2;
            }
            other => { eprintln!("unknown arg: {}", other); std::process::exit(2); }
        }
    }

    let (samples, label) = match dataset_kind.as_str() {
        "dummy" => (load_dummy_samples(), "dummy"),
        "swe_bench_lite" => {
            let path = Path::new("data/swe_bench_lite/instances.jsonl");
            (dataset::load_swe_bench_lite(path)?, "swe_bench_lite")
        }
        other => { eprintln!("unknown dataset: {}", other); std::process::exit(2); }
    };

    let results_dir = Path::new("results");
    create_dir_all(results_dir)?;
    let out_path = results_dir.join(format!("{}_18conditions.tsv", label));
    let mut out = File::create(&out_path)?;

    println!("# E200 18-condition retrieval (dataset={}, N={})", label, samples.len());
    writeln!(out, "# E200 18-condition retrieval (dataset={}, N={})", label, samples.len())?;

    // -0: query 未追加 → augment 適用に意味なし。Raw のみ 3 条件。
    for (mode_label, mode) in [("A", CorpusMode::A), ("B", CorpusMode::B), ("C", CorpusMode::C)] {
        let lab = format!("{}-0", mode_label);
        let _ = run_condition(&lab, &samples, mode, false, QueryAugment::Raw, &mut out)?;
    }

    // -1: 各 mode × 5 augment = 15 条件。
    let augs = [
        QueryAugment::Raw,
        QueryAugment::Not,
        QueryAugment::Nor,
        QueryAugment::Xnor,
        QueryAugment::Xor,
    ];
    for (mode_label, mode) in [("A", CorpusMode::A), ("B", CorpusMode::B), ("C", CorpusMode::C)] {
        for aug in augs.iter() {
            let lab = format!("{}-1-{}", mode_label, aug.label());
            let _ = run_condition(&lab, &samples, mode, true, *aug, &mut out)?;
        }
    }

    println!("# wrote {}", out_path.display());
    Ok(())
}
