use std::collections::BTreeSet;

use bitrag_core::bitset::DocBits;
use bitrag_core::corpus::load_corpus;
use bitrag_core::idf::Vocab;
use bitrag_core::ngram::gram_set;

const N_DOCS: usize = 300;
const TAU_PERMILLE: usize = 50;
const HILL_ITERS: u32 = 8000;
const SEED: u64 = 0xBEEF_CAFE_1234_5678;
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz ETIANROSHDLCUMWFGYPB,.;'\"-";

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

fn make_orthogonal_query(freq: &[u32], nw: usize, vocab_sz: usize, tau_permille: usize) -> DocBits {
    let mut by_freq: Vec<usize> = (0..vocab_sz).collect();
    by_freq.sort_by_key(|&i| freq[i]);
    let cutoff = vocab_sz * tau_permille / 1000;
    let mut q = DocBits::new(nw);
    for &i in &by_freq[..cutoff] {
        q.set(i);
    }
    q
}

fn doc_from_text(text: &str, vocab: &Vocab) -> DocBits {
    vocab.to_docbits(&gram_set(text))
}

fn mutate(s: &[u8], rng: &mut Lcg) -> Vec<u8> {
    let mut out = s.to_vec();
    if out.is_empty() {
        out.push(ALPHABET[rng.range(ALPHABET.len() as u32) as usize]);
        return out;
    }
    let op = rng.range(3);
    match op {
        0 => {
            let i = rng.range(out.len() as u32) as usize;
            out[i] = ALPHABET[rng.range(ALPHABET.len() as u32) as usize];
        }
        1 => {
            let i = rng.range((out.len() + 1) as u32) as usize;
            out.insert(i, ALPHABET[rng.range(ALPHABET.len() as u32) as usize]);
        }
        _ => {
            if out.len() > 4 {
                let i = rng.range(out.len() as u32) as usize;
                out.remove(i);
            }
        }
    }
    out
}

fn hill_climb(
    target: &DocBits,
    vocab: &Vocab,
    seed_text: &str,
    rng: &mut Lcg,
    max_iter: u32,
) -> (String, u32, u32, Vec<(u32, u32)>) {
    let mut s: Vec<u8> = seed_text.bytes().collect();
    let mut best = doc_from_text(seed_text, vocab);
    let mut best_h = hamming_xor(&best, target);
    let initial_h = best_h;
    let mut accepted: u32 = 0;
    let mut trace: Vec<(u32, u32)> = Vec::new();
    trace.push((0, initial_h));
    for it in 1..=max_iter {
        let cand = mutate(&s, rng);
        if std::str::from_utf8(&cand).is_err() { continue; }
        let s_str = std::str::from_utf8(&cand).unwrap();
        let cb = doc_from_text(s_str, vocab);
        let h = hamming_xor(&cb, target);
        if h < best_h {
            s = cand;
            best = cb;
            best_h = h;
            accepted += 1;
            if accepted % 25 == 0 || h == 0 {
                trace.push((it, h));
            }
        }
    }
    let _ = best;
    (String::from_utf8(s).unwrap(), initial_h, best_h, trace)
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

fn main() {
    println!("=== experiment-201: orthogonal corpus augmentation ===");
    println!("axiom: A0 (integer/bitwise only, no float literals)");
    println!();

    let raw = load_corpus("../corpora/english_pride_prejudice.txt");
    let docs_text: Vec<String> = raw.into_iter()
        .filter(|l| l.trim().len() > 40)
        .take(N_DOCS)
        .collect();
    let n = docs_text.len();
    println!("[1] corpus loaded");
    println!("    file: ../corpora/english_pride_prejudice.txt");
    println!("    docs (after filter, take {}): N={}", N_DOCS, n);

    let gram_lists: Vec<BTreeSet<String>> = docs_text.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let nw = vocab.nw;
    let vocab_sz = vocab.terms.len();
    let docs: Vec<DocBits> = gram_lists.iter().map(|g| vocab.to_docbits(g)).collect();
    println!("    vocab_sz = {}, nw = {} (={} bits)", vocab_sz, nw, nw * 64);
    let avg_pop: u32 = docs.iter().map(|d| popcount(d)).sum::<u32>() / n as u32;
    println!("    avg |DocBits| = {}", avg_pop);
    println!();

    println!("[2] orthogonal query q* (minority-bit, bottom {}‰ frequency)", TAU_PERMILLE);
    let freq = bit_freq(&docs, nw);
    let q_star = make_orthogonal_query(&freq, nw, vocab_sz, TAU_PERMILLE);
    let q_pop = popcount(&q_star);
    println!("    |q*| = {} bits set", q_pop);
    let h_to_docs: Vec<u32> = docs.iter().map(|d| hamming_xor(d, &q_star)).collect();
    let h_min = *h_to_docs.iter().min().unwrap();
    let h_max = *h_to_docs.iter().max().unwrap();
    let h_mean: u32 = h_to_docs.iter().sum::<u32>() / n as u32;
    let inter_max: u32 = docs.iter().map(|d| intersection(&q_star, d)).max().unwrap();
    println!("    hamming(q*, doc): min={} mean={} max={}", h_min, h_mean, h_max);
    println!("    max intersection(q*, any existing doc) = {}", inter_max);
    println!();

    println!("[3] hill-climb generation of s* (objective: min H(DocBits(s), q*))");
    let mut rng = Lcg::new(SEED);
    let seed_text = docs_text.iter()
        .filter(|t| t.len() >= 20 && t.len() <= 60)
        .next()
        .cloned()
        .unwrap_or_else(|| docs_text[0].clone());
    println!("    seed (len={}): {:?}", seed_text.len(), shorten(&seed_text, 80));
    let (synth, h0, hf, trace) = hill_climb(&q_star, &vocab, &seed_text, &mut rng, HILL_ITERS);
    println!("    iterations = {}, accepted improvements logged: {}", HILL_ITERS, trace.len() - 1);
    println!("    H(seed, q*) = {}  →  H(s*, q*) = {}   (Δ = -{})", h0, hf, h0 - hf);
    println!("    trace (every 25th accepted step):");
    for (it, h) in &trace {
        println!("      iter={:>5}  H={}", it, h);
    }
    println!("    s* (len={}):", synth.len());
    println!("      {}", shorten(&synth, 240));
    let synth_bits = doc_from_text(&synth, &vocab);
    let synth_inter = intersection(&q_star, &synth_bits);
    let synth_pop = popcount(&synth_bits);
    println!("    intersection(q*, s*) = {}   |DocBits(s*)| = {}", synth_inter, synth_pop);
    println!();

    println!("[4] augmented corpus C' = C ∪ {{s*}}  (vocab fixed)");
    let mut docs_aug_text = docs_text.clone();
    docs_aug_text.push(synth.clone());
    let docs_aug: Vec<DocBits> = docs_aug_text.iter()
        .map(|t| vocab.to_docbits(&gram_set(t)))
        .collect();
    let synth_idx = docs_aug.len() - 1;
    println!("    |C'| = {}   s* index = {}", docs_aug.len(), synth_idx);
    println!();

    println!("[5A] self-search: query = q* itself");
    let rank_base = rank_against(&q_star, &docs);
    let rank_aug = rank_against(&q_star, &docs_aug);
    print_topk("baseline C", &rank_base, &docs_text, 5, None);
    print_topk("augmented C'", &rank_aug, &docs_aug_text, 5, Some(synth_idx));
    let s_rank = find_rank(&rank_aug, synth_idx).unwrap_or(0);
    let s_inter = rank_aug.iter().find(|(i, _, _)| *i == synth_idx).map(|x| x.1).unwrap_or(0);
    let top1_base_inter = rank_base[0].1;
    println!();
    println!("    s* rank in C' = {}   intersection(q*, s*) = {}", s_rank, s_inter);
    let lift_pct = s_inter.saturating_mul(100) / top1_base_inter.max(1);
    println!("    baseline top-1 intersection = {}   →  s* / baseline top-1 = {}%",
        top1_base_inter, lift_pct);
    println!();

    println!("[5B] natural query contamination test");
    let queries = ["Mr Darcy", "Elizabeth", "marriage", "love", "letter"];
    for q in &queries {
        let qb = doc_from_text(q, &vocab);
        let q_pop_q = popcount(&qb);
        if q_pop_q == 0 {
            println!("\n  query={:?}  → no in-vocab grams, skip", q);
            continue;
        }
        let rb = rank_against(&qb, &docs);
        let ra = rank_against(&qb, &docs_aug);
        println!("\n  query={:?}   |Q|={} bits", q, q_pop_q);
        print_topk("baseline C", &rb, &docs_text, 3, None);
        print_topk("augmented C'", &ra, &docs_aug_text, 3, Some(synth_idx));
        let s_in_q = find_rank(&ra, synth_idx).unwrap_or(0);
        let synth_inter_q = intersection(&qb, &synth_bits);
        println!("    s* rank under this query = {}   intersection(Q, s*) = {}", s_in_q, synth_inter_q);
        let top_b: Vec<usize> = rb.iter().take(5).map(|x| x.0).collect();
        let top_a: Vec<usize> = ra.iter().take(5).filter(|x| x.0 != synth_idx).take(5).map(|x| x.0).collect();
        let same: usize = top_b.iter().zip(top_a.iter()).filter(|(a, b)| a == b).count();
        println!("    top-5 stability (excluding s*): {}/5 positions identical", same);
    }
    println!();

    println!("[6] summary");
    println!("    - q* covers {} rare bits (bottom {}‰ of vocab)", q_pop, TAU_PERMILLE);
    println!("    - hill-climb reduced H(seed,q*)={} to H(s*,q*)={} ({}% closer)",
        h0, hf, 100u32.saturating_sub(hf * 100 / h0.max(1)));
    println!("    - in C', s* ranks #{} for q* with intersection={} vs baseline top-1={}",
        s_rank, s_inter, top1_base_inter);
    println!("    - natural-query top-5 lists: see [5B] for shift counts");
    println!();
    println!("=== end experiment-201 ===");
}
