// =============================================================================
// VERBATIM EXTRACT — experiment-78/src/main.rs lines 94-110
// =============================================================================
// Source pedigree (do NOT edit; copy-paste only).
// This file is reference material proving the LINEAGE of E93's IDF² shape.
// E78 is FLOAT-based; E93 cannot use this directly because the project goal
// forbids floating-point arithmetic. See ../idf2.rs for the integer batch
// oracle that E93 actually validates against.
//
// Original imports needed: use std::collections::{BTreeSet, HashMap};
// =============================================================================
#![allow(dead_code)]
use std::collections::{BTreeSet, HashMap};

fn build_idf(corpus_grams: &[BTreeSet<String>], n_docs: usize) -> HashMap<String, f64> {
    let mut df: HashMap<String, usize> = HashMap::new();
    for g in corpus_grams { for t in g { *df.entry(t.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, d)| {
            let idf = ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0;
            (g, idf)
        })
        .collect()
}

fn ngram_set(_text: &str) -> BTreeSet<String> { BTreeSet::new() } // stub: see E78 for real impl

fn idf2_weight(text: &str, idf: &HashMap<String, f64>) -> f64 {
    ngram_set(text).iter().map(|g| {
        let v = *idf.get(g.as_str()).unwrap_or(&1.0);
        v * v
    }).sum()
}
