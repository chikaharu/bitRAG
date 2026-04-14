use rand::prelude::*;
use std::time::Instant;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let text = text.to_lowercase();
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < n {
        return vec![];
    }
    (0..=chars.len() - n)
        .map(|i| chars[i..i + n].iter().collect())
        .collect()
}

fn grams(text: &str) -> Vec<String> {
    let mut g = std::collections::BTreeSet::new();
    for n in [1usize, 2, 3] {
        for x in ngrams(text, n) {
            g.insert(x);
        }
    }
    g.into_iter().collect()
}

fn pair_count(a: &[String], b: &[String]) -> usize {
    let pa: std::collections::BTreeSet<(String, String)> = a
        .iter()
        .flat_map(|x| a.iter().map(move |y| (x.clone(), y.clone())))
        .filter(|(x, y)| x < y)
        .collect();
    let pb: std::collections::BTreeSet<(String, String)> = b
        .iter()
        .flat_map(|x| b.iter().map(move |y| (x.clone(), y.clone())))
        .filter(|(x, y)| x < y)
        .collect();
    pa.intersection(&pb).count()
}

fn popcount_and(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).map(|(x, y)| (x & y) as usize).sum()
}

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",
        "タイトル 作品 断片",
        "西遊記 は 旅 と 冒険",
        "ノイズ だ これは 無関係",
    ];
    let gs: Vec<Vec<String>> = texts.iter().map(|t| grams(t)).collect();
    let mut vocab = std::collections::BTreeSet::new();
    for g in &gs {
        for x in g {
            vocab.insert(x.clone());
        }
    }
    let vocab: Vec<String> = vocab.into_iter().collect();
    let index: std::collections::HashMap<String, usize> = vocab.iter().cloned().enumerate().map(|(i, g)| (g, i)).collect();
    let d = vocab.len();
    let to_bitvec = |g: &[String]| {
        let mut v = vec![0u8; d];
        for x in g {
            if let Some(&i) = index.get(x) {
                v[i] = 1;
            }
        }
        v
    };
    let vecs: Vec<Vec<u8>> = gs.iter().map(|g| to_bitvec(g)).collect();
    let q = "水滸伝 西遊記";
    let gq = grams(q);
    let vq = to_bitvec(&gq);

    let start = Instant::now();
    let naive_scores: Vec<usize> = gs.iter().map(|gi| pair_count(&gq, gi)).collect();
    let t_naive = start.elapsed();

    let start = Instant::now();
    let bit_scores: Vec<usize> = vecs.iter().map(|vi| {
        let k = popcount_and(&vq, vi);
        k * k
    }).collect();
    let t_bit = start.elapsed();

    println!("=== Timing ===");
    println!("Naive pair: {:.4} sec", t_naive.as_secs_f64());
    println!("Bitset: {:.4} sec", t_bit.as_secs_f64());
    println!();
    println!("=== Top results (naive vs bit) ===");
    let mut ni: Vec<usize> = (0..naive_scores.len()).collect();
    ni.sort_by_key(|&i| std::cmp::Reverse(naive_scores[i]));
    for i in ni.iter().take(4) {
        println!("Naive: {} | {}", naive_scores[*i], texts[*i]);
    }
    println!("---");
    let mut bi: Vec<usize> = (0..bit_scores.len()).collect();
    bi.sort_by_key(|&i| std::cmp::Reverse(bit_scores[i]));
    for i in bi.iter().take(4) {
        println!("Bit: {} | {}", bit_scores[*i], texts[*i]);
    }
}