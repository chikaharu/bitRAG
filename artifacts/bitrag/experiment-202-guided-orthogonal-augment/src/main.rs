use std::collections::BTreeSet;

use bitrag_core::bitset::DocBits;
use bitrag_core::corpus::load_corpus;
use bitrag_core::idf::Vocab;
use bitrag_core::ngram::gram_set;

const N_DOCS: usize = 300;
const TAU_PERMILLE: usize = 50;
const HILL_ITERS: u32 = 8000;
const SEED: u64 = 0xBEEF_CAFE_1234_5678;

/// Build the substitution/insertion character alphabet directly from the corpus.
/// This makes Sub/Ins fair on non-ASCII corpora (e.g. Japanese law): a single
/// char draw inserts a corpus codepoint at a UTF-8 boundary instead of a stray
/// ASCII byte that would break UTF-8 and never match a 4-gram.
fn corpus_chars(docs: &[String]) -> Vec<char> {
    let mut set: BTreeSet<char> = BTreeSet::new();
    for d in docs {
        for c in d.chars() { set.insert(c); }
    }
    set.into_iter().collect()
}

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
    for &i in &chosen {
        q.set(i);
    }
    (q, chosen)
}

fn doc_from_text(text: &str, vocab: &Vocab) -> DocBits {
    vocab.to_docbits(&gram_set(text))
}

fn unmet_target_grams<'a>(target_idx: &'a [usize], current: &DocBits) -> Vec<usize> {
    target_idx.iter()
        .filter(|&&i| (current.words[i / 64] >> (i % 64)) & 1 == 0)
        .copied()
        .collect()
}

enum Mut { Sub, Ins, Del, Graft }

/// Char-aware mutation. Sub/Ins draw from the corpus codepoint alphabet so the
/// candidate is always valid UTF-8 and the inserted unit is a real corpus char
/// (not a stray ASCII byte that would break UTF-8 on Japanese text).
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
            if let Some(g) = graft {
                let i = rng.range((chars.len() + 1) as u32) as usize;
                chars.insert(i, ' ');
                for (k, c) in g.chars().enumerate() {
                    chars.insert(i + 1 + k, c);
                }
            }
        }
    }
    chars.into_iter().collect()
}

fn hill_climb_guided(
    target: &DocBits,
    target_idx: &[usize],
    vocab: &Vocab,
    seed_text: &str,
    rng: &mut Lcg,
    max_iter: u32,
    allow_neutral: bool,
    enable_graft: bool,
    alphabet: &[char],
) -> (String, u32, u32, Vec<(u32, u32)>, [u32; 4]) {
    let mut s: String = seed_text.to_string();
    let mut best_b = doc_from_text(seed_text, vocab);
    let mut best_h = hamming_xor(&best_b, target);
    let initial_h = best_h;
    let mut accepted: u32 = 0;
    let mut trace: Vec<(u32, u32)> = Vec::new();
    trace.push((0, initial_h));
    let mut by_op: [u32; 4] = [0, 0, 0, 0];

    for it in 1..=max_iter {
        let mut graft_str: Option<String> = None;
        let op_pick = rng.range(if enable_graft { 8 } else { 3 });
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
        let cand = mutate(&s, op, rng, graft_str.as_deref(), alphabet);
        let cb = doc_from_text(&cand, vocab);
        let h = hamming_xor(&cb, target);
        let accept = if allow_neutral { h <= best_h } else { h < best_h };
        if accept {
            if h < best_h {
                accepted += 1;
                if accepted % 50 == 0 || h == 0 {
                    trace.push((it, h));
                }
            }
            s = cand;
            best_b = cb;
            best_h = h;
            by_op[op_idx] += 1;
        }
    }
    trace.push((max_iter, best_h));
    (s, initial_h, best_h, trace, by_op)
}

fn shorten(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    if s.chars().count() <= max { s }
    else { format!("{}…", s.chars().take(max).collect::<String>()) }
}

fn rank_against(query: &DocBits, docs: &[DocBits]) -> Vec<(usize, u32, u32)> {
    let mut v: Vec<(usize, u32, u32)> = docs.iter().enumerate()
        .map(|(i, d)| (i, intersection(query, d), popcount(d)))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn print_topk(label: &str, ranking: &[(usize, u32, u32)], texts: &[String], k: usize, mark: Option<usize>) {
    println!("  [{}]", label);
    for (rank, (i, inter, pop)) in ranking.iter().take(k).enumerate() {
        let tag = if Some(*i) == mark { "★" } else { " " };
        println!("    #{:>2} {} doc[{:>3}]  inter={:>4}  |D|={:>4}  | {}",
            rank + 1, tag, i, inter, pop, shorten(&texts[*i], 70));
    }
}

fn find_rank(ranking: &[(usize, u32, u32)], target_idx: usize) -> Option<usize> {
    ranking.iter().position(|(i, _, _)| *i == target_idx).map(|p| p + 1)
}

fn run_variant(
    label: &str,
    target: &DocBits,
    target_idx: &[usize],
    vocab: &Vocab,
    seed_text: &str,
    docs_text: &[String],
    docs: &[DocBits],
    rng_seed: u64,
    allow_neutral: bool,
    enable_graft: bool,
    alphabet: &[char],
) {
    let mut rng = Lcg::new(rng_seed);
    println!("\n────────────────────────────────────────");
    println!("variant: {}", label);
    println!("  allow_neutral = {}, enable_graft = {}", allow_neutral, enable_graft);
    let (synth, h0, hf, trace, by_op) = hill_climb_guided(
        target, target_idx, vocab, seed_text, &mut rng, HILL_ITERS,
        allow_neutral, enable_graft, alphabet);
    let pct = 100u32.saturating_sub(hf.saturating_mul(100) / h0.max(1));
    println!("  H(seed,q*)={}  →  H(s*,q*)={}  ({}% closer)", h0, hf, pct);
    println!("  accepts by op: Sub={} Ins={} Del={} Graft={}", by_op[0], by_op[1], by_op[2], by_op[3]);
    print!("  trace:");
    for (it, h) in &trace {
        print!("  ({},{})", it, h);
    }
    println!();
    println!("  s* (len={}):", synth.len());
    println!("    {}", shorten(&synth, 240));

    let synth_bits = doc_from_text(&synth, vocab);
    let synth_pop = popcount(&synth_bits);
    let synth_inter_q = intersection(target, &synth_bits);
    println!("  |DocBits(s*)| = {}   intersection(q*, s*) = {}", synth_pop, synth_inter_q);

    let mut docs_aug_text = docs_text.to_vec();
    docs_aug_text.push(synth.clone());
    let docs_aug: Vec<DocBits> = docs_aug_text.iter()
        .map(|t| vocab.to_docbits(&gram_set(t)))
        .collect();
    let synth_idx = docs_aug.len() - 1;

    let rank_aug = rank_against(target, &docs_aug);
    println!("  [self-search q* on C']");
    for (rank, (i, inter, pop)) in rank_aug.iter().take(5).enumerate() {
        let tag = if *i == synth_idx { "★" } else { " " };
        println!("    #{:>2} {} doc[{:>3}]  inter={:>4}  |D|={:>4}  | {}",
            rank + 1, tag, i, inter, pop, shorten(&docs_aug_text[*i], 70));
    }
    let s_rank = find_rank(&rank_aug, synth_idx).unwrap_or(0);
    println!("  → s* rank = #{}", s_rank);

    let queries = ["Mr Darcy", "Elizabeth", "marriage", "love", "letter"];
    let mut total_stab = 0u32;
    let mut shifted = 0u32;
    for q in &queries {
        let qb = doc_from_text(q, vocab);
        if popcount(&qb) == 0 { continue; }
        let rb = rank_against(&qb, docs);
        let ra = rank_against(&qb, &docs_aug);
        let top_b: Vec<usize> = rb.iter().take(5).map(|x| x.0).collect();
        let top_a: Vec<usize> = ra.iter().filter(|x| x.0 != synth_idx).take(5).map(|x| x.0).collect();
        let same: u32 = top_b.iter().zip(top_a.iter()).filter(|(a, b)| a == b).count() as u32;
        let s_in_q = find_rank(&ra, synth_idx).unwrap_or(0);
        let inter_q = intersection(&qb, &synth_bits);
        total_stab += same;
        if same < 5 { shifted += 1; }
        println!("  natural q={:?}: top-5 stable {}/5 | s* rank={} inter(Q,s*)={}",
            q, same, s_in_q, inter_q);
    }
    println!("  → contamination summary: {}/{} queries shifted, total stable bits {}/25",
        shifted, queries.len(), total_stab);
}

fn main() {
    println!("=== experiment-202: guided orthogonal corpus augmentation ===");
    println!("axiom: A0 (integer/bitwise only)");
    println!();

    let raw = load_corpus("../corpora/english_pride_prejudice.txt");
    let docs_text: Vec<String> = raw.into_iter()
        .filter(|l| l.trim().len() > 40)
        .take(N_DOCS)
        .collect();
    let n = docs_text.len();
    let gram_lists: Vec<BTreeSet<String>> = docs_text.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let nw = vocab.nw;
    let vocab_sz = vocab.terms.len();
    let docs: Vec<DocBits> = gram_lists.iter().map(|g| vocab.to_docbits(g)).collect();
    println!("[setup] N={} docs   vocab_sz={}   nw={} (={} bits)", n, vocab_sz, nw, nw * 64);

    let alphabet = corpus_chars(&docs_text);
    assert!(!alphabet.is_empty(), "corpus alphabet is empty: cannot sample Sub/Ins characters");
    println!("[alphabet] corpus chars: |Σ|={} (codepoint set, drives Sub/Ins)", alphabet.len());

    let freq = bit_freq(&docs, nw);
    let (q_star, q_idx) = make_orthogonal_query(&freq, nw, vocab_sz, TAU_PERMILLE);
    let q_pop = popcount(&q_star);
    println!("[q*] bottom-{}‰ rare bits   |q*|={}   |target_idx|={}", TAU_PERMILLE, q_pop, q_idx.len());

    let zero_freq: usize = q_idx.iter().filter(|&&i| freq[i] == 0).count();
    println!("     of which freq=0 (truly absent in C): {}", zero_freq);

    let seed_text = docs_text.iter()
        .filter(|t| t.len() >= 80 && t.len() <= 160)
        .next()
        .cloned()
        .unwrap_or_else(|| docs_text[0].clone());
    println!("[seed] (len={}): {:?}", seed_text.len(), shorten(&seed_text, 100));

    run_variant("V0 baseline (E201): greedy<, no graft", &q_star, &q_idx, &vocab,
        &seed_text, &docs_text, &docs, SEED, false, false, &alphabet);

    run_variant("V1 +neutral (h<=)", &q_star, &q_idx, &vocab,
        &seed_text, &docs_text, &docs, SEED, true, false, &alphabet);

    run_variant("V2 +graft (target-gram insert)", &q_star, &q_idx, &vocab,
        &seed_text, &docs_text, &docs, SEED, false, true, &alphabet);

    run_variant("V3 +neutral +graft", &q_star, &q_idx, &vocab,
        &seed_text, &docs_text, &docs, SEED, true, true, &alphabet);

    println!();
    println!("=== end experiment-202 ===");
}
