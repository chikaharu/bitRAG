//! bitrag-modes — cdylib
//!
//! UNIX パイプ方式で協調する「圧縮モードプラグイン」。
//! C ABI でエクスポートし runner が libloading で動的ロードして呼び出す。
//!
//! エクスポート関数 (各モードに1つ):
//!   compress_mode_b / c / d / e / f
//!
//! プロトコル:
//!   in  (C string) : { "corpus_path":"...", "query":"...",
//!                       "max_docs":4, "cov_thr":0.9 }
//!   out (C string) : { "passages":"...", "info":0.92,
//!                       "chars":42, "fic_cov":0.0, "n_fic":0 }

use std::ffi::CStr;
use std::os::raw::c_char;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f32::consts::PI;

// ─── 型定義 ────────────────────────────────────────────────────────

#[derive(Clone)]
struct DocBits { words: Vec<u64> }

struct Vocab {
    terms:  Vec<String>,
    index:  HashMap<String, usize>,
    idf_sq: Vec<f32>,
    idf_lin: Vec<f32>,
    nw:     usize,
}

// ─── n-gram 生成 ───────────────────────────────────────────────────

/// n-gram セット生成
///
/// `pseudo = true` のとき2種の疑似gramを追加する:
///
/// 案A — bigram hash スロット + 直交8bitカウンタ  (順序敏感)
///   slot = (prev_char XOR curr_char) % 8
///   ← 直前文字との XOR でスロットを決める → 遷移ペアがスロットを支配
///   同じ文字でも前後関係が違えば別スロット → 案A にも順序情報が入る
///
///   先頭文字は prev=0 (番兵) として XOR
///
///   ① 初回 (slot_count[slot] == 0):
///       §p{slot}  … presence bit
///
///   ② 2回目以降 (slot 既占):
///       §c{slot}_{n}  … 直交8bitカウンタ (n = 1〜255 で飽和)
///       presence層と counter層は語彙上の別ビット → 完全直交
///
///   効果:
///     - "孤独に" ≠ "独に孤"  → XOR パターンが変わり Jaccard が下がる
///     - 文書長に依存しない
///     - 案B (遷移トークン) と組み合わせて二重の順序敏感化
///
/// 案B — gram 遷移トークン `§{bg1}→{bg2}`
///   連続bigram間のエッジを語彙化 → 順序敏感化
fn gram_set(text: &str, pseudo: bool) -> BTreeSet<String> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut s = BTreeSet::new();

    // 案A 用: スロットごとの衝突カウンタ (8bit → 0〜255で飽和)
    let mut slot_count = [0u8; 8];
    let mut prev_cp = 0u32; // 番兵: 先頭文字は 0 XOR curr

    for i in 0..n {
        // 通常 n-gram (1〜3文字)
        for len in 1..=3usize {
            if i + len <= n { s.insert(chars[i..i+len].iter().collect()); }
        }

        if pseudo {
            let curr_cp = chars[i] as u32;
            let slot = ((prev_cp ^ curr_cp) % 8) as usize; // bigram XOR スロット
            if slot_count[slot] == 0 {
                // ① presence bit (初回)
                s.insert(format!("§p{slot}"));
            } else {
                // ② 直交 8bit カウンタ (衝突時)
                s.insert(format!("§c{slot}_{}", slot_count[slot]));
            }
            slot_count[slot] = slot_count[slot].saturating_add(1);
            prev_cp = curr_cp; // 次のステップの prev に引き継ぐ

            // 案B: 連続 bigram 遷移トークン
            if i + 3 <= n {
                let g1: String = chars[i..i+2].iter().collect();
                let g2: String = chars[i+1..i+3].iter().collect();
                s.insert(format!("§{g1}→{g2}"));
            }
        }
    }
    s
}

// ─── ビット演算 ────────────────────────────────────────────────────

impl Vocab {
    fn build(texts: &[&str], pseudo: bool) -> Self {
        let n = texts.len();
        let mut df: HashMap<String, u32> = HashMap::new();
        let gram_lists: Vec<BTreeSet<String>> = texts.iter()
            .map(|t| gram_set(t, pseudo)).collect();
        for gl in &gram_lists { for g in gl { *df.entry(g.clone()).or_default() += 1; } }
        let mut terms: Vec<String> = df.keys().cloned().collect();
        terms.sort();
        let index: HashMap<String, usize> = terms.iter().enumerate()
            .map(|(i, t)| (t.clone(), i)).collect();
        let nw = (terms.len() + 63) / 64;
        let idf_sq: Vec<f32> = terms.iter().map(|t| {
            let df_t = *df.get(t).unwrap_or(&1) as f32;
            let v = ((n as f32 + 1.0) / (df_t + 0.5)).ln();
            v * v
        }).collect();
        let idf_lin: Vec<f32> = terms.iter().map(|t| {
            let df_t = *df.get(t).unwrap_or(&1) as f32;
            ((n as f32 + 1.0) / (df_t + 0.5)).ln().max(0.0)
        }).collect();
        Self { terms, index, idf_sq, idf_lin, nw }
    }

    fn to_docbits(&self, grams: &BTreeSet<String>) -> DocBits {
        let mut words = vec![0u64; self.nw];
        for g in grams {
            if let Some(&i) = self.index.get(g) {
                words[i / 64] |= 1u64 << (i % 64);
            }
        }
        DocBits { words }
    }
}

fn jaccard_bits(a: &DocBits, b: &DocBits) -> f32 {
    let (mut inter, mut union_) = (0u32, 0u32);
    for (x, y) in a.words.iter().zip(&b.words) {
        inter  += (x & y).count_ones();
        union_ += (x | y).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

fn idf_bits(a: &DocBits, b: &DocBits, idf_sq: &[f32]) -> f32 {
    let mut s = 0.0f32;
    for (wi, (x, y)) in a.words.iter().zip(&b.words).enumerate() {
        let mut bits = x & y;
        while bits != 0 {
            s += idf_sq[wi * 64 + bits.trailing_zeros() as usize];
            bits &= bits - 1;
        }
    }
    s
}

fn long_query_score(qb: &DocBits, db: &DocBits, idf_sq: &[f32], q_size: usize) -> (f32, f32, f32) {
    let raw = idf_bits(qb, db, idf_sq);
    let norm = (q_size as f32).sqrt().max(1.0);
    let score = raw / norm;
    (score, raw, norm)
}

// ─── 文分割 ────────────────────────────────────────────────────────

fn split_sentences(text: &str) -> Vec<&str> {
    const HARD: &[char] = &['。', '！', '？', '…', '\n'];
    const SOFT: &[char] = &['、', '，', '；', '：', '―', '─'];
    const MIN_CLAUSE_CHARS: usize = 6;
    let mut result: Vec<&str> = Vec::new();
    let mut start = 0;
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    let len = bytes.len();
    for idx in 0..len {
        let (_byte_pos, ch) = bytes[idx];
        let is_hard = HARD.contains(&ch);
        let is_soft = SOFT.contains(&ch);
        if !is_hard && !is_soft { continue; }
        let end_byte = bytes.get(idx + 1).map(|&(b, _)| b).unwrap_or(text.len());
        let seg = text[start..end_byte].trim();
        let seg_len = seg.chars().count();
        if is_hard && seg_len >= 4 { result.push(seg); start = end_byte; }
        else if is_soft && seg_len >= MIN_CLAUSE_CHARS { result.push(seg); start = end_byte; }
    }
    let tail = text[start..].trim();
    if tail.chars().count() >= 4 { result.push(tail); }
    if result.is_empty() { result.push(text); }
    result
}

// ─── nonce mask ────────────────────────────────────────────────────

fn build_nonce_mask(gram_lists: &[BTreeSet<String>], vocab: &Vocab) -> Vec<u64> {
    let mut df: HashMap<&str, u32> = HashMap::new();
    for gl in gram_lists { for g in gl { *df.entry(g.as_str()).or_default() += 1; } }
    let mut mask = vec![0u64; vocab.nw];
    for (i, term) in vocab.terms.iter().enumerate() {
        if df.get(term.as_str()).copied().unwrap_or(0) == 1 {
            mask[i / 64] |= 1u64 << (i % 64);
        }
    }
    mask
}

// ─── 検索 ──────────────────────────────────────────────────────────

fn retrieve<'a>(
    query: &str, texts: &[&'a str], doc_bits: &[DocBits],
    vocab: &Vocab, nonce_mask: &[u64], idf_lin: &[f32],
    max_docs: usize, cov_threshold: f32, pseudo: bool,
) -> Vec<(usize, &'a str)> {
    let gq = gram_set(query, pseudo);
    let q_size = gq.len();
    let qb = vocab.to_docbits(&gq);
    let is_long = q_size >= 20;
    let n = texts.len();
    let nonce_hits: Vec<u32> = doc_bits.iter().map(|db| {
        qb.words.iter().zip(&db.words).zip(nonce_mask)
            .map(|((q, d), nm)| (q & d & nm).count_ones()).sum()
    }).collect();
    let jaccards: Vec<f32> = doc_bits.iter().map(|db| jaccard_bits(&qb, db)).collect();
    let best_j = jaccards.iter().cloned().fold(0.0f32, f32::max);
    let adaptive_min = (best_j * 0.15).max(if is_long { 0.005 } else { 0.02 });
    let scores: Vec<f32> = if is_long {
        doc_bits.iter().map(|db| {
            let (sc, _, _) = long_query_score(&qb, db, &vocab.idf_sq, q_size); sc
        }).collect()
    } else { jaccards.clone() };
    let mut candidates: Vec<(usize, f32)> = (0..n)
        .filter(|&i| (scores[i] > 1e-9 || nonce_hits[i] > 0) && jaccards[i] >= adaptive_min)
        .map(|i| {
            let adj = if nonce_hits[i] > 0 { nonce_hits[i] as f32 * 10.0 + scores[i] } else { scores[i] };
            (i, adj)
        }).collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    candidates.truncate(max_docs * 3);
    let mut remaining = qb.words.clone();
    let q_total_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w];
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();
    let mut selected = Vec::new();
    let mut used = vec![false; candidates.len()];
    let mut cum_idf = 0.0f32;
    for _ in 0..max_docs {
        let best = candidates.iter().enumerate().filter(|(ci, _)| !used[*ci])
            .map(|(ci, (di, _))| {
                let gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining[w] & doc_bits[*di].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                (ci, gain)
            }).max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        if let Some((bi, gain)) = best {
            if gain < 1e-9 { break; }
            let (di, _) = candidates[bi];
            for w in 0..vocab.nw { remaining[w] &= !doc_bits[di].words[w]; }
            cum_idf += gain;
            used[bi] = true;
            selected.push((di, texts[di]));
            if cum_idf / q_total_idf.max(1e-9) >= cov_threshold { break; }
        } else { break; }
    }
    selected
}

// ─── SVD (冪乗法) ──────────────────────────────────────────────────

fn svd_power(mat: &[f32], nrow: usize, ncol: usize, rank: usize, iters: usize) -> Vec<Vec<f32>> {
    if nrow == 0 || ncol == 0 || rank == 0 { return vec![]; }
    let mut vecs: Vec<Vec<f32>> = Vec::new();
    let mut residual = mat.to_vec();
    for _ in 0..rank {
        let mut v: Vec<f32> = (0..ncol).map(|j| residual[j] + (j as f32 * 0.1).sin()).collect();
        let norm: f32 = v.iter().map(|x| x*x).sum::<f32>().sqrt().max(1e-9);
        for x in &mut v { *x /= norm; }
        for _ in 0..iters {
            let mut u = vec![0.0f32; nrow];
            for i in 0..nrow { for j in 0..ncol { u[i] += residual[i*ncol+j] * v[j]; } }
            let un: f32 = u.iter().map(|x| x*x).sum::<f32>().sqrt().max(1e-9);
            let u: Vec<f32> = u.iter().map(|x| x/un).collect();
            let mut v2 = vec![0.0f32; ncol];
            for i in 0..nrow { for j in 0..ncol { v2[j] += residual[i*ncol+j] * u[i]; } }
            let vn: f32 = v2.iter().map(|x| x*x).sum::<f32>().sqrt().max(1e-9);
            v = v2.iter().map(|x| x/vn).collect();
            let sigma = vn;
            if sigma < 1e-9 { break; }
        }
        let sigma: f32 = {
            let u: Vec<f32> = {
                let mut u = vec![0.0f32; nrow];
                for i in 0..nrow { for j in 0..ncol { u[i] += residual[i*ncol+j]*v[j]; } }
                let n = u.iter().map(|x|x*x).sum::<f32>().sqrt().max(1e-9);
                u.iter().map(|x|x/n).collect()
            };
            let s: f32 = (0..ncol).map(|j| {
                let r: f32 = (0..nrow).map(|i| residual[i*ncol+j] * u[i]).sum();
                r * v[j]
            }).sum();
            s.abs()
        };
        for i in 0..nrow {
            let ui: f32 = (0..ncol).map(|j| residual[i*ncol+j]*v[j]).sum::<f32>();
            for j in 0..ncol { residual[i*ncol+j] -= ui * v[j] * sigma / sigma.max(1e-9); }
        }
        vecs.push(v);
        if sigma < 1e-6 { break; }
    }
    vecs
}

// ─── DAG 構築 ──────────────────────────────────────────────────────

fn build_dag(
    sentences: &[(&str, usize)], sent_bits: &[DocBits],
    alpha_upper: f32, alpha_lower: f32, diag: f32,
) -> (Vec<Vec<f32>>, Vec<f32>, Vec<f32>) {
    let n = sentences.len();
    let mut a = vec![vec![0.0f32; n]; n];
    let mut doc_lens: HashMap<usize, usize> = HashMap::new();
    for &(_, di) in sentences { *doc_lens.entry(di).or_default() += 1; }
    for i in 0..n { a[i][i] = diag; }
    for i in 0..n {
        for j in (i+1)..n {
            let (_, di) = sentences[i]; let (_, dj) = sentences[j];
            if di != dj { continue; }
            let doc_len = *doc_lens.get(&di).unwrap_or(&1) as f32;
            let dist = (j - i) as f32;
            let seq_w = 1.0 - (dist / doc_len).min(1.0);
            let jac_w = jaccard_bits(&sent_bits[i], &sent_bits[j]);
            a[i][j] = alpha_upper * seq_w + (1.0 - alpha_upper) * jac_w;
            a[j][i] = alpha_lower * seq_w + (1.0 - alpha_lower) * jac_w;
        }
    }
    let out_deg: Vec<f32> = (0..n).map(|i| (i+1..n).map(|j| a[i][j]).sum()).collect();
    let in_deg:  Vec<f32> = (0..n).map(|i| (0..i).map(|j| a[j][i]).sum()).collect();
    (a, out_deg, in_deg)
}

// ─── トーラス FFT ──────────────────────────────────────────────────

fn build_torus_fft(
    all_sentences: &[(&str, usize)], alpha_sym: f32,
) -> (Vec<Vec<f32>>, Vec<f32>) {
    let n = all_sentences.len();
    let mut doc_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (si, &(_, di)) in all_sentences.iter().enumerate() {
        doc_map.entry(di).or_default().push(si);
    }
    let mut torus_adj = vec![vec![0.0f32; n]; n];
    let mut spectral_w = vec![0.0f32; n];
    for (_di, group) in &doc_map {
        let m = group.len();
        if m == 0 { continue; }
        let c: Vec<f32> = (0..m).map(|d| {
            if d == 0 { 1.0 } else {
                let d_circ = d.min(m - d) as f32;
                alpha_sym * (1.0 - d_circ / m as f32)
            }
        }).collect();
        let lambdas: Vec<f32> = (0..m).map(|k| {
            c.iter().enumerate().map(|(d, &cd)|
                cd * ((-2.0 * PI * k as f32 * d as f32) / m as f32).cos()
            ).sum()
        }).collect();
        for (li, &si) in group.iter().enumerate() {
            for (lj, &sj) in group.iter().enumerate() {
                let d_circ = ((li as isize - lj as isize).unsigned_abs())
                    .min(m - (li as isize - lj as isize).unsigned_abs());
                torus_adj[si][sj] = c[d_circ];
            }
        }
        for (li, &si) in group.iter().enumerate() {
            let pos = li as f32;
            spectral_w[si] = lambdas.iter().enumerate().map(|(k, &lk)| {
                if lk <= 0.0 { return 0.0; }
                let cv = (2.0 * PI * k as f32 * pos / m as f32).cos();
                lk * cv * cv / m as f32
            }).sum();
        }
    }
    (torus_adj, spectral_w)
}

// ─── 圧縮モード enum ───────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Mode { Plain, Branching, Continuity, Fiction, Torus }

// ─── greedy セット被覆 ─────────────────────────────────────────────

fn compress_sentences(
    all_sentences: &[(&str, usize)], sent_bits: &[DocBits],
    qb: &DocBits, vocab: &Vocab, idf_lin: &[f32],
    cov_thr: f32, mode: Mode,
) -> (Vec<usize>, f32, f32, usize) {
    let n_sents = all_sentences.len();
    if n_sents == 0 { return (vec![], 0.0, 0.0, 0); }

    // Fiction bits (Mode E)
    const FIC_JAC_THR: f32 = 0.03;
    let fiction_bits: Vec<u64> = if mode == Mode::Fiction {
        let mut fb = vec![0u64; vocab.nw];
        for (_si, sb) in sent_bits.iter().enumerate() {
            if jaccard_bits(qb, sb) >= FIC_JAC_THR {
                for w in 0..vocab.nw { fb[w] |= sb.words[w]; }
            }
        }
        for w in 0..vocab.nw { fb[w] &= !qb.words[w]; }
        fb
    } else { vec![0u64; vocab.nw] };

    let n_fiction_tokens = (0..vocab.nw).map(|w| fiction_bits[w].count_ones() as usize).sum::<usize>();

    // active grams
    let mut active_grams: Vec<usize> = Vec::new();
    for w in 0..vocab.nw {
        let combined = if mode == Mode::Fiction {
            qb.words[w] | fiction_bits[w]
        } else { qb.words[w] };
        let mut bits = combined;
        while bits != 0 {
            let b = bits.trailing_zeros() as usize;
            active_grams.push(w * 64 + b);
            bits &= bits - 1;
        }
    }
    let n_active = active_grams.len();
    if n_active == 0 { return (vec![], 0.0, 0.0, 0); }

    // DAG / Torus
    let (dag, out_deg, _in_deg) = if mode != Mode::Plain && mode != Mode::Torus {
        build_dag(all_sentences, sent_bits, 0.40, 0.80, 1.0)
    } else {
        let z = vec![vec![0.0f32; n_sents]; n_sents];
        let zv = vec![0.0f32; n_sents];
        (z, zv.clone(), zv)
    };
    let (torus_adj, torus_w) = if mode == Mode::Torus {
        build_torus_fft(all_sentences, 0.60)
    } else {
        (vec![vec![0.0f32; n_sents]; n_sents], vec![0.0f32; n_sents])
    };

    // IDF×deg スケール行列 (n_active × n_sents)
    let mut mat = vec![0.0f32; n_active * n_sents];
    for (ri, &gi) in active_grams.iter().enumerate() {
        let w = gi / 64; let b = gi % 64;
        let idf_val = idf_lin[gi];
        for si in 0..n_sents {
            if w < sent_bits[si].words.len() && (sent_bits[si].words[w] >> b) & 1 == 1 {
                let deg = match mode {
                    Mode::Continuity | Mode::Fiction => (1.0 + out_deg[si]).sqrt(),
                    Mode::Torus => (1.0 + torus_w[si]).sqrt(),
                    _ => 1.0,
                };
                mat[ri * n_sents + si] = idf_val * deg;
            }
        }
    }

    let rank = n_sents.min(n_active).min(6);
    let svd  = svd_power(&mat, n_active, n_sents, rank, 120);
    let pca_imp: Vec<f32> = (0..n_sents).map(|si| {
        svd.iter().map(|v| v[si].powi(2)).sum::<f32>().sqrt()
    }).collect();
    let max_pca = pca_imp.iter().cloned().fold(0.0f32, f32::max).max(1e-9);
    let pca_imp: Vec<f32> = pca_imp.iter().map(|x| x / max_pca).collect();

    // gamma
    let gamma_branch  = if mode == Mode::Branching  { 0.18f32 } else { 0.0 };
    let gamma_cont    = if mode == Mode::Continuity  { 0.15f32 } else { 0.0 };
    let gamma_fiction = if mode == Mode::Fiction     { 0.12f32 } else { 0.0 };
    let gamma_torus   = if mode == Mode::Torus       { 0.15f32 } else { 0.0 };

    let mut remaining_q = qb.words.clone();
    let mut remaining_f = fiction_bits.clone();
    let mut selected: Vec<usize> = Vec::new();
    let mut cum_q_idf = 0.0f32;
    let mut cum_f_idf = 0.0f32;

    let q_total_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w];
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();
    let f_total_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = if !fiction_bits.is_empty() { fiction_bits[w] } else { 0 };
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();

    loop {
        let adj_score: Vec<f32> = (0..n_sents).map(|si| {
            match mode {
                Mode::Plain => 0.0,
                Mode::Branching => {
                    let best = selected.iter().map(|&sj| dag[si][sj]).fold(0.0f32, f32::max);
                    1.0 - best
                }
                Mode::Continuity | Mode::Fiction => {
                    selected.iter().map(|&sj| dag[si][sj] + dag[sj][si]).sum::<f32>()
                }
                Mode::Torus => {
                    selected.iter().map(|&sj| torus_adj[si][sj]).sum::<f32>()
                }
            }
        }).collect();

        let gamma = match mode {
            Mode::Branching  => gamma_branch,
            Mode::Continuity => gamma_cont,
            Mode::Fiction    => gamma_fiction,
            Mode::Torus      => gamma_torus,
            Mode::Plain      => 0.0,
        };

        let mut cand_scores: Vec<(usize, f32)> = (0..n_sents)
            .filter(|si| !selected.contains(si))
            .map(|si| {
                let q_gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining_q[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                let f_gain: f32 = if !remaining_f.is_empty() {
                    (0..vocab.nw).map(|w| {
                        let base = w * 64; let mut s = 0.0f32;
                        let mut bits = remaining_f[w] & sent_bits[si].words[w];
                        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                    }).sum()
                } else { 0.0 };
                let idf_gain = match mode {
                    Mode::Fiction => f_gain * 1.0 + q_gain * 0.30,
                    _ => q_gain,
                };
                let score = idf_gain * (0.5 + 0.5 * pca_imp[si])
                    + gamma * adj_score[si] * (1.0 + pca_imp[si]);
                (si, score)
            }).collect();

        cand_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        let best = cand_scores.first().copied();
        match best {
            None => break,
            Some((si, score)) => {
                if score < 1e-9 { break; }
                for w in 0..vocab.nw {
                    remaining_q[w] &= !sent_bits[si].words[w];
                    if !remaining_f.is_empty() { remaining_f[w] &= !sent_bits[si].words[w]; }
                }
                let q_gain_now: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = qb.words[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                let f_gain_now: f32 = if !fiction_bits.is_empty() {
                    (0..vocab.nw).map(|w| {
                        let base = w * 64; let mut s = 0.0f32;
                        let mut bits = fiction_bits[w] & sent_bits[si].words[w];
                        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                    }).sum()
                } else { 0.0 };
                cum_q_idf += q_gain_now;
                cum_f_idf += f_gain_now;
                selected.push(si);
            }
        }

        let q_cov = cum_q_idf / q_total_idf.max(1e-9);
        let f_cov = cum_f_idf / f_total_idf.max(1e-9);

        let done = match mode {
            Mode::Fiction if n_fiction_tokens > 0 => f_cov >= 0.60 && q_cov >= cov_thr,
            _ => q_cov >= cov_thr,
        };
        if done { break; }
        if selected.len() >= n_sents { break; }
    }

    let q_info = cum_q_idf / q_total_idf.max(1e-9);
    let f_cov  = cum_f_idf / f_total_idf.max(1e-9);
    (selected, q_info, f_cov, n_fiction_tokens)
}

// ─── コア: corpus 読み込み + 全パイプライン実行 ────────────────────

fn run_pipeline(
    corpus_path: &str, query: &str,
    max_docs: usize, cov_thr: f32, mode: Mode,
    pseudo: bool,   // true: 疑似gram (案A位置トークン + 案B遷移トークン) を有効化
) -> Result<serde_json::Value, String>
{
    let raw = std::fs::read_to_string(corpus_path)
        .map_err(|e| format!("corpus read error: {e}"))?;
    let texts: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if texts.is_empty() { return Err("empty corpus".into()); }

    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t, pseudo)).collect();
    let vocab = Vocab::build(&texts, pseudo);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|g| vocab.to_docbits(g)).collect();
    let nonce_mask = build_nonce_mask(&gram_lists, &vocab);
    let idf_lin = vocab.idf_lin.clone();

    let retrieved = retrieve(
        query, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin, max_docs, cov_thr, pseudo,
    );
    if retrieved.is_empty() {
        return Ok(serde_json::json!({
            "passages": "", "info": 0.0, "chars": 0, "fic_cov": 0.0, "n_fic": 0
        }));
    }

    let mut all_sentences: Vec<(&str, usize)> = Vec::new();
    for (ri, (_, text)) in retrieved.iter().enumerate() {
        for s in split_sentences(text) { all_sentences.push((s, ri)); }
    }

    let sent_bits: Vec<DocBits> = all_sentences.iter()
        .map(|(s, _)| vocab.to_docbits(&gram_set(s, pseudo))).collect();
    let qb = vocab.to_docbits(&gram_set(query, pseudo));

    let (sel, info, fic_cov, n_fic) = compress_sentences(
        &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, cov_thr, mode,
    );

    let passages: String = sel.iter().map(|&si| {
        let (sent, doc_idx) = all_sentences[si];
        format!("[{}] {}", doc_idx + 1, sent)
    }).collect::<Vec<_>>().join("\n");

    let chars = sel.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();

    Ok(serde_json::json!({
        "passages": passages,
        "info":     info,
        "chars":    chars,
        "fic_cov":  fic_cov,
        "n_fic":    n_fic,
    }))
}

// ─── FFI 共通ヘルパー ──────────────────────────────────────────────
//
//  input_json (C string):
//    { "corpus_path":"...", "query":"...", "max_docs":4, "cov_thr":0.9 }
//
//  out_buf (caller-allocated, out_len bytes):
//    success → JSON が書き込まれ、0 を返す
//    error   → エラーメッセージが書き込まれ、-1 を返す

unsafe fn compress_impl(
    mode: Mode,
    input_json: *const c_char,
    out_buf: *mut c_char,
    out_len: usize,
) -> i32 {
    // panic をキャッチして FFI 境界を越えないようにする
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> String {
        let json_str = match CStr::from_ptr(input_json).to_str() {
            Ok(s) => s, Err(_) => return r#"{"error":"invalid utf-8"}"#.to_string(),
        };
        let v: serde_json::Value = match serde_json::from_str(json_str) {
            Ok(v) => v, Err(e) => return format!(r#"{{"error":"json parse: {e}"}}"#),
        };
        let corpus   = match v["corpus_path"].as_str() {
            Some(s) => s, None => return r#"{"error":"missing corpus_path"}"#.to_string(),
        };
        let query    = match v["query"].as_str() {
            Some(s) => s, None => return r#"{"error":"missing query"}"#.to_string(),
        };
        let max_docs = v["max_docs"].as_u64().unwrap_or(4) as usize;
        let cov_thr  = v["cov_thr"].as_f64().unwrap_or(0.9) as f32;
        let pseudo   = v["pseudo"].as_bool().unwrap_or(false);
        match run_pipeline(corpus, query, max_docs, cov_thr, mode, pseudo) {
            Ok(val)  => val.to_string(),
            Err(msg) => format!(r#"{{"error":"{msg}"}}"#),
        }
    }));

    let (code, msg) = match result {
        Ok(s)  => {
            let is_err = s.contains(r#""error""#);
            (if is_err { -1i32 } else { 0i32 }, s)
        }
        Err(_) => (-1, r#"{"error":"panic"}"#.to_string()),
    };

    // 呼び出し元バッファに書き込む (安全: caller が out_len を保証)
    if !out_buf.is_null() && out_len > 1 {
        let write_len = msg.len().min(out_len - 1);
        std::ptr::copy_nonoverlapping(msg.as_ptr(), out_buf as *mut u8, write_len);
        *out_buf.add(write_len) = 0;
    }
    code
}

// ─── C ABI エクスポート (各モード 1 関数) ──────────────────────────

/// Mode B: SVD plain (隣接なし)
#[no_mangle]
pub unsafe extern "C" fn compress_mode_b(
    input_json: *const c_char, out_buf: *mut c_char, out_len: usize,
) -> i32 { compress_impl(Mode::Plain, input_json, out_buf, out_len) }

/// Mode C: 分岐重視
#[no_mangle]
pub unsafe extern "C" fn compress_mode_c(
    input_json: *const c_char, out_buf: *mut c_char, out_len: usize,
) -> i32 { compress_impl(Mode::Branching, input_json, out_buf, out_len) }

/// Mode D: 連続強調
#[no_mangle]
pub unsafe extern "C" fn compress_mode_d(
    input_json: *const c_char, out_buf: *mut c_char, out_len: usize,
) -> i32 { compress_impl(Mode::Continuity, input_json, out_buf, out_len) }

/// Mode E: 虚構挿入主体
#[no_mangle]
pub unsafe extern "C" fn compress_mode_e(
    input_json: *const c_char, out_buf: *mut c_char, out_len: usize,
) -> i32 { compress_impl(Mode::Fiction, input_json, out_buf, out_len) }

/// Mode F: トーラスFFT基底
#[no_mangle]
pub unsafe extern "C" fn compress_mode_f(
    input_json: *const c_char, out_buf: *mut c_char, out_len: usize,
) -> i32 { compress_impl(Mode::Torus, input_json, out_buf, out_len) }

/// 利用可能なモード名一覧 (null 区切り、double-null 終端)
#[no_mangle]
pub extern "C" fn list_modes(out_buf: *mut c_char, out_len: usize) -> i32 {
    let modes = "b\0c\0d\0e\0f\0\0";
    unsafe {
        let write_len = modes.len().min(out_len);
        std::ptr::copy_nonoverlapping(modes.as_ptr(), out_buf as *mut u8, write_len);
    }
    0
}
