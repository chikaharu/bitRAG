// 実験No.30: DAG重み付き SVD コンテキスト圧縮
//
// ─── 動機 ──────────────────────────────────────────────────────────
//
//   対称隣接行列 / グラフラプラシアンの課題:
//     A[i,j] = A[j,i]  ← 前向き・後向きを区別できない
//     → 「節 i が節 j に依存するか」と「j が i に依存するか」が同一重みになる
//
// ─── 手法 (DAG) ────────────────────────────────────────────────────
//
//   非対称 DAG 行列 A (A[i,j] ≠ A[j,i] 一般):
//
//     上三角 (i < j): A[i,j] = α_U × seq_w + (1-α_U) × jac  ← 前向き辺 i→j
//     下三角 (i > j): A[i,j] = α_L × seq_w + (1-α_L) × jac  ← 後向き参照 i←j
//     対角   (i = j): A[i,i] = d₀                            ← 自己重み
//
//     α_U = 0.40  (前向き: 意味寄り — 未来は位置より内容で繋がる)
//     α_L = 0.80  (後向き: 系列寄り — 過去は位置で強く固定される)
//     d₀  = 1.00  (対角)
//
//   出次数: out[i] = Σ_{j>i} A[i,j]   (上三角行和 — 前向き影響力)
//   入次数: in[i]  = Σ_{j<i} A[j,i]   (上三角列和 — 過去からの流入)
//
//   SVD列スケール (Mode D): √(1 + out[i])  ← 前向き影響の強い節を強調
//
//   adj_score (DAG 方向付き接続度):
//     Mode C: 1 - max_{sj∈sel} A[si,sj]          ← si 視点の最大接続
//     Mode D: Σ_{sj∈sel} (A[si,sj] + A[sj,si])   ← 双方向流入合計
//      → 既選択文の近傍が優先される = 連続セグメント保持
//
// ─── 比較 ──────────────────────────────────────────────────────────
//
//   Mode A: 非圧縮 (exp28 ベースライン)
//   Mode B: SVD 圧縮 (exp29: 隣接なし)
//   Mode C: SVD + 隣接行列 (本実験)

use std::collections::{BTreeSet, HashMap};
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab, long_query_score, shorten};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

// ── ユーティリティ ───────────────────────────────────────────────
fn jaccard_bits(a: &DocBits, b: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..a.words.len().min(b.words.len()) {
        inter += (a.words[i] & b.words[i]).count_ones();
        union_ += (a.words[i] | b.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

fn norm(v: &[f32]) -> f32 { v.iter().map(|x| x * x).sum::<f32>().sqrt() }
fn normalize(v: &mut [f32]) { let n = norm(v); if n > 1e-12 { for x in v.iter_mut() { *x /= n; } } }

// ── SVD power iteration ─────────────────────────────────────────
struct SvdResult { sigma: Vec<f32>, v: Vec<Vec<f32>> }

fn svd_power(m: &[f32], rows: usize, cols: usize, rank: usize, iters: usize) -> SvdResult {
    let r = rank.min(rows).min(cols);
    let mut sigma = Vec::with_capacity(r);
    let mut v_vecs = Vec::with_capacity(r);
    let mut a = m.to_vec();

    for k in 0..r {
        let mut v = (0..cols).map(|j| (((j * 7 + k * 13 + 17) % 97) as f32 - 48.0)).collect::<Vec<_>>();
        normalize(&mut v);
        let mut u = vec![0.0f32; rows];
        let mut sig = 0.0f32;

        for _ in 0..iters {
            for i in 0..rows {
                u[i] = (0..cols).map(|j| a[i * cols + j] * v[j]).sum();
            }
            sig = norm(&u);
            if sig < 1e-12 { break; }
            for x in u.iter_mut() { *x /= sig; }
            for j in 0..cols {
                v[j] = (0..rows).map(|i| a[i * cols + j] * u[i]).sum();
            }
            let vn = norm(&v);
            if vn < 1e-12 { break; }
            for x in v.iter_mut() { *x /= vn; }
        }
        sigma.push(sig);
        v_vecs.push(v.clone());
        for i in 0..rows { for j in 0..cols { a[i * cols + j] -= sig * u[i] * v[j]; } }
    }
    SvdResult { sigma, v: v_vecs }
}

// ── 文分割 (句点 + 読点) ────────────────────────────────────────
// 文末区切り: 。！？…
// 節区切り: 、 (読点) — 最小長 >= 6文字の節のみ
fn split_sentences(text: &str) -> Vec<&str> {
    let hard = ['。', '！', '？', '…'];    // 文末 (必ず切る)
    let soft = ['、'];                     // 読点 (節が長い場合のみ切る)
    const MIN_CLAUSE_CHARS: usize = 6;

    let mut result = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();

    for (i, c) in &chars {
        let is_hard = hard.contains(c);
        let is_soft = soft.contains(c);
        if is_hard || is_soft {
            let end = i + c.len_utf8();
            let seg = text[start..end].trim();
            let seg_len = seg.chars().count();
            // 硬い区切り → 常に切る (最低4文字)
            // 柔らかい区切り → 節が長い場合のみ
            if is_hard && seg_len >= 4 {
                result.push(seg);
                start = end;
            } else if is_soft && seg_len >= MIN_CLAUSE_CHARS {
                result.push(seg);
                start = end;
            }
        }
    }
    let tail = text[start..].trim();
    if tail.chars().count() >= 4 { result.push(tail); }
    if result.is_empty() { result.push(text); }
    result
}

// ── DAG 構築 ────────────────────────────────────────────────────────
//
//  非対称有向重み行列 (DAG):
//
//   上三角 A[i,j] (i < j, 前向き辺 i→j):
//     = α_U × seq_w + (1-α_U) × jac   (意味寄り: α_U=0.40)
//
//   下三角 A[i,j] (i > j, 後向き参照 i←j):
//     = α_L × seq_w + (1-α_L) × jac   (系列寄り: α_L=0.80)
//
//   対角 A[i,i] = diag (=1.0)
//
//   seq_w = 1 - |i-j|/doc_len   (同文書内線形減衰)
//   異文書ペアはすべて 0.0
//
//  戻り値: (DAG行列 A,  出次数 out_deg,  入次数 in_deg)
//    out_deg[i] = Σ_{j>i} A[i,j]    (前向き影響力)
//    in_deg[i]  = Σ_{j<i} A[j,i]    (過去からの流入)
fn build_dag(
    sentences: &[(&str, usize)],
    sent_bits: &[DocBits],
    alpha_upper: f32, // 前向き辺の系列重み (推奨 0.40)
    alpha_lower: f32, // 後向き参照の系列重み (推奨 0.80)
    diag: f32,        // 自己重み (推奨 1.0)
) -> (Vec<Vec<f32>>, Vec<f32>, Vec<f32>) {
    let n = sentences.len();
    let mut a = vec![vec![0.0f32; n]; n];

    let mut doc_lens: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for &(_, di) in sentences { *doc_lens.entry(di).or_default() += 1; }

    // 対角
    for i in 0..n { a[i][i] = diag; }

    // 上三角 / 下三角 (同文書内のみ)
    for i in 0..n {
        for j in (i + 1)..n {
            let (_, di) = sentences[i];
            let (_, dj) = sentences[j];
            if di != dj { continue; }

            let doc_len = *doc_lens.get(&di).unwrap_or(&1) as f32;
            let dist    = (j - i) as f32;
            let seq_w   = 1.0 - (dist / doc_len).min(1.0);
            let jac_w   = jaccard_bits(&sent_bits[i], &sent_bits[j]);

            // 上三角: 前向き辺 i→j  (意味寄り)
            a[i][j] = alpha_upper * seq_w + (1.0 - alpha_upper) * jac_w;
            // 下三角: 後向き参照 j←i  (系列寄り)
            // A[j][i] = how much j "looks back" at i
            a[j][i] = alpha_lower * seq_w + (1.0 - alpha_lower) * jac_w;
        }
    }

    // 出次数: 上三角行和 (i が j>i に向ける前向き流量)
    let out_deg: Vec<f32> = (0..n).map(|i| {
        (i + 1..n).map(|j| a[i][j]).sum::<f32>()
    }).collect();

    // 入次数: 上三角列和 = A^T の行和 (i に流入する前向き流量)
    let in_deg: Vec<f32> = (0..n).map(|i| {
        (0..i).map(|j| a[j][i]).sum::<f32>()
    }).collect();

    (a, out_deg, in_deg)
}

// ── nonce mask ──────────────────────────────────────────────────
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

// ── 検索 (exp28/29 と同じ) ──────────────────────────────────────
fn retrieve<'a>(
    query: &str,
    texts: &[&'a str],
    doc_bits: &[DocBits],
    vocab: &Vocab,
    nonce_mask: &[u64],
    idf_lin: &[f32],
    max_docs: usize,
    cov_threshold: f32,
) -> Vec<(usize, &'a str, f32, u8, u32)> {
    let gq = gram_set(query);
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
        doc_bits.iter().map(|db| { let (sc, _, _) = long_query_score(&qb, db, &vocab.idf_sq, q_size); sc }).collect()
    } else { jaccards.clone() };

    let mut candidates: Vec<(usize, f32)> = (0..n)
        .filter(|&i| (scores[i] > 1e-9 || nonce_hits[i] > 0) && jaccards[i] >= adaptive_min)
        .map(|i| {
            let adj = if nonce_hits[i] > 0 { nonce_hits[i] as f32 * 10.0 + scores[i] } else { scores[i] };
            (i, adj)
        })
        .collect();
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
                let db = &doc_bits[*di];
                let gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32; let mut bits = remaining[w] & db.words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                (ci, gain)
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        if let Some((bi, gain)) = best {
            if gain < 1e-9 { break; }
            let (di, _) = candidates[bi];
            for w in 0..vocab.nw { remaining[w] &= !doc_bits[di].words[w]; }
            cum_idf += gain;
            used[bi] = true;
            let tier: u8 = if nonce_hits[di] > 0 { 1 } else { 2 };
            selected.push((di, texts[di], jaccards[di], tier, nonce_hits[di]));
            if cum_idf / q_total_idf.max(1e-9) >= cov_threshold { break; }
        } else { break; }
    }
    selected
}

// ── トーラス FFT 基底変換 ────────────────────────────────────────────
//
// 非対称 DAG の「境界効果」を除去するためにトーラス化:
//   線形 DAG: A[i,j] = f(j-i)  (0 ≤ i < j の有向辺のみ)
//             → 始端 out_deg=max, 末端 in_deg=max という境界非対称
//
//   トーラス化: 循環行列に変換
//     c[d] = 1.0                        if d == 0
//           = α_sym × (1 - d_circ/n)   otherwise
//     ただし d_circ = min(d, n-d)   (円環距離)
//
// 循環行列の固有基底 = DFT 行列 (境界無し固有基底):
//   λ_k = Σ_{d=0}^{n-1} c[d] × cos(2πkd/n)   (c が実対称 → 固有値は実数)
//
//   k=0  (DC)   : λ_0 = 1 + α_sym × Σ(1-d_circ/n) ≫ 1  (全体平均を反映)
//   k=1  (基本波): 長距離コヒーレンス — 文書中央付近を重視
//   k≥n/2(高周波): 局所変動 — 隣接文のみの相関
//
// スペクトル重み (per sentence):
//   w_fft[pos] = (1/n) × Σ_{k: λ_k>0} λ_k × cos²(2πk×pos/n)
//   → 同一文書内で平滑に変化、始端/末端の非対称なし
//
// 戻り値: (torus_adj  n×n対称循環行列,  spectral_weights  per sentence)
fn build_torus_fft(
    all_sentences: &[(&str, usize)],
    alpha_sym: f32,
) -> (Vec<Vec<f32>>, Vec<f32>) {
    use std::f32::consts::PI;
    let n = all_sentences.len();

    // 文書ごとに節リストを収集 (doc_idx → [sentence_idx ...])
    let mut doc_map: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (si, &(_, di)) in all_sentences.iter().enumerate() {
        doc_map.entry(di).or_default().push(si);
    }

    let mut torus_adj = vec![vec![0.0f32; n]; n];
    let mut spectral_w = vec![0.0f32; n];

    for (_di, group) in &doc_map {
        let m = group.len(); // この文書の節数
        if m == 0 { continue; }

        // 循環カーネルの第1行 c[d]
        let c: Vec<f32> = (0..m).map(|d| {
            if d == 0 { 1.0 }
            else {
                let d_circ = d.min(m - d) as f32;
                alpha_sym * (1.0 - d_circ / m as f32)
            }
        }).collect();

        // 実 DFT 固有値 λ_k = Σ_d c[d] × cos(2πkd/m)
        let lambdas: Vec<f32> = (0..m).map(|k| {
            c.iter().enumerate().map(|(d, &cd)| {
                cd * ((-2.0 * PI * k as f32 * d as f32) / m as f32).cos()
            }).sum::<f32>()
        }).collect();

        // 循環行列要素: torus_adj[group[i]][group[j]] = c[min(|i-j|, m-|i-j|)]
        for (li, &si) in group.iter().enumerate() {
            for (lj, &sj) in group.iter().enumerate() {
                let d_circ = ((li as isize - lj as isize).unsigned_abs()).min(
                    m - (li as isize - lj as isize).unsigned_abs()
                );
                torus_adj[si][sj] = c[d_circ];
            }
        }

        // スペクトル重み w_fft[pos] = (1/m) Σ_{k: λ_k>0} λ_k × cos²(2πk×pos/m)
        for (li, &si) in group.iter().enumerate() {
            let pos = li as f32;
            let w: f32 = lambdas.iter().enumerate().map(|(k, &lk)| {
                if lk <= 0.0 { return 0.0; }
                let cosval = (2.0 * PI * k as f32 * pos / m as f32).cos();
                lk * cosval * cosval / m as f32
            }).sum();
            spectral_w[si] = w;
        }
    }

    (torus_adj, spectral_w)
}

// 単一文書サイズ m の循環カーネル固有値 (可視化用)
fn torus_eigenvalues(m: usize, alpha_sym: f32) -> Vec<f32> {
    use std::f32::consts::PI;
    let c: Vec<f32> = (0..m).map(|d| {
        if d == 0 { 1.0 }
        else {
            let d_circ = d.min(m - d) as f32;
            alpha_sym * (1.0 - d_circ / m as f32)
        }
    }).collect();
    (0..m).map(|k| {
        c.iter().enumerate().map(|(d, &cd)| {
            cd * ((-2.0 * PI * k as f32 * d as f32) / m as f32).cos()
        }).sum::<f32>()
    }).collect()
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
     .replace('\r', "\\r").replace('\t', "\\t")
}

fn divider() { println!("{}", "━".repeat(72)); }

// ── コンプレッサー ───────────────────────────────────────────────
// Mode B: plain SVD (隣接なし)
// Mode C: 分岐重視 — branching(s) = 1 - max_j A[s,j]  既選択から遠い節を優先
// Mode D: 連続強調 — continuity(s) = Σⱼ A[s,j]        既選択に近い節を優先
// Mode E: 虚構挿入トークン主体
//   fiction_bits = Union(tokens of Jac≥0.03 sentences) - query_bits
//   composite = (fiction_idf_gain × 1.0 + query_idf_gain × 0.30) × (0.5 + 0.5 × pca_imp)
//             + γ_f × dag_continuity(si) × (1 + pca_imp)
//   終了: fiction_cov ≥ FIC_THR かつ query_cov ≥ cov_threshold
// Mode F: トーラス FFT 基底
//   循環行列 C_torus[i,j] = α_sym × (1 - circ_dist(i,j)/n)
//   固有値 λ_k = DFT(c) (実数, 境界無し)
//   SVD スケール: √(1 + w_fft[s])  (低周波スペクトル重み)
//   adj_score: continuity_torus(si) = Σⱼ C_torus[si][sj] (対称, 両端が接続)
//   composite = idf_gain × (0.5 + 0.5 × pca_imp)
//             + γ_t × continuity_torus(si) × (1 + pca_imp)
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode { Plain, Branching, Continuity, Fiction, Torus }

// 戻り値: (selected_indices, query_coverage, fiction_coverage, n_fiction_tokens)
fn compress_sentences(
    all_sentences: &[(&str, usize)],
    sent_bits: &[DocBits],
    qb: &DocBits,
    vocab: &Vocab,
    idf_lin: &[f32],
    cov_threshold: f32,
    mode: Mode,
) -> (Vec<usize>, f32, f32, usize) {
    let n_sents = all_sentences.len();
    if n_sents == 0 { return (vec![], 0.0, 0.0, 0); }

    // クエリ idf 合計
    let total_query_idf: f32 = (0..vocab.nw).map(|w| {
        let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w];
        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
    }).sum();

    // 各文のクエリ IDF 覆い (PCA importance 計算の参考用 — 将来拡張のため保持)
    let _sent_query_idf: Vec<f32> = sent_bits.iter().map(|sb| {
        (0..vocab.nw).map(|w| {
            let base = w * 64; let mut s = 0.0f32; let mut bits = qb.words[w] & sb.words[w];
            while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
        }).sum()
    }).collect();

    // ── 虚構挿入トークン (Mode E) ─────────────────────────────────
    // Jaccard(sentence, query) ≥ 0.03 の文の全トークン union からクエリ bits を引く
    // = LLM が「クエリ周辺で幻覚しやすい」候補トークン群
    const FICTION_JAC_THR: f32 = 0.03;
    const FICTION_W: f32 = 1.00;  // fiction gain 重み
    const QUERY_W_E:  f32 = 0.30;  // query gain 重み (secondary)
    const FIC_COV_THR: f32 = 0.60; // fiction coverage 終了閾値

    let fiction_bits: Vec<u64> = if mode == Mode::Fiction {
        let mut fb = vec![0u64; vocab.nw];
        for si in 0..n_sents {
            if jaccard_bits(&sent_bits[si], qb) >= FICTION_JAC_THR {
                for w in 0..vocab.nw { fb[w] |= sent_bits[si].words[w]; }
            }
        }
        for w in 0..vocab.nw { fb[w] &= !qb.words[w]; }
        fb
    } else {
        vec![0u64; vocab.nw]
    };

    let total_fiction_idf: f32 = if mode == Mode::Fiction {
        (0..vocab.nw).map(|w| {
            let base = w * 64; let mut s = 0.0f32; let mut bits = fiction_bits[w];
            while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
        }).sum()
    } else { 0.0 };

    let n_fiction_tokens = if mode == Mode::Fiction {
        fiction_bits.iter().map(|&w| w.count_ones() as usize).sum::<usize>()
    } else { 0 };

    // active gram: Mode E は fiction + query tokens を SVD に含める
    let active_grams: Vec<usize> = (0..vocab.terms.len())
        .filter(|&gi| {
            let w = gi / 64; let b = gi % 64;
            let in_q = w < qb.words.len() && (qb.words[w] >> b) & 1 == 1;
            let in_f = mode == Mode::Fiction
                && w < fiction_bits.len() && (fiction_bits[w] >> (gi % 64)) & 1 == 1;
            in_q || in_f
        })
        .collect();
    let n_active = active_grams.len();
    if n_active == 0 { return (vec![], 0.0, 0.0, 0); }

    // ── 隣接構造の構築 ──────────────────────────────────────────
    // DAG:   非対称  α_U=0.40/α_L=0.80 (B/C/D/E 共用)
    // Torus: 対称循環 α_sym=0.60       (F 専用)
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

    // ── IDF 重み付き gram×文 行列 ────────────────────────────────
    // Continuity / Fiction: DAG 出次数スケール  √(1 + out_deg)
    // Torus:                FFT スペクトル重み  √(1 + w_fft)
    let mut mat = vec![0.0f32; n_active * n_sents];
    for (ri, &gi) in active_grams.iter().enumerate() {
        let w = gi / 64; let b = gi % 64;
        let idf_val = idf_lin[gi];
        for si in 0..n_sents {
            if w < sent_bits[si].words.len() && (sent_bits[si].words[w] >> b) & 1 == 1 {
                let deg_weight = match mode {
                    Mode::Continuity | Mode::Fiction => (1.0 + out_deg[si]).sqrt(),
                    Mode::Torus  => (1.0 + torus_w[si]).sqrt(),
                    _ => 1.0,
                };
                mat[ri * n_sents + si] = idf_val * deg_weight;
            }
        }
    }

    // ── SVD ──────────────────────────────────────────────────────
    let rank = n_sents.min(n_active).min(6);
    let svd = svd_power(&mat, n_active, n_sents, rank, 120);

    // ── PCA importance ──────────────────────────────────────────
    let mut pca_imp: Vec<f32> = vec![0.0; n_sents];
    for k in 0..svd.sigma.len() {
        for si in 0..n_sents { pca_imp[si] += svd.sigma[k] * svd.v[k][si].abs(); }
    }
    let max_imp = pca_imp.iter().cloned().fold(0.0f32, f32::max);
    if max_imp > 0.0 { for v in pca_imp.iter_mut() { *v /= max_imp; } }

    // ── greedy 選択 ──────────────────────────────────────────────
    //
    // Mode B (plain):
    //   composite = idf_gain × (0.5 + 0.5 × pca_imp)
    //
    // Mode C (branching):  DAG 方向付き孤立度
    //   branching(si) = 1 - max_{sj∈sel} dag[si,sj]
    //   dag[si,sj] は si 視点の接続重み (上三角=意味寄り/下三角=系列寄り)
    //
    // Mode D (continuity):  DAG 双方向流入合計
    //   continuity(si) = Σ_{sj∈sel} (dag[si,sj] + dag[sj,si])
    //   = si→sj の前向き寄与 + sj→si の後向き寄与
    let gamma_branch  = if mode == Mode::Branching  { 0.18f32 } else { 0.0f32 };
    let gamma_cont    = if mode == Mode::Continuity { 0.15f32 } else { 0.0f32 };
    let gamma_fiction = if mode == Mode::Fiction    { 0.12f32 } else { 0.0f32 };
    let gamma_torus   = if mode == Mode::Torus      { 0.15f32 } else { 0.0f32 };

    let mut remaining_q = qb.words.clone();
    let mut remaining_f = fiction_bits.clone();
    let mut selected: Vec<usize> = Vec::new();
    let mut cum_q_idf = 0.0f32;
    let mut cum_f_idf = 0.0f32;

    loop {
        // 隣接スコア (DAG 方向付き / Torus 円環対称)
        let adj_score: Vec<f32> = (0..n_sents).map(|si| {
            match mode {
                Mode::Plain => 0.0,
                Mode::Branching => {
                    let best = selected.iter()
                        .map(|&sj| dag[si][sj])
                        .fold(0.0f32, f32::max);
                    1.0 - best  // 孤立 → 高スコア
                }
                Mode::Continuity | Mode::Fiction => {
                    // DAG 双方向流入合計
                    selected.iter()
                        .map(|&sj| dag[si][sj] + dag[sj][si])
                        .sum::<f32>()
                }
                Mode::Torus => {
                    // トーラス対称循環隣接: C_torus[si][sj] (circ_dist ベース)
                    selected.iter()
                        .map(|&sj| torus_adj[si][sj])
                        .sum::<f32>()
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

        // 未選択候補をスコアで並べる
        let mut cand_scores: Vec<(usize, f32)> = (0..n_sents)
            .filter(|si| !selected.contains(si))
            .map(|si| {
                let q_gain: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining_q[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                let f_gain: f32 = if mode == Mode::Fiction {
                    (0..vocab.nw).map(|w| {
                        let base = w * 64; let mut s = 0.0f32;
                        let mut bits = remaining_f[w] & sent_bits[si].words[w];
                        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                    }).sum()
                } else { 0.0 };
                let idf_drive = if mode == Mode::Fiction {
                    f_gain * FICTION_W + q_gain * QUERY_W_E
                } else { q_gain };
                let composite = idf_drive * (0.5 + 0.5 * pca_imp[si])
                    + gamma * adj_score[si] * (1.0 + pca_imp[si]);
                (si, composite)
            })
            .collect();
        cand_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        let best = cand_scores.first().copied();
        match best {
            None => break,
            Some((si, score)) if score < 1e-9 => { let _ = si; break; }
            Some((si, _)) => {
                let gain_q: f32 = (0..vocab.nw).map(|w| {
                    let base = w * 64; let mut s = 0.0f32;
                    let mut bits = remaining_q[w] & sent_bits[si].words[w];
                    while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                }).sum();
                let gain_f: f32 = if mode == Mode::Fiction {
                    (0..vocab.nw).map(|w| {
                        let base = w * 64; let mut s = 0.0f32;
                        let mut bits = remaining_f[w] & sent_bits[si].words[w];
                        while bits != 0 { s += idf_lin[base + bits.trailing_zeros() as usize]; bits &= bits - 1; } s
                    }).sum()
                } else { 0.0 };
                for w in 0..vocab.nw { remaining_q[w] &= !sent_bits[si].words[w]; }
                if mode == Mode::Fiction {
                    for w in 0..vocab.nw { remaining_f[w] &= !sent_bits[si].words[w]; }
                    cum_f_idf += gain_f;
                }
                cum_q_idf += gain_q;
                selected.push(si);
                let q_done = cum_q_idf / total_query_idf.max(1e-9) >= cov_threshold;
                // fiction tokens が存在しない場合は f_done=true (B と同等の終了)
                let f_done = mode != Mode::Fiction
                    || total_fiction_idf < 1e-9
                    || cum_f_idf / total_fiction_idf >= FIC_COV_THR;
                if q_done && f_done { break; }
            }
        }
    }
    selected.sort();
    let info_preserved = cum_q_idf / total_query_idf.max(1e-9);
    let fiction_cov = if total_fiction_idf > 1e-9 {
        cum_f_idf / total_fiction_idf
    } else { 0.0 };
    // n_fiction_tokens はクエリ毎の診断ログ用に返す
    (selected, info_preserved, fiction_cov, n_fiction_tokens)
}

// ── セグメント連続性評価 ─────────────────────────────────────────
// 選択された文集合において、同一文書内の連続セグメント数を計算
fn count_contiguous_segments(selected: &[usize], all_sentences: &[(&str, usize)]) -> usize {
    if selected.is_empty() { return 0; }
    let mut segments = 1;
    for w in selected.windows(2) {
        let (_, di) = all_sentences[w[0]];
        let (_, dj) = all_sentences[w[1]];
        // 同文書 & 連続でなければ新セグメント
        if di != dj || w[1] != w[0] + 1 { segments += 1; }
    }
    segments
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();
    let nonce_mask = build_nonce_mask(&gram_lists, &vocab);

    println!("=== 実験No.30: 隣接行列重み付き SVD コンテキスト圧縮 ===");
    println!("コーパス: {}文  語彙: {}  nw: {}\n", n, vocab.terms.len(), vocab.nw);

    let test_cases: &[(&str, &str, usize, f32)] = &[
        (
            "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
            "芥川龍之介の文学論・読書論", 4, 0.90,
        ),
        (
            "失恋 孤独 後悔 別れ",
            "芥川龍之介の感情・心情描写", 5, 0.80,
        ),
        (
            "子供の時の愛読書は西遊記が第一であった。比喩談としてこれほどの傑作は西洋には一つもないと思ふ",
            "芥川龍之介の文学論", 3, 0.95,
        ),
        (
            "金花は仕方なく後悔しながら頭を振つた",
            "芥川龍之介の心情描写", 4, 0.80,
        ),
    ];

    std::fs::create_dir_all(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../experiment-30/contexts")
    ).ok();

    let mut stat_b = CompStat::default();
    let mut stat_c = CompStat::default();
    let mut stat_d = CompStat::default();
    let mut stat_e = CompStat::default();
    let mut stat_f = CompStat::default();

    for (qi, (query, domain, max_docs, cov_thr)) in test_cases.iter().enumerate() {
        divider();
        println!("【クエリ {}】{}", qi + 1, query);

        let retrieved = retrieve(
            query, &texts, &doc_bits, &vocab, &nonce_mask, &idf_lin,
            *max_docs, *cov_thr,
        );
        if retrieved.is_empty() { println!("  (ヒットなし)\n"); continue; }

        let mut all_sentences: Vec<(&str, usize)> = Vec::new();
        for (ri, (_, text, _, _, _)) in retrieved.iter().enumerate() {
            for s in split_sentences(text) { all_sentences.push((s, ri)); }
        }
        let n_sents = all_sentences.len();

        let sent_bits: Vec<DocBits> = all_sentences.iter()
            .map(|(s, _)| vocab.to_docbits(&gram_set(s)))
            .collect();
        let qb = vocab.to_docbits(&gram_set(query));

        let original_chars: usize = retrieved.iter().map(|(_, t, _, _, _)| t.chars().count()).sum();

        // ── DAG 行列を表示 ──────────────────────────────────────
        // 上三角: α_U=0.40 前向き (意味寄り)
        // 下三角: α_L=0.80 後向き (系列寄り)
        // 対角:   1.0
        let (dag_vis, out_vis, in_vis) = build_dag(&all_sentences, &sent_bits, 0.40, 0.80, 1.0);
        println!("\n  ── DAG A[i,j]  (上△=前向き α=0.40 / 下△=後向き α=0.80 / 対角=1.0) ──");
        print!("        ");
        for si in 0..n_sents { print!(" s{:<5}", si + 1); }
        println!("  out   in");
        for si in 0..n_sents {
            print!("    s{}: ", si + 1);
            for sj in 0..n_sents {
                print!(" {:.2} ", dag_vis[si][sj]);
            }
            let (text, doc_idx) = all_sentences[si];
            println!(" {:.2}  {:.2}  [doc{}] 「{}」",
                out_vis[si], in_vis[si], doc_idx + 1, shorten(text, 20));
        }
        println!();

        // ── トーラス FFT 可視化 ────────────────────────────────────
        // 文書ごとに固有値スペクトルとスペクトル重みを表示
        {
            let (_t_adj_vis, t_w_vis) = build_torus_fft(&all_sentences, 0.60);
            // 文書グループ収集
            let mut doc_groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
            for (si, &(_, di)) in all_sentences.iter().enumerate() {
                doc_groups.entry(di).or_default().push(si);
            }
            println!("  ── トーラス FFT (α_sym=0.60, 境界無し循環隣接) ──");
            for (di, group) in &doc_groups {
                let m = group.len();
                let lambdas = torus_eigenvalues(m, 0.60);
                let lambda_str: Vec<String> = lambdas.iter().map(|l| format!("{:.2}", l)).collect();
                println!("    doc{}: n={} 固有値 λ=[{}]", di + 1, m, lambda_str.join(", "));
                for (li, &si) in group.iter().enumerate() {
                    println!("      s{} pos={} w_fft={:.3}  [{doc}] 「{}」",
                        si + 1, li, t_w_vis[si],
                        shorten(all_sentences[si].0, 24),
                        doc = di + 1);
                }
            }
            println!("    ※ DAG: 始端 out_deg=max/末端 in_deg=max (境界非対称)");
            println!("    ※ Torus: circ_dist で両端が接続 → 始端/末端が対称");
            println!();
        }

        // ── 5モード実行 ─────────────────────────────────────────
        let (sel_b, info_b, _, _) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Plain,
        );
        let (sel_c, info_c, _, _) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Branching,
        );
        let (sel_d, info_d, _, _) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Continuity,
        );
        let (sel_e, info_e, fic_cov_e, n_fic_e) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Fiction,
        );
        let (sel_f, info_f, _, _) = compress_sentences(
            &all_sentences, &sent_bits, &qb, &vocab, &idf_lin, *cov_thr, Mode::Torus,
        );

        let chars_b = sel_b.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();
        let chars_c = sel_c.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();
        let chars_d = sel_d.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();
        let chars_e = sel_e.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();
        let chars_f = sel_f.iter().map(|&si| all_sentences[si].0.chars().count()).sum::<usize>();
        let segs_b = count_contiguous_segments(&sel_b, &all_sentences);
        let segs_c = count_contiguous_segments(&sel_c, &all_sentences);
        let segs_d = count_contiguous_segments(&sel_d, &all_sentences);
        let segs_e = count_contiguous_segments(&sel_e, &all_sentences);
        let segs_f = count_contiguous_segments(&sel_f, &all_sentences);
        let cont_b = 1.0 - segs_b as f32 / sel_b.len().max(1) as f32;
        let cont_c = 1.0 - segs_c as f32 / sel_c.len().max(1) as f32;
        let cont_d = 1.0 - segs_d as f32 / sel_d.len().max(1) as f32;
        let cont_e = 1.0 - segs_e as f32 / sel_e.len().max(1) as f32;
        let cont_f = 1.0 - segs_f as f32 / sel_f.len().max(1) as f32;

        // 表 (Mode F 追加)
        println!("  ── 圧縮比較 ──");
        println!("    {:28}  {:>6}  {:>6}  {:>6}  {:>6}  {:>8}  {:>9}",
            "Mode", "文字数", "圧縮率", "情保率", "断片", "連続度", "虚構Cov");
        println!("    {:─<28}  {:─>6}  {:─>6}  {:─>6}  {:─>6}  {:─>8}  {:─>9}", "", "", "", "", "", "", "");
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8}  {:>9}",
            "A: 非圧縮", original_chars, 100.0, 100.0, retrieved.len(), "─", "─");
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}  {:>9}",
            "B: SVD plain",
            chars_b, chars_b as f32 / original_chars.max(1) as f32 * 100.0,
            info_b * 100.0, segs_b, cont_b, "─");
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}  {:>9}",
            "C: 分岐重視",
            chars_c, chars_c as f32 / original_chars.max(1) as f32 * 100.0,
            info_c * 100.0, segs_c, cont_c, "─");
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}  {:>9}",
            "D: 連続強調(分岐無視)",
            chars_d, chars_d as f32 / original_chars.max(1) as f32 * 100.0,
            info_d * 100.0, segs_d, cont_d, "─");
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}  {:>8.1}%",
            "E: 虚構挿入主体",
            chars_e, chars_e as f32 / original_chars.max(1) as f32 * 100.0,
            info_e * 100.0, segs_e, cont_e, fic_cov_e * 100.0);
        println!("    ↳ fiction tokens: {}", n_fic_e);
        println!("    {:28}  {:>6}  {:>5.1}%  {:>5.1}%  {:>6}  {:>8.3}  {:>9}",
            "F: トーラスFFT基底",
            chars_f, chars_f as f32 / original_chars.max(1) as f32 * 100.0,
            info_f * 100.0, segs_f, cont_f, "─");
        println!();

        // 選択文
        let print_sel = |label: &str, sel: &[usize]| {
            println!("  ── {} ──", label);
            for &si in sel {
                let (sent, doc_idx) = all_sentences[si];
                println!("    [doc{}/s{}] 「{}」", doc_idx + 1, si + 1, sent);
            }
            println!();
        };
        print_sel("Mode B 選択文", &sel_b);
        print_sel("Mode C 選択文 (分岐重視)", &sel_c);
        print_sel("Mode D 選択文 (連続強調)", &sel_d);
        print_sel("Mode E 選択文 (虚構挿入主体)", &sel_e);
        print_sel("Mode F 選択文 (トーラスFFT)", &sel_f);

        // B→F 差分
        let new_e: Vec<usize>  = sel_e.iter().filter(|si| !sel_b.contains(si)).copied().collect();
        let lost_e: Vec<usize> = sel_b.iter().filter(|si| !sel_e.contains(si)).copied().collect();
        if !new_e.is_empty() || !lost_e.is_empty() {
            println!("  ── B→E 差分 (虚構挿入で増減) ──");
            for &si in &lost_e { println!("    [-E] 「{}」", all_sentences[si].0); }
            for &si in &new_e  { println!("    [+E] 「{}」", all_sentences[si].0); }
            println!();
        }
        let new_f: Vec<usize>  = sel_f.iter().filter(|si| !sel_b.contains(si)).copied().collect();
        let lost_f: Vec<usize> = sel_b.iter().filter(|si| !sel_f.contains(si)).copied().collect();
        if !new_f.is_empty() || !lost_f.is_empty() {
            println!("  ── B→F 差分 (トーラスFFTで増減) ──");
            for &si in &lost_f { println!("    [-F] 「{}」", all_sentences[si].0); }
            for &si in &new_f  { println!("    [+F] 「{}」", all_sentences[si].0); }
            println!();
        }

        // JSON
        let make_passages = |sel: &[usize]| -> String {
            sel.iter().map(|&si| {
                let (sent, doc_idx) = all_sentences[si];
                format!("[{}] {}", doc_idx + 1, sent)
            }).collect::<Vec<_>>().join("\n")
        };
        let system_msg = format!(
            "あなたは{}に詳しいアシスタントです。\nルール:\n\
            1. 参照文書の記述のみに基づくこと。表現をそのまま引用すること。\n\
            2. 独自の解釈・推測を加えないこと。\n\
            3. クエリの語句が見つからない場合「○○は文書に記載なし」と明記すること。\n\
            4. 回答は簡潔に。", domain);
        let ref_full: String = (1..=retrieved.len()).map(|i| format!("[{}]", i)).collect::<Vec<_>>().join("");
        let instruction = format!("上記{}を根拠として回答してください。使用した文書番号を末尾に記載してください。", ref_full);
        let json = serde_json_mini(&[
            ("query",          &escape_json(query)),
            ("domain",         &escape_json(domain)),
            ("original_chars", &original_chars.to_string()),
            ("chars_b",        &chars_b.to_string()),
            ("chars_c",        &chars_c.to_string()),
            ("chars_d",        &chars_d.to_string()),
            ("chars_e",        &chars_e.to_string()),
            ("chars_f",        &chars_f.to_string()),
            ("info_b",         &format!("{:.3}", info_b)),
            ("info_c",         &format!("{:.3}", info_c)),
            ("info_d",         &format!("{:.3}", info_d)),
            ("info_e",         &format!("{:.3}", info_e)),
            ("info_f",         &format!("{:.3}", info_f)),
            ("fic_cov_e",      &format!("{:.3}", fic_cov_e)),
            ("n_fic_e",        &n_fic_e.to_string()),
            ("cont_b",         &format!("{:.3}", cont_b)),
            ("cont_c",         &format!("{:.3}", cont_c)),
            ("cont_d",         &format!("{:.3}", cont_d)),
            ("cont_e",         &format!("{:.3}", cont_e)),
            ("cont_f",         &format!("{:.3}", cont_f)),
            ("system",         &escape_json(&system_msg)),
            ("passages_full",  &escape_json(&make_passages(&(0..n_sents).collect::<Vec<_>>()))),
            ("passages_b",     &escape_json(&make_passages(&sel_b))),
            ("passages_c",     &escape_json(&make_passages(&sel_c))),
            ("passages_d",     &escape_json(&make_passages(&sel_d))),
            ("passages_e",     &escape_json(&make_passages(&sel_e))),
            ("passages_f",     &escape_json(&make_passages(&sel_f))),
            ("instruction",    &escape_json(&instruction)),
        ]);
        let path = format!("{}/../../experiment-30/contexts/context_{}.json", env!("CARGO_MANIFEST_DIR"), qi + 1);
        std::fs::write(&path, &json).expect("JSON write failed");
        eprintln!("  wrote {}", path);

        stat_b.push(chars_b as f32 / original_chars.max(1) as f32, info_b, segs_b as f32 / sel_b.len().max(1) as f32);
        stat_c.push(chars_c as f32 / original_chars.max(1) as f32, info_c, segs_c as f32 / sel_c.len().max(1) as f32);
        stat_d.push(chars_d as f32 / original_chars.max(1) as f32, info_d, segs_d as f32 / sel_d.len().max(1) as f32);
        stat_e.push(chars_e as f32 / original_chars.max(1) as f32, info_e, segs_e as f32 / sel_e.len().max(1) as f32);
        stat_f.push(chars_f as f32 / original_chars.max(1) as f32, info_f, segs_f as f32 / sel_f.len().max(1) as f32);
    }

    divider();
    println!("【総合統計 (4クエリ平均)】\n");
    println!("  {:28}  {:>8}  {:>8}  {:>8}", "", "圧縮率", "情報保持", "連続度");
    println!("  {:─<28}  {:─>8}  {:─>8}  {:─>8}", "", "", "", "");
    println!("  {:28}  {:>7.1}%  {:>7.1}%  {:>8}", "B: SVD plain",
        stat_b.avg_ratio() * 100.0, stat_b.avg_info() * 100.0, "─");
    println!("  {:28}  {:>7.1}%  {:>7.1}%  {:>7.3}", "C: 分岐重視",
        stat_c.avg_ratio() * 100.0, stat_c.avg_info() * 100.0, 1.0 - stat_c.avg_frag());
    println!("  {:28}  {:>7.1}%  {:>7.1}%  {:>7.3}", "D: 連続強調(分岐無視)",
        stat_d.avg_ratio() * 100.0, stat_d.avg_info() * 100.0, 1.0 - stat_d.avg_frag());
    println!("  {:28}  {:>7.1}%  {:>7.1}%  {:>7.3}", "E: 虚構挿入主体",
        stat_e.avg_ratio() * 100.0, stat_e.avg_info() * 100.0, 1.0 - stat_e.avg_frag());
    println!("  {:28}  {:>7.1}%  {:>7.1}%  {:>7.3}", "F: トーラスFFT基底",
        stat_f.avg_ratio() * 100.0, stat_f.avg_info() * 100.0, 1.0 - stat_f.avg_frag());
    println!();
    println!("  ── 連続度の解釈 ──");
    println!("    1.0 = 全文が1つの連続セグメント / 0.0 = 全文が孤立断片");
    println!();
    println!("  ── Mode F トーラス FFT 基底変換 ──");
    println!("    DAG (線形): 始端 out_deg=max, 末端 in_deg=max → 境界非対称");
    println!("    Torus (循環): circ_dist = min(|i-j|, n-|i-j|) → 両端を接続");
    println!("    固有基底: λ_k = DFT(c)[k]  (k=0: DC, k=1: 基本波, k=n/2: ナイキスト)");
    println!("    w_fft[s] = (1/n) Σ_k max(λ_k,0) cos²(2πk·pos/n)  (位置依存スペクトル重み)");
}

// ── 統計ヘルパー ─────────────────────────────────────────────────
#[derive(Default)]
struct CompStat { sum_ratio: f32, sum_info: f32, sum_frag: f32, n: usize }
impl CompStat {
    fn push(&mut self, ratio: f32, info: f32, frag: f32) {
        self.sum_ratio += ratio; self.sum_info += info;
        self.sum_frag += frag; self.n += 1;
    }
    fn avg_ratio(&self) -> f32 { if self.n == 0 { 0.0 } else { self.sum_ratio / self.n as f32 } }
    fn avg_info(&self)  -> f32 { if self.n == 0 { 0.0 } else { self.sum_info  / self.n as f32 } }
    fn avg_frag(&self)  -> f32 { if self.n == 0 { 0.0 } else { self.sum_frag  / self.n as f32 } }
}

// ── 最小 JSON 生成 ───────────────────────────────────────────────
fn serde_json_mini(fields: &[(&str, &str)]) -> String {
    let inner = fields.iter()
        .map(|(k, v)| {
            if v.chars().next().map(|c| c.is_ascii_digit() || c == '-').unwrap_or(false)
                && v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-')
            {
                format!("\"{}\":{}", k, v)
            } else {
                format!("\"{}\":\"{}\"", k, v)
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{}}}", inner)
}
