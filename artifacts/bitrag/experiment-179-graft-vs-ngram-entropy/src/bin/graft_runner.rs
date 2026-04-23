// E179: E202 V3 を 3 コーパスで再実行し、変異種別ごとの提案/受理を計数する。
// 第 1 引数: コーパス名 (law | rust | mixture | mix:<p_law_percent>)
//   mix:<p>  ... law を p%、rust を (100-p)% で Bresenham インタリーブした合成
//                 (Task 14 sweep で使用、p ∈ {0,10,...,100} 推奨)
//
// 出力フォーマット (1 行 1 コーパス、TSV):
//   CORPUS\t<name>\tN\tvocab_sz\talpha_sz\tq_pop\tH0\tHf\tpct\ts_rank\tinter\t|s*|\t
//   prop_sub\tprop_ins\tprop_del\tprop_graft\t
//   acc_sub\tacc_ins\tacc_del\tacc_graft\t
//   rate_sub_ppm\trate_ins_ppm\trate_del_ppm\trate_graft_ppm
//
// alpha_sz は task #15 (corpus-aware char alphabet) で追加。Sub/Ins が引く
// codepoint 集合の大きさ |Σ|。

#[path = "../loader.rs"] mod loader;

use std::collections::BTreeSet;
use bitrag_core::bitset::DocBits;
use bitrag_core::idf::Vocab;
use bitrag_core::ngram::gram_set;

const TAU_PERMILLE: usize = 50;
const HILL_ITERS: u32 = 8000;
const SEED: u64 = 0xBEEF_CAFE_1234_5678;

struct Lcg { state: u64 }
impl Lcg {
    fn new(seed: u64) -> Self { Self { state: seed } }
    fn next_u32(&mut self) -> u32 {
        self.state = self.state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.state >> 32) as u32
    }
    fn range(&mut self, n: u32) -> u32 { if n == 0 { 0 } else { self.next_u32() % n } }
}

fn hamming_xor(a: &DocBits, b: &DocBits) -> u32 {
    a.words.iter().zip(&b.words).map(|(x, y)| (x ^ y).count_ones()).sum()
}
fn intersection(a: &DocBits, b: &DocBits) -> u32 {
    a.words.iter().zip(&b.words).map(|(x, y)| (x & y).count_ones()).sum()
}
fn popcount(d: &DocBits) -> u32 {
    d.words.iter().map(|w| w.count_ones()).sum()
}

fn bit_freq(docs: &[DocBits], nw: usize) -> Vec<u32> {
    let mut freq = vec![0u32; nw * 64];
    for d in docs {
        for w in 0..nw {
            let mut bits = d.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                freq[w * 64 + pos] += 1;
                bits &= bits - 1;
            }
        }
    }
    freq
}

fn make_orthogonal_query(freq: &[u32], nw: usize, vocab_sz: usize, tau_permille: usize) -> (DocBits, Vec<usize>) {
    let mut by_freq: Vec<usize> = (0..vocab_sz).collect();
    by_freq.sort_by_key(|&i| freq[i]);
    let cutoff = vocab_sz * tau_permille / 1000;
    let mut q = DocBits::new(nw);
    let chosen: Vec<usize> = by_freq[..cutoff].to_vec();
    for &i in &chosen { q.set(i); }
    (q, chosen)
}

fn doc_from_text(text: &str, vocab: &Vocab) -> DocBits {
    vocab.to_docbits(&gram_set(text))
}

fn unmet_target_grams(target_idx: &[usize], current: &DocBits) -> Vec<usize> {
    target_idx.iter()
        .filter(|&&i| (current.words[i / 64] >> (i % 64)) & 1 == 0)
        .copied()
        .collect()
}

enum Mut { Sub, Ins, Del, Graft }

/// Build the Sub/Ins alphabet from the actual corpus codepoints. Using bytes
/// from a fixed ASCII set (the previous behaviour) artificially depressed
/// Sub/Ins/Del acceptance on Japanese law because every single-byte mutation
/// either broke UTF-8 or never produced a valid Japanese 4-gram. With a
/// codepoint-level alphabet, Sub/Ins always emit a real corpus character at a
/// UTF-8 boundary.
fn corpus_chars(docs: &[String]) -> Vec<char> {
    let mut set: std::collections::BTreeSet<char> = std::collections::BTreeSet::new();
    for d in docs {
        for c in d.chars() { set.insert(c); }
    }
    set.into_iter().collect()
}

fn mutate(s: &str, op: Mut, rng: &mut Lcg, graft: Option<&str>, alphabet: &[char]) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        let c = alphabet[rng.range(alphabet.len() as u32) as usize];
        chars.push(c);
        return chars.into_iter().collect();
    }
    match op {
        Mut::Sub => {
            let i = rng.range(chars.len() as u32) as usize;
            chars[i] = alphabet[rng.range(alphabet.len() as u32) as usize];
        }
        Mut::Ins => {
            let i = rng.range((chars.len() + 1) as u32) as usize;
            chars.insert(i, alphabet[rng.range(alphabet.len() as u32) as usize]);
        }
        Mut::Del => {
            if chars.len() > 4 {
                let i = rng.range(chars.len() as u32) as usize;
                chars.remove(i);
            }
        }
        Mut::Graft => {
            // Insert the grafted vocab term contiguously at a *char* boundary
            // (Vec<char> already guarantees this — no UTF-8 byte-index hazard).
            // We deliberately do NOT inject an ASCII ' ' separator: on Japanese
            // corpora the space is not in the alphabet, so the 3 boundary
            // n-grams it creates fall out of vocab and unfairly depress graft
            // acceptance for `mix:100` (Task 18). Without the separator, the
            // boundary n-grams use real corpus characters on every language,
            // and the grafted 4-gram itself is still contiguous in `chars`,
            // so `gram_set` still emits it.
            if let Some(g) = graft {
                let i = rng.range((chars.len() + 1) as u32) as usize;
                for (k, c) in g.chars().enumerate() {
                    chars.insert(i + k, c);
                }
            }
        }
    }
    chars.into_iter().collect()
}

struct RunOut {
    h0: u32, hf: u32, s_text: String,
    prop: [u64; 4],
    acc:  [u64; 4],
}

fn hill_climb_v3(
    target: &DocBits,
    target_idx: &[usize],
    vocab: &Vocab,
    seed_text: &str,
    rng: &mut Lcg,
    max_iter: u32,
    alphabet: &[char],
) -> RunOut {
    let mut s: String = seed_text.to_string();
    let mut best_b = doc_from_text(seed_text, vocab);
    let mut best_h = hamming_xor(&best_b, target);
    let initial_h = best_h;
    let mut prop = [0u64; 4];
    let mut acc  = [0u64; 4];

    for _ in 1..=max_iter {
        let mut graft_str: Option<String> = None;
        let op_pick = rng.range(8);
        let op = match op_pick {
            0 => Mut::Sub,
            1 => Mut::Ins,
            2 => Mut::Del,
            _ => {
                let unmet = unmet_target_grams(target_idx, &best_b);
                if unmet.is_empty() {
                    Mut::Sub
                } else {
                    let pick = unmet[rng.range(unmet.len() as u32) as usize];
                    graft_str = Some(vocab.terms[pick].clone());
                    Mut::Graft
                }
            }
        };
        let op_idx = match &op {
            Mut::Sub => 0, Mut::Ins => 1, Mut::Del => 2, Mut::Graft => 3,
        };
        prop[op_idx] += 1;
        let cand = mutate(&s, op, rng, graft_str.as_deref(), alphabet);
        let cb = doc_from_text(&cand, vocab);
        let h = hamming_xor(&cb, target);
        // V3 = neutral-OK
        if h <= best_h {
            s = cand;
            best_b = cb;
            best_h = h;
            acc[op_idx] += 1;
        }
    }
    RunOut {
        h0: initial_h, hf: best_h,
        s_text: s,
        prop, acc,
    }
}

fn rank_against(query: &DocBits, docs: &[DocBits]) -> Vec<(usize, u32, u32)> {
    let mut v: Vec<(usize, u32, u32)> = docs.iter().enumerate()
        .map(|(i, d)| (i, intersection(query, d), popcount(d)))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn find_rank(ranking: &[(usize, u32, u32)], target_idx: usize) -> Option<usize> {
    ranking.iter().position(|(i, _, _)| *i == target_idx).map(|p| p + 1)
}

fn main() {
    let corpus = std::env::args().nth(1).expect("usage: e179-graft-runner <corpus>");
    let docs_text = loader::load(&corpus);
    let n = docs_text.len();
    let gram_lists: Vec<BTreeSet<String>> = docs_text.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let nw = vocab.nw;
    let vocab_sz = vocab.terms.len();
    let docs: Vec<DocBits> = gram_lists.iter().map(|g| vocab.to_docbits(g)).collect();

    let freq = bit_freq(&docs, nw);
    let (q_star, q_idx) = make_orthogonal_query(&freq, nw, vocab_sz, TAU_PERMILLE);
    let q_pop = popcount(&q_star);

    let seed_text = docs_text.iter()
        .filter(|t| t.len() >= 80 && t.len() <= 160)
        .next()
        .cloned()
        .unwrap_or_else(|| docs_text[0].clone());

    let alphabet = corpus_chars(&docs_text);
    assert!(!alphabet.is_empty(), "corpus alphabet is empty for {corpus}: cannot sample Sub/Ins characters");

    let mut rng = Lcg::new(SEED);
    let r = hill_climb_v3(&q_star, &q_idx, &vocab, &seed_text, &mut rng, HILL_ITERS, &alphabet);
    let pct = 100u32.saturating_sub(r.hf.saturating_mul(100) / r.h0.max(1));

    // Augment + s* rank
    let mut docs_aug_text = docs_text.clone();
    docs_aug_text.push(r.s_text.clone());
    let docs_aug: Vec<DocBits> = docs_aug_text.iter()
        .map(|t| vocab.to_docbits(&gram_set(t)))
        .collect();
    let s_idx = docs_aug.len() - 1;
    let synth_bits = doc_from_text(&r.s_text, &vocab);
    let synth_pop = popcount(&synth_bits);
    let inter_q = intersection(&q_star, &synth_bits);
    let rank_aug = rank_against(&q_star, &docs_aug);
    let s_rank = find_rank(&rank_aug, s_idx).unwrap_or(0);

    // PPM accept rate per op
    let rate_ppm = |i: usize| -> u64 {
        if r.prop[i] == 0 { 0 } else { r.acc[i].saturating_mul(1_000_000) / r.prop[i] }
    };

    println!(
        "CORPUS\t{}\tN={}\tvocab_sz={}\talpha_sz={}\tq_pop={}\tH0={}\tHf={}\tpct={}%\ts_rank={}\tinter={}\t|s*|={}\t\
prop_sub={}\tprop_ins={}\tprop_del={}\tprop_graft={}\t\
acc_sub={}\tacc_ins={}\tacc_del={}\tacc_graft={}\t\
rate_sub_ppm={}\trate_ins_ppm={}\trate_del_ppm={}\trate_graft_ppm={}",
        corpus, n, vocab_sz, alphabet.len(), q_pop, r.h0, r.hf, pct, s_rank, inter_q, synth_pop,
        r.prop[0], r.prop[1], r.prop[2], r.prop[3],
        r.acc[0],  r.acc[1],  r.acc[2],  r.acc[3],
        rate_ppm(0), rate_ppm(1), rate_ppm(2), rate_ppm(3),
    );
}
