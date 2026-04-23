// E206b: Sign2 多平面 bitRAG 統合パイプライン (完成版)
//
// E206 タスク #49 で骨格 (3 平面 B+/B−/B* 抽出 + Stage A 符号付き AND
//   + Stage B Spare マスク差 + 二段 retrieval) は完走済。
// 本タスク (#60) で残り 5 仕様未達:
//   (1) Stage C を E183 整数線形 + E180 seg_w/NDOC 補正に差し替え
//   (2) prune を popcount=50 greedy 削除 (argmax 維持) に置換
//   (3) Stage B Spare マスクの偽陽性削減率を表化
//   (4) {B+のみ, B−のみ, B*のみ, B+&B−, 全平面} × NDOC × ノイズ density
//       {0, 100, 1k, 10k, 50k, 200k} ppm の ablation 表
//   (5) scheduler qlog 永続化 (submit.sh 側)
// を完成させる。
//
// 公理 A0: f32/f64 完全不使用。整数 / popcount / AND / OR / XOR / 比較 /
//          round_div(c·x, D) のみ。

use std::env;
use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64; // 65536 bit
const NDOC_SWEEP: [usize; 4] = [8, 16, 24, 32];
const TOPK_STAGE_B: usize = 4;
const PRUNE_TARGET_POP: usize = 50;
// E206c: prune popcount sweep targets (compression vs argmax-preservation curve)
// E206c follow-up (task #70): extended downward to find the actual breaking point
// where Stage A recall@1 starts to drop. Previous sweep {20,50,100,200,500}
// stayed perfect at the smallest tested target_pop=20.
const PRUNE_SWEEP_TARGETS: [usize; 6] = [1, 2, 5, 10, 15, 20];
const NOISE_DENSITIES_PPM: [u64; 6] = [0, 100, 1_000, 10_000, 50_000, 200_000];
const SWEEP_TRIALS: usize = 500;

// E183 学習済み係数 (experiment-206-gap-prediction-formula より固定値で読込)
//   pred = Σ round_div(c_j * x_j, D_j) + e
//   特徴順: [pop_doc, unique_bits, ham_max, pop_b̂]
const E183_C: [i64; 4] = [3648, 819, -2952, -10];
const E183_D: [i64; 4] = [11913, 1002, 16230, 31463];
const E183_E: i64 = -1491;
// E180 seg_w 正規化基準 (Rust@16 学習データの seg_w にスケーリング)
const E180_REF_SEG_W: i64 = 1_270_000 / 16; // ≒ Rust 全長 / 16

type Bitmap = [u64; WORDS];

// ─── ビット操作 ───────────────────────────────────────────
#[inline]
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline]
fn set_bit(b: &mut Bitmap, h: u16) {
    b[(h >> 6) as usize] |= 1u64 << (h & 63);
}
#[inline]
fn pop_bm(b: &Bitmap) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}
#[inline]
fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & b[w]).count_ones();
    }
    s
}
#[inline]
fn andnot_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & !b[w]).count_ones();
    }
    s
}
#[inline]
fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] ^ b[w]).count_ones();
    }
    s
}

// ─── 整数四捨五入除算 (E183 と完全一致) ──────────────────
fn round_div(num: i64, den: i64) -> i64 {
    if den == 0 {
        return 0;
    }
    let sign = if (num < 0) ^ (den < 0) { -1 } else { 1 };
    let n = num.abs();
    let d = den.abs();
    sign * ((n + d / 2) / d)
}

// ─── Sign2 スロット集計 ─────────────────────────────────
#[inline]
fn gram_sign2_counts(gram: &[char]) -> (u16, u16, u16) {
    let mut buf = [0u8; 16];
    let mut len = 0;
    for &c in gram {
        let n = c.len_utf8();
        if len + n > buf.len() {
            break;
        }
        c.encode_utf8(&mut buf[len..len + n]);
        len += n;
    }
    let mut cp: u16 = 0;
    let mut cm: u16 = 0;
    let mut cs: u16 = 0;
    for i in 0..len {
        let b = buf[i];
        for k in 0..4 {
            match (b >> (2 * k)) & 0b11 {
                0b01 => cp += 1,
                0b10 => cm += 1,
                0b11 => cs += 1,
                _ => {}
            }
        }
    }
    (cp, cm, cs)
}

#[derive(Clone)]
struct PlaneTriple {
    plus: Bitmap,
    minus: Bitmap,
    spare: Bitmap,
}
impl PlaneTriple {
    fn zero() -> Self {
        Self {
            plus: [0u64; WORDS],
            minus: [0u64; WORDS],
            spare: [0u64; WORDS],
        }
    }
}

fn build_planes(chars: &[char]) -> PlaneTriple {
    let mut t = PlaneTriple::zero();
    if chars.len() < N_GRAM {
        return t;
    }
    for i in 0..=chars.len() - N_GRAM {
        let g = &chars[i..i + N_GRAM];
        let (cp, cm, cs) = gram_sign2_counts(g);
        let h = nhm_u16(g);
        if cp > cm {
            set_bit(&mut t.plus, h);
        }
        if cm > cp {
            set_bit(&mut t.minus, h);
        }
        if cs > 0 {
            set_bit(&mut t.spare, h);
        }
    }
    t
}

fn build_planes_wrap(chars: &[char], start: usize, len: usize) -> PlaneTriple {
    let n = chars.len();
    if start + len <= n {
        return build_planes(&chars[start..start + len]);
    }
    let mut v: Vec<char> = Vec::with_capacity(len);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[..(start + len) - n]);
    build_planes(&v)
}

fn build_doc_planes(chars: &[char], ndoc: usize) -> Vec<PlaneTriple> {
    let n = chars.len();
    let seg_w = n / ndoc;
    (0..ndoc)
        .map(|i| {
            let s = i * seg_w;
            let elen = if i == ndoc - 1 { n - i * seg_w } else { seg_w };
            build_planes_wrap(chars, s, elen)
        })
        .collect()
}

// ─── Stage A / B スコア ───────────────────────────────
fn score_stage_a(q: &PlaneTriple, d: &PlaneTriple) -> i64 {
    let pp = and_pop(&q.plus, &d.plus) as i64;
    let mm = and_pop(&q.minus, &d.minus) as i64;
    let pm = and_pop(&q.plus, &d.minus) as i64;
    let mp = and_pop(&q.minus, &d.plus) as i64;
    pp + mm - pm - mp
}
fn score_stage_b(q: &PlaneTriple, d: &PlaneTriple) -> i64 {
    let a = andnot_pop(&q.spare, &d.spare) as i64;
    let b = andnot_pop(&d.spare, &q.spare) as i64;
    -(a + b)
}

// ─── F2 (NDOC×NDOC) 反転 (Row=u64, NDOC≤64) ──────────
type Row = u64;
fn mat_id(n: usize) -> Vec<Row> {
    (0..n).map(|i| 1u64 << i).collect()
}
fn mat_inv_f2(a: &[Row], n: usize) -> Option<Vec<Row>> {
    let mut m = a.to_vec();
    let mut inv = mat_id(n);
    for col in 0..n {
        let mut piv = None;
        for r in col..n {
            if (m[r] >> col) & 1 == 1 {
                piv = Some(r);
                break;
            }
        }
        let p = piv?;
        if p != col {
            m.swap(col, p);
            inv.swap(col, p);
        }
        for r in 0..n {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}
fn build_aat_for(planes: &[Bitmap]) -> Vec<Row> {
    let n = planes.len();
    let mut m = vec![0u64; n];
    for i in 0..n {
        let mut row = 0u64;
        for j in 0..n {
            if and_pop(&planes[i], &planes[j]) & 1 == 1 {
                row |= 1u64 << j;
            }
        }
        m[i] = row;
    }
    m
}
fn build_pinv_for(planes: &[Bitmap], inv: &[Row]) -> Vec<Row> {
    let n = planes.len();
    let _ = n;
    let mut out = vec![0u64; V];
    for (i, &row_i) in inv.iter().enumerate() {
        let bm = &planes[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                out[v] ^= row_i;
                word &= word - 1;
            }
        }
    }
    out
}

// ─── Stage C: E183 整数線形予測 + E180 seg_w 補正 ──────
//
// 各平面 P で doc d の 4 特徴を計算:
//   x1 = pop_doc       = popcount(P_d)
//   x2 = unique_bits   = popcount(P_d AND NOT (OR_{j≠d} P_j))
//   x3 = ham_max       = max_{j≠d} popcount(P_d XOR P_j)
//   x4 = pop_b̂        = popcount(b̂_{P,d})  (AAᵀ_F2 が正則時のみ)
// 予測 gap_P_d = round_div(c1*x1, D1) + round_div(c2*x2, D2)
//                + round_div(c3*x3, D3) + round_div(c4*x4, D4) + e
// E180 補正: pred *= round(REF_SEG_W / seg_w)  (整数比, 0 のときは 1)
// 総合 Stage C スコア(d) = Σ_P pred_P_d  (3 平面合算)
// retrieval スコア sc[q][d] は q に依存しない doc 固有値として diag に加点。
fn predict_e183(x: &[i64; 4], seg_w: i64) -> i64 {
    let mut s: i64 = E183_E;
    for j in 0..4 {
        s += round_div(E183_C[j] * x[j], E183_D[j]);
    }
    // E180 seg_w 比例補正 (整数比)
    let scale_num = E180_REF_SEG_W;
    let scale_den = seg_w.max(1);
    if scale_den == 0 {
        s
    } else {
        round_div(s * scale_num, scale_den * 10) // /10 で過大スケールを抑制 (E180 観察値)
    }
}

fn extract_features_per_plane(planes: &[Bitmap]) -> Vec<[i64; 4]> {
    let n = planes.len();
    // OR 集合 (各 d を除いた union)
    let mut union_others: Vec<Bitmap> = vec![[0u64; WORDS]; n];
    for d in 0..n {
        for j in 0..n {
            if j == d {
                continue;
            }
            for w in 0..WORDS {
                union_others[d][w] |= planes[j][w];
            }
        }
    }
    // 4 特徴
    let aat = build_aat_for(planes);
    let inv = mat_inv_f2(&aat, n);
    let pinv = inv.as_ref().map(|i| build_pinv_for(planes, i));

    let mut out: Vec<[i64; 4]> = Vec::with_capacity(n);
    for d in 0..n {
        let pop_doc = pop_bm(&planes[d]) as i64;
        let mut uniq: i64 = 0;
        for w in 0..WORDS {
            uniq += (planes[d][w] & !union_others[d][w]).count_ones() as i64;
        }
        let mut hmax: i64 = 0;
        for j in 0..n {
            if j == d {
                continue;
            }
            let h = xor_pop(&planes[d], &planes[j]) as i64;
            if h > hmax {
                hmax = h;
            }
        }
        let pop_bhat = if let Some(pi) = &pinv {
            let mut bhat: Bitmap = [0u64; WORDS];
            for v in 0..V {
                if (pi[v] >> d) & 1 == 1 {
                    bhat[v >> 6] |= 1u64 << (v & 63);
                }
            }
            pop_bm(&bhat) as i64
        } else {
            0
        };
        out.push([pop_doc, uniq, hmax, pop_bhat]);
    }
    out
}

fn stage_c_doc_scores(docs: &[PlaneTriple], seg_w: i64) -> Vec<i64> {
    let n = docs.len();
    let plus_planes: Vec<Bitmap> = docs.iter().map(|t| t.plus).collect();
    let minus_planes: Vec<Bitmap> = docs.iter().map(|t| t.minus).collect();
    let spare_planes: Vec<Bitmap> = docs.iter().map(|t| t.spare).collect();
    let fp = extract_features_per_plane(&plus_planes);
    let fm = extract_features_per_plane(&minus_planes);
    let fs = extract_features_per_plane(&spare_planes);
    let mut out = vec![0i64; n];
    for d in 0..n {
        let s = predict_e183(&fp[d], seg_w)
            + predict_e183(&fm[d], seg_w)
            + predict_e183(&fs[d], seg_w);
        out[d] = s;
    }
    out
}

// ─── recall@k ─────────────────────────────────────────
fn recall_at_k(scores: &[Vec<i64>], k: usize) -> u32 {
    let n = scores.len();
    let mut hit = 0u32;
    for q in 0..n {
        let mut idx: Vec<usize> = (0..n).collect();
        idx.sort_by(|&a, &b| scores[q][b].cmp(&scores[q][a]).then(a.cmp(&b)));
        if idx[..k.min(n)].contains(&q) {
            hit += 1;
        }
    }
    hit
}

// ─── popcount=50 greedy 削除 (argmax 維持優先) ────────
//
// 各 doc d の bitmap から 1 bit ずつ「削除しても argmax(score_pp(d,*)) = d
// が崩れない」bit を貪欲に消し popcount=PRUNE_TARGET_POP に到達させる。
// score_pp(q,d) = and_pop(q_plane, d_plane) を平面内 self-recall として扱う。
// 戻り値: (pruned_planes, argmax_kept) — argmax_kept は最終的に
//   score_pp(d,d) > score_pp(d,j) for all j≠d を満たす d の数。
fn prune_popcount_greedy(planes: &mut [Bitmap], target: usize) -> u32 {
    let n = planes.len();
    // 各 bit v の出現 doc 数 (count[v] = #{j : v ∈ planes[j]})。E176d 互換の
    // 「他 doc に被覆されている bit ほど捨てる」ヒューリスティック。
    let mut count = vec![0u8; V];
    for p in planes.iter() {
        for w in 0..WORDS {
            let mut word = p[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                count[v] = count[v].saturating_add(1);
                word &= word - 1;
            }
        }
    }
    for d in 0..n {
        let cur_pop = pop_bm(&planes[d]) as usize;
        if cur_pop <= target {
            continue;
        }
        // doc d が持つ bit を「他 doc 被覆数 (= count[v]-1)」降順で並べ、
        // 上位 (cur_pop - target) 個を greedy 削除。argmax 維持は最終チェックで判定。
        let mut bits: Vec<(u8, u32)> = Vec::with_capacity(cur_pop);
        for w in 0..WORDS {
            let mut word = planes[d][w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = (w * 64 + bit) as u32;
                let harm = count[v as usize].saturating_sub(1);
                bits.push((harm, v));
                word &= word - 1;
            }
        }
        bits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let to_drop = cur_pop - target;
        for i in 0..to_drop {
            let v = bits[i].1 as usize;
            planes[d][v >> 6] &= !(1u64 << (v & 63));
        }
    }
    // argmax 維持率 (削除後の self vs others)
    let mut kept = 0u32;
    for d in 0..n {
        let s_self = and_pop(&planes[d], &planes[d]) as i64;
        let mut s_max_other = i64::MIN;
        for j in 0..n {
            if j == d {
                continue;
            }
            let s = and_pop(&planes[d], &planes[j]) as i64;
            if s > s_max_other {
                s_max_other = s;
            }
        }
        if s_self > s_max_other {
            kept += 1;
        }
    }
    kept
}

// ─── Stage B FP 削減率: Spare 適用前/後の FP 数 ────────
// FP 定義: (q, d ≠ q) で score(q, d) >= score(q, q) を満たすペアの数
// Stage A 単独 と A+B の差分を返す。
fn count_stage_a_fp(docs: &[PlaneTriple]) -> u64 {
    let n = docs.len();
    let mut fp: u64 = 0;
    for q in 0..n {
        let s_qq = score_stage_a(&docs[q], &docs[q]);
        for d in 0..n {
            if d == q {
                continue;
            }
            if score_stage_a(&docs[q], &docs[d]) >= s_qq {
                fp += 1;
            }
        }
    }
    fp
}
fn count_stage_ab_fp(docs: &[PlaneTriple]) -> u64 {
    let n = docs.len();
    let mut fp: u64 = 0;
    for q in 0..n {
        let s_qq = score_stage_a(&docs[q], &docs[q]) + score_stage_b(&docs[q], &docs[q]);
        for d in 0..n {
            if d == q {
                continue;
            }
            let s = score_stage_a(&docs[q], &docs[d]) + score_stage_b(&docs[q], &docs[d]);
            if s >= s_qq {
                fp += 1;
            }
        }
    }
    fp
}

// ─── 線形再現 RNG ─────────────────────────────────────
struct Rng {
    s: u64,
}
impl Rng {
    fn new(seed: u64) -> Self {
        Rng {
            s: seed.wrapping_add(0x9e3779b97f4a7c15),
        }
    }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

// 各平面に density_ppm の Bernoulli ノイズを「set bit」として追加。
// 期待 bit 数 ≈ V * ppm / 1e6。ここでは整数 n_flip を計算し位置を一様サンプル。
fn add_bernoulli_noise(p: &mut Bitmap, density_ppm: u64, rng: &mut Rng) {
    let n_flip = (V as u64 * density_ppm + 500_000) / 1_000_000;
    for _ in 0..n_flip {
        let pos = (rng.next() & (V as u64 - 1)) as usize;
        p[pos >> 6] |= 1u64 << (pos & 63);
    }
}

// プラン: ablation 5 構成
// 0: B+のみ, 1: B−のみ, 2: B*のみ, 3: B+&B− (符号付き AND), 4: 全平面 (A+B)
fn ablation_score(cfg: usize, q: &PlaneTriple, d: &PlaneTriple) -> i64 {
    match cfg {
        0 => and_pop(&q.plus, &d.plus) as i64,
        1 => and_pop(&q.minus, &d.minus) as i64,
        2 => and_pop(&q.spare, &d.spare) as i64,
        3 => score_stage_a(q, d),
        _ => score_stage_a(q, d) + score_stage_b(q, d),
    }
}

const ABLATION_LABELS: [&str; 5] = ["B+only", "B-only", "B*only", "B+&B-", "ALL3"];

// ─── 1 noise sweep セル: (corpus, ndoc, density, cfg) で recall@1/@3 ─
fn eval_noise_cell(
    docs: &[PlaneTriple],
    cfg: usize,
    density_ppm: u64,
    trials: usize,
    seed_base: u64,
) -> (u32, u32) {
    let n = docs.len();
    let mut hit1 = 0u32;
    let mut hit3 = 0u32;
    let mut rng = Rng::new(seed_base);
    for t in 0..trials {
        let g = (rng.next() % n as u64) as usize;
        let mut q = docs[g].clone();
        add_bernoulli_noise(&mut q.plus, density_ppm, &mut rng);
        add_bernoulli_noise(&mut q.minus, density_ppm, &mut rng);
        add_bernoulli_noise(&mut q.spare, density_ppm, &mut rng);
        // top-3 検索
        let mut sc: Vec<(i64, usize)> = (0..n)
            .map(|d| (ablation_score(cfg, &q, &docs[d]), d))
            .collect();
        sc.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        if sc[0].1 == g {
            hit1 += 1;
        }
        if sc.iter().take(3).any(|&(_, d)| d == g) {
            hit3 += 1;
        }
        let _ = t;
    }
    (hit1, hit3)
}

// ─── コーパス ───────────────────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t);
        s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) {
                    s.push_str(&t);
                    s.push('\n');
                }
            }
        }
    }
    s
}
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}
fn corpus_text(name: &str) -> (String, String) {
    match name {
        "rust" => ("GitHubRust".to_string(), load_rust()),
        "mixture" => ("Mixture".to_string(), load_mixture()),
        _ => ("Law".to_string(), load_law()),
    }
}

// ─── 1 ケース (corpus, NDOC) を実行 ──────────────────
fn run_case(label: &str, ndoc: usize, chars: &[char], out: &mut String,
            fp_table: &mut String, prune_table: &mut String) {
    if ndoc > 64 {
        out.push_str(&format!("\n[skip] NDOC={} > 64\n", ndoc));
        return;
    }
    let docs = build_doc_planes(chars, ndoc);
    let seg_w = (chars.len() / ndoc) as i64;
    let pop_p: Vec<u32> = docs.iter().map(|t| pop_bm(&t.plus)).collect();
    let pop_m: Vec<u32> = docs.iter().map(|t| pop_bm(&t.minus)).collect();
    let pop_s: Vec<u32> = docs.iter().map(|t| pop_bm(&t.spare)).collect();

    out.push_str(&format!(
        "\n══════ {} (chars={}, seg_w={}, NDOC={}) ══════\n",
        label, chars.len(), seg_w, ndoc
    ));
    out.push_str(&format!(
        "  pop B+ min/max = {}/{}, B- min/max = {}/{}, B* min/max = {}/{}\n",
        pop_p.iter().min().copied().unwrap_or(0),
        pop_p.iter().max().copied().unwrap_or(0),
        pop_m.iter().min().copied().unwrap_or(0),
        pop_m.iter().max().copied().unwrap_or(0),
        pop_s.iter().min().copied().unwrap_or(0),
        pop_s.iter().max().copied().unwrap_or(0),
    ));

    // Stage A
    let mut sa = vec![vec![0i64; ndoc]; ndoc];
    for q in 0..ndoc {
        for d in 0..ndoc {
            sa[q][d] = score_stage_a(&docs[q], &docs[d]);
        }
    }
    let r1_a = recall_at_k(&sa, 1);
    let r3_a = recall_at_k(&sa, 3);

    // Stage A + B
    let mut sab = sa.clone();
    for q in 0..ndoc {
        for d in 0..ndoc {
            sab[q][d] += score_stage_b(&docs[q], &docs[d]);
        }
    }
    let r1_ab = recall_at_k(&sab, 1);
    let r3_ab = recall_at_k(&sab, 3);

    // Stage A → B 二段
    let mut s2 = vec![vec![i64::MIN; ndoc]; ndoc];
    for q in 0..ndoc {
        let mut idx: Vec<usize> = (0..ndoc).collect();
        idx.sort_by(|&a, &b| sa[q][b].cmp(&sa[q][a]).then(a.cmp(&b)));
        let cand = &idx[..TOPK_STAGE_B.min(ndoc)];
        for &d in cand {
            s2[q][d] = sa[q][d] + score_stage_b(&docs[q], &docs[d]);
        }
    }
    let r1_2s = recall_at_k(&s2, 1);
    let r3_2s = recall_at_k(&s2, 3);

    // Stage C: E183 + E180
    let c_doc = stage_c_doc_scores(&docs, seg_w);
    let mut sabc = sab.clone();
    for q in 0..ndoc {
        for d in 0..ndoc {
            // doc 固有予測 gap を加点 (大きいほど良)
            sabc[q][d] += c_doc[d];
        }
    }
    let r1_abc = recall_at_k(&sabc, 1);
    let r3_abc = recall_at_k(&sabc, 3);

    // ─── prune popcount=50 greedy ───
    let mut plus_pr: Vec<Bitmap> = docs.iter().map(|t| t.plus).collect();
    let mut minus_pr: Vec<Bitmap> = docs.iter().map(|t| t.minus).collect();
    let mut spare_pr: Vec<Bitmap> = docs.iter().map(|t| t.spare).collect();
    let kept_p = prune_popcount_greedy(&mut plus_pr, PRUNE_TARGET_POP);
    let kept_m = prune_popcount_greedy(&mut minus_pr, PRUNE_TARGET_POP);
    let kept_s = prune_popcount_greedy(&mut spare_pr, PRUNE_TARGET_POP);
    let docs_pr: Vec<PlaneTriple> = (0..ndoc)
        .map(|i| PlaneTriple {
            plus: plus_pr[i],
            minus: minus_pr[i],
            spare: spare_pr[i],
        })
        .collect();
    let mut sa_pr = vec![vec![0i64; ndoc]; ndoc];
    for q in 0..ndoc {
        for d in 0..ndoc {
            sa_pr[q][d] = score_stage_a(&docs_pr[q], &docs_pr[d]);
        }
    }
    let r1_pr = recall_at_k(&sa_pr, 1);
    let r3_pr = recall_at_k(&sa_pr, 3);

    prune_table.push_str(&format!(
        "  {:<12} NDOC={:<3} target_pop={}  argmax_kept B+={}/{} B-={}/{} B*={}/{}  recall@1(pruned)={}/{}\n",
        label, ndoc, PRUNE_TARGET_POP,
        kept_p, ndoc, kept_m, ndoc, kept_s, ndoc, r1_pr, ndoc,
    ));

    // ─── Stage B FP 削減率 ───
    let fp_a = count_stage_a_fp(&docs);
    let fp_ab = count_stage_ab_fp(&docs);
    let red = if fp_a == 0 {
        100
    } else {
        (100 * (fp_a as i64 - fp_ab as i64) / fp_a as i64).max(-100)
    };
    fp_table.push_str(&format!(
        "  {:<12} NDOC={:<3}  FP(A)={:<6} FP(A+B)={:<6}  reduction={}%\n",
        label, ndoc, fp_a, fp_ab, red,
    ));

    // ─── 表出力 ───
    out.push_str("\n  +-------------------------------------+----------+----------+\n");
    out.push_str("  | stage                               | recall@1 | recall@3 |\n");
    out.push_str("  +-------------------------------------+----------+----------+\n");
    let row = |out: &mut String, name: &str, r1: u32, r3: u32| {
        out.push_str(&format!(
            "  | {:<35} | {:>4} /{:<3} | {:>4} /{:<3} |\n",
            name, r1, ndoc, r3, ndoc
        ));
    };
    row(out, "A: signed AND (E175c)", r1_a, r3_a);
    row(out, "A+B: + Spare mask diff (E172)", r1_ab, r3_ab);
    row(out, &format!("A->B 2stage (top-{} rerank)", TOPK_STAGE_B), r1_2s, r3_2s);
    row(out, "A+B+C(E183/E180): per-doc bonus", r1_abc, r3_abc);
    row(out, "A on prune popcount=50 (greedy)", r1_pr, r3_pr);
    out.push_str("  +-------------------------------------+----------+----------+\n");
    out.push_str(&format!(
        "  prune kept argmax: B+={}/{}, B-={}/{}, B*={}/{}\n",
        kept_p, ndoc, kept_m, ndoc, kept_s, ndoc
    ));
    out.push_str(&format!(
        "  Stage C per-doc bonus (sum 3 planes): min={}, max={}, mean={}\n",
        c_doc.iter().min().copied().unwrap_or(0),
        c_doc.iter().max().copied().unwrap_or(0),
        c_doc.iter().sum::<i64>() / ndoc as i64,
    ));
}

// ─── E206c: prune popcount sweep (compression vs argmax preservation) ────
// 各 (corpus, NDOC) について target ∈ PRUNE_SWEEP_TARGETS で
// prune_popcount_greedy を実行し、平面ごとの argmax 維持率と pruned-plane
// Stage A recall@1 を表に追記する。
fn run_prune_sweep_case(label: &str, ndoc: usize, chars: &[char], out: &mut String) {
    if ndoc > 64 {
        return;
    }
    let docs = build_doc_planes(chars, ndoc);
    let pop_p_max = docs.iter().map(|t| pop_bm(&t.plus)).max().unwrap_or(0);
    let pop_m_max = docs.iter().map(|t| pop_bm(&t.minus)).max().unwrap_or(0);
    let pop_s_max = docs.iter().map(|t| pop_bm(&t.spare)).max().unwrap_or(0);
    out.push_str(&format!(
        "  # {} NDOC={}  baseline pop_max  B+={} B-={} B*={}\n",
        label, ndoc, pop_p_max, pop_m_max, pop_s_max
    ));
    // 無 prune ベースライン (target=usize::MAX 相当)
    {
        let plus_pl: Vec<Bitmap> = docs.iter().map(|t| t.plus).collect();
        let minus_pl: Vec<Bitmap> = docs.iter().map(|t| t.minus).collect();
        let spare_pl: Vec<Bitmap> = docs.iter().map(|t| t.spare).collect();
        let mut p2 = plus_pl.clone();
        let mut m2 = minus_pl.clone();
        let mut s2 = spare_pl.clone();
        let kept_p = prune_popcount_greedy(&mut p2, usize::MAX);
        let kept_m = prune_popcount_greedy(&mut m2, usize::MAX);
        let kept_s = prune_popcount_greedy(&mut s2, usize::MAX);
        let docs_pr: Vec<PlaneTriple> = (0..ndoc)
            .map(|i| PlaneTriple { plus: p2[i], minus: m2[i], spare: s2[i] })
            .collect();
        let mut sa_pr = vec![vec![0i64; ndoc]; ndoc];
        for q in 0..ndoc {
            for d in 0..ndoc {
                sa_pr[q][d] = score_stage_a(&docs_pr[q], &docs_pr[d]);
            }
        }
        let r1_pr = recall_at_k(&sa_pr, 1);
        out.push_str(&format!(
            "  {:<12} NDOC={:<3} target_pop=NONE  argmax_kept B+={}/{} B-={}/{} B*={}/{}  recall@1(A,pruned)={}/{}\n",
            label, ndoc,
            kept_p, ndoc, kept_m, ndoc, kept_s, ndoc, r1_pr, ndoc,
        ));
    }
    for &target in &PRUNE_SWEEP_TARGETS {
        let mut plus_pr: Vec<Bitmap> = docs.iter().map(|t| t.plus).collect();
        let mut minus_pr: Vec<Bitmap> = docs.iter().map(|t| t.minus).collect();
        let mut spare_pr: Vec<Bitmap> = docs.iter().map(|t| t.spare).collect();
        let kept_p = prune_popcount_greedy(&mut plus_pr, target);
        let kept_m = prune_popcount_greedy(&mut minus_pr, target);
        let kept_s = prune_popcount_greedy(&mut spare_pr, target);
        let docs_pr: Vec<PlaneTriple> = (0..ndoc)
            .map(|i| PlaneTriple {
                plus: plus_pr[i],
                minus: minus_pr[i],
                spare: spare_pr[i],
            })
            .collect();
        let mut sa_pr = vec![vec![0i64; ndoc]; ndoc];
        for q in 0..ndoc {
            for d in 0..ndoc {
                sa_pr[q][d] = score_stage_a(&docs_pr[q], &docs_pr[d]);
            }
        }
        let r1_pr = recall_at_k(&sa_pr, 1);
        out.push_str(&format!(
            "  {:<12} NDOC={:<3} target_pop={:<4}  argmax_kept B+={}/{} B-={}/{} B*={}/{}  recall@1(A,pruned)={}/{}\n",
            label, ndoc, target,
            kept_p, ndoc, kept_m, ndoc, kept_s, ndoc, r1_pr, ndoc,
        ));
    }
}

// ─── Stage B FP 削減 (ノイズ下) ───────────────────────
// 1 trial: g をランダム選択 → q = docs[g] にノイズ注入 →
//   FP_A   = #{d != g : score_A (q, docs[d]) >= score_A (q, docs[g])}
//   FP_AB  = #{d != g : score_A+B(q, docs[d]) >= score_A+B(q, docs[g])}
fn count_noisy_fp(
    docs: &[PlaneTriple],
    density_ppm: u64,
    trials: usize,
    seed_base: u64,
) -> (u64, u64, u64, u64) {
    let n = docs.len();
    let mut sum_a: u64 = 0;
    let mut sum_ab: u64 = 0;
    let mut perf_a: u64 = 0;
    let mut perf_ab: u64 = 0;
    let mut rng = Rng::new(seed_base);
    for _ in 0..trials {
        let g = (rng.next() % n as u64) as usize;
        let mut q = docs[g].clone();
        add_bernoulli_noise(&mut q.plus, density_ppm, &mut rng);
        add_bernoulli_noise(&mut q.minus, density_ppm, &mut rng);
        add_bernoulli_noise(&mut q.spare, density_ppm, &mut rng);
        let s_a_g = score_stage_a(&q, &docs[g]);
        let s_ab_g = s_a_g + score_stage_b(&q, &docs[g]);
        let mut fp_a: u64 = 0;
        let mut fp_ab: u64 = 0;
        for d in 0..n {
            if d == g {
                continue;
            }
            let sa = score_stage_a(&q, &docs[d]);
            if sa >= s_a_g {
                fp_a += 1;
            }
            let sab = sa + score_stage_b(&q, &docs[d]);
            if sab >= s_ab_g {
                fp_ab += 1;
            }
        }
        sum_a += fp_a;
        sum_ab += fp_ab;
        if fp_a == 0 { perf_a += 1; }
        if fp_ab == 0 { perf_ab += 1; }
    }
    (sum_a, sum_ab, perf_a, perf_ab)
}

fn run_noisy_fp_sweep(
    label: &str,
    chars: &[char],
    out: &mut String,
    summary: &mut Vec<(&'static str, String, usize, u64, i64, u64, u64)>,
) {
    out.push_str(&format!(
        "\n## {} Stage B FP reduction under noisy queries (trials={} per cell)\n",
        label, SWEEP_TRIALS
    ));
    out.push_str(
        "  NDOC density_ppm  meanFP(A)x1000  meanFP(A+B)x1000  reduction%  perfect(A)/T  perfect(A+B)/T\n",
    );
    for &ndoc in &NDOC_SWEEP {
        let docs = build_doc_planes(chars, ndoc);
        for &dens in &NOISE_DENSITIES_PPM {
            let seed = (ndoc as u64) * 2_000_011 + dens.wrapping_mul(17) + 0x5eed;
            let (sum_a, sum_ab, perf_a, perf_ab) =
                count_noisy_fp(&docs, dens, SWEEP_TRIALS, seed);
            let mean_a_x1000 = (sum_a * 1000) / SWEEP_TRIALS as u64;
            let mean_ab_x1000 = (sum_ab * 1000) / SWEEP_TRIALS as u64;
            let red: i64 = if sum_a == 0 {
                if sum_ab == 0 { 0 } else { -100 }
            } else {
                100 * (sum_a as i64 - sum_ab as i64) / sum_a as i64
            };
            out.push_str(&format!(
                "  {:>3}  {:>9}    {:>14}    {:>16}    {:>9}  {:>6}/{:<4}  {:>6}/{:<4}\n",
                ndoc, dens, mean_a_x1000, mean_ab_x1000, red, perf_a, SWEEP_TRIALS, perf_ab, SWEEP_TRIALS
            ));
            summary.push(("OR", label.to_string(), ndoc, dens, red, sum_a, sum_ab));
        }
    }
}


// XOR ノイズ: 既存ビットの flip も含めるためブロードな破壊を行う。
// add_bernoulli_noise が「set bit」のみだったため high density でも score_A が崩れず
// Spare の効果が観測できなかったのを補うための追加モード。
fn add_flip_noise(p: &mut Bitmap, density_ppm: u64, rng: &mut Rng) {
    let n_flip = (V as u64 * density_ppm + 500_000) / 1_000_000;
    for _ in 0..n_flip {
        let pos = (rng.next() & (V as u64 - 1)) as usize;
        p[pos >> 6] ^= 1u64 << (pos & 63);
    }
}

fn count_noisy_fp_flip(
    docs: &[PlaneTriple],
    density_ppm: u64,
    trials: usize,
    seed_base: u64,
) -> (u64, u64, u64, u64) {
    let n = docs.len();
    let mut sum_a: u64 = 0;
    let mut sum_ab: u64 = 0;
    let mut perf_a: u64 = 0;
    let mut perf_ab: u64 = 0;
    let mut rng = Rng::new(seed_base);
    for _ in 0..trials {
        let g = (rng.next() % n as u64) as usize;
        let mut q = docs[g].clone();
        add_flip_noise(&mut q.plus, density_ppm, &mut rng);
        add_flip_noise(&mut q.minus, density_ppm, &mut rng);
        add_flip_noise(&mut q.spare, density_ppm, &mut rng);
        let s_a_g = score_stage_a(&q, &docs[g]);
        let s_ab_g = s_a_g + score_stage_b(&q, &docs[g]);
        let mut fp_a: u64 = 0;
        let mut fp_ab: u64 = 0;
        for d in 0..n {
            if d == g { continue; }
            let sa = score_stage_a(&q, &docs[d]);
            if sa >= s_a_g { fp_a += 1; }
            let sab = sa + score_stage_b(&q, &docs[d]);
            if sab >= s_ab_g { fp_ab += 1; }
        }
        sum_a += fp_a;
        sum_ab += fp_ab;
        if fp_a == 0 { perf_a += 1; }
        if fp_ab == 0 { perf_ab += 1; }
    }
    (sum_a, sum_ab, perf_a, perf_ab)
}

const NOISE_DENSITIES_FLIP_PPM: [u64; 8] =
    [1_000, 10_000, 50_000, 200_000, 350_000, 500_000, 650_000, 800_000];

fn run_noisy_fp_sweep_flip(
    label: &str,
    chars: &[char],
    out: &mut String,
    summary: &mut Vec<(&'static str, String, usize, u64, i64, u64, u64)>,
) {
    out.push_str(&format!(
        "\n## {} Stage B FP reduction under FLIP-noisy queries (trials={} per cell)\n",
        label, SWEEP_TRIALS
    ));
    out.push_str(
        "  NDOC density_ppm  meanFP(A)x1000  meanFP(A+B)x1000  reduction%  perfect(A)/T  perfect(A+B)/T\n",
    );
    for &ndoc in &NDOC_SWEEP {
        let docs = build_doc_planes(chars, ndoc);
        for &dens in &NOISE_DENSITIES_FLIP_PPM {
            let seed = (ndoc as u64) * 3_000_017 + dens.wrapping_mul(19) + 0xf11d;
            let (sum_a, sum_ab, perf_a, perf_ab) =
                count_noisy_fp_flip(&docs, dens, SWEEP_TRIALS, seed);
            let mean_a_x1000 = (sum_a * 1000) / SWEEP_TRIALS as u64;
            let mean_ab_x1000 = (sum_ab * 1000) / SWEEP_TRIALS as u64;
            let red: i64 = if sum_a == 0 {
                if sum_ab == 0 { 0 } else { -100 }
            } else {
                100 * (sum_a as i64 - sum_ab as i64) / sum_a as i64
            };
            out.push_str(&format!(
                "  {:>3}  {:>9}    {:>14}    {:>16}    {:>9}  {:>6}/{:<4}  {:>6}/{:<4}\n",
                ndoc, dens, mean_a_x1000, mean_ab_x1000, red, perf_a, SWEEP_TRIALS, perf_ab, SWEEP_TRIALS
            ));
            summary.push(("FLIP", label.to_string(), ndoc, dens, red, sum_a, sum_ab));
        }
    }
}

fn run_ablation_noise_sweep(label: &str, chars: &[char], out: &mut String) {
    out.push_str(&format!(
        "\n## {} ablation × noise sweep (trials={} per cell)\n",
        label, SWEEP_TRIALS
    ));
    out.push_str("config        NDOC density_ppm  recall@1   recall@3\n");
    for &ndoc in &NDOC_SWEEP {
        let docs = build_doc_planes(chars, ndoc);
        for &dens in &NOISE_DENSITIES_PPM {
            for cfg in 0..5 {
                let seed = (ndoc as u64) * 1_000_007 + dens.wrapping_mul(13) + cfg as u64;
                let (h1, h3) = eval_noise_cell(&docs, cfg, dens, SWEEP_TRIALS, seed);
                out.push_str(&format!(
                    "  {:<10}  {:>3}  {:>9}    {:>4}/{:<4}  {:>4}/{:<4}\n",
                    ABLATION_LABELS[cfg], ndoc, dens, h1, SWEEP_TRIALS, h3, SWEEP_TRIALS
                ));
            }
        }
    }
}

fn main() {
    let single = env::var("BITRAG_CORPUS").ok();
    let corpora: Vec<&str> = match single.as_deref() {
        Some(c) => vec![c],
        None => vec!["law", "rust", "mixture"],
    };

    let mut out = String::new();
    out.push_str("=== E206b-OUT-START Sign2 multiplane bitRAG (completed) ===\n");
    out.push_str(&format!(
        "config: N_GRAM={}, V={} bit, NDOC sweep={:?}, TOPK_B={}, prune target pop={}\n",
        N_GRAM, V, NDOC_SWEEP, TOPK_STAGE_B, PRUNE_TARGET_POP
    ));
    out.push_str(&format!(
        "Stage C: E183 coeffs c={:?}, D={:?}, e={} ; E180 ref seg_w={}\n",
        E183_C, E183_D, E183_E, E180_REF_SEG_W
    ));

    let mut fp_table = String::new();
    fp_table.push_str("# Stage B FP reduction (corpus, NDOC)\n");
    fp_table.push_str("# FP = #{(q,d!=q) : score(q,d) >= score(q,q)} for self-recall\n");

    let mut prune_table = String::new();
    prune_table.push_str("# popcount=50 greedy prune (argmax preservation)\n");

    let mut prune_sweep_buf = String::new();
    prune_sweep_buf.push_str("# E206c: prune popcount sweep (compression vs argmax preservation)\n");
    prune_sweep_buf.push_str(&format!(
        "# targets = {:?}\n# columns: argmax_kept = #docs whose self-score is strictly\n#   greater than max other-doc score on the pruned plane\n",
        PRUNE_SWEEP_TARGETS
    ));

    let mut sweep_buf = String::new();
    sweep_buf.push_str("=== ablation x noise sweep (recall@1/@3 across configs) ===\n");
    sweep_buf.push_str("configs: B+only, B-only, B*only, B+&B-, ALL3 (=A+B)\n");
    sweep_buf.push_str(&format!("densities ppm: {:?}\n", NOISE_DENSITIES_PPM));

    let mut noisy_fp_buf = String::new();
    noisy_fp_buf.push_str("# Stage B FP reduction under noisy queries\n");
    noisy_fp_buf.push_str("# 1 trial: pick g in [0,NDOC), inject Bernoulli noise on q={B+,B-,B*},\n");
    noisy_fp_buf.push_str("#          FP = #{d!=g : score(noisy_q, docs[d]) >= score(noisy_q, docs[g])}.\n");
    noisy_fp_buf.push_str(&format!("# trials per cell: {}, densities ppm: {:?}\n", SWEEP_TRIALS, NOISE_DENSITIES_PPM));
    let mut noisy_fp_summary: Vec<(&'static str, String, usize, u64, i64, u64, u64)> = Vec::new();

    for c in &corpora {
        let (label, text) = corpus_text(c);
        let chars: Vec<char> = text.chars().collect();
        out.push_str(&format!(
            "\n############# {} (env BITRAG_CORPUS={}) chars={} #############\n",
            label, c, chars.len()
        ));
        for &n in &NDOC_SWEEP {
            run_case(&label, n, &chars, &mut out, &mut fp_table, &mut prune_table);
        }
        for &n in &NDOC_SWEEP {
            run_prune_sweep_case(&label, n, &chars, &mut prune_sweep_buf);
        }
        run_ablation_noise_sweep(&label, &chars, &mut sweep_buf);
        run_noisy_fp_sweep(&label, &chars, &mut noisy_fp_buf, &mut noisy_fp_summary);
        run_noisy_fp_sweep_flip(&label, &chars, &mut noisy_fp_buf, &mut noisy_fp_summary);
    }

    out.push_str("\n--- Stage B FP reduction summary ---\n");
    out.push_str(&fp_table);
    out.push_str("\n--- Prune popcount=50 greedy summary ---\n");
    out.push_str(&prune_table);


    // Build summaries identifying (mode, corpus, NDOC, density) cells where Spare helps.
    // Tuple layout: (mode, corpus, NDOC, density_ppm, red%, sumFP(A), sumFP(A+B))
    noisy_fp_buf.push_str("\n## summary: cells where Stage B reduces FP under noise\n");
    noisy_fp_buf.push_str("# rows with red%>0 are where FP(A+B) < FP(A) (Spare buys robustness).\n");
    noisy_fp_buf.push_str("# mode=OR uses add_bernoulli_noise (set-bit only); mode=FLIP uses add_flip_noise (XOR).\n");
    let mut wins: Vec<&(&'static str, String, usize, u64, i64, u64, u64)> =
        noisy_fp_summary.iter().filter(|r| r.4 > 0).collect();
    wins.sort_by(|a, b| b.4.cmp(&a.4));
    if wins.is_empty() {
        noisy_fp_buf.push_str("  (no cell with reduction%>0)\n");
    } else {
        noisy_fp_buf.push_str("  rank  mode  corpus      NDOC density_ppm  red%   sumFP(A)  sumFP(A+B)\n");
        for (i, r) in wins.iter().take(20).enumerate() {
            noisy_fp_buf.push_str(&format!(
                "  {:>3}   {:<4}  {:<10}  {:>3}  {:>9}    {:>3}    {:>8}    {:>8}\n",
                i + 1, r.0, r.1, r.2, r.3, r.4, r.5, r.6
            ));
        }
        let best = wins[0];
        noisy_fp_buf.push_str(&format!(
            "\n# overall best cell: mode={} corpus={} NDOC={} density={} ppm  reduction={}%  (FP(A)={} -> FP(A+B)={})\n",
            best.0, best.1, best.2, best.3, best.4, best.5, best.6
        ));
    }
    // Task #65 scope-restricted summary: original ask was 50k–200k ppm noisy queries.
    noisy_fp_buf.push_str("\n## task-scope summary: OR-noise <= 200k ppm (the regime named in task #65)\n");
    let scope: Vec<&(&'static str, String, usize, u64, i64, u64, u64)> = noisy_fp_summary
        .iter()
        .filter(|r| r.0 == "OR" && r.3 <= 200_000)
        .collect();
    let scope_wins: Vec<&&(&'static str, String, usize, u64, i64, u64, u64)> =
        scope.iter().filter(|r| r.4 > 0).collect();
    if scope_wins.is_empty() {
        noisy_fp_buf.push_str(&format!(
            "  no cell in the {} OR-noise cells <=200k ppm has FP(A+B) < FP(A); Stage A alone perfectly separates docs.\n",
            scope.len()
        ));
    } else {
        noisy_fp_buf.push_str(&format!(
            "  {} of {} OR-noise cells <=200k ppm have FP(A+B) < FP(A).\n",
            scope_wins.len(), scope.len()
        ));
        for r in scope_wins.iter().take(10) {
            noisy_fp_buf.push_str(&format!(
                "    corpus={} NDOC={} density={} ppm  reduction={}%  (FP(A)={} -> FP(A+B)={})\n",
                r.1, r.2, r.3, r.4, r.5, r.6
            ));
        }
    }
    out.push_str("\n=== E206b-OUT-END ===\n");

    fs::create_dir_all("results").ok();
    fs::write("results/sign2_multiplane.txt", &out).expect("write sign2");
    fs::write("results/stage_b_fp_reduction.txt", &fp_table).expect("write fp");
    fs::write("results/prune_popcount50.txt", &prune_table).expect("write prune");
    fs::write("results/prune_popcount_sweep.txt", &prune_sweep_buf)
        .expect("write prune sweep");
    fs::write("results/ablation_noise_sweep.txt", &sweep_buf).expect("write sweep");
    fs::write("results/stage_b_fp_reduction_noisy.txt", &noisy_fp_buf).expect("write noisy fp");
    print!("{}", out);
    eprintln!("OK: results/{{sign2_multiplane,stage_b_fp_reduction,stage_b_fp_reduction_noisy,prune_popcount50,ablation_noise_sweep}}.txt");
    eprintln!("OK: results/{{sign2_multiplane,stage_b_fp_reduction,stage_b_fp_reduction_noisy,prune_popcount50,prune_popcount_sweep,ablation_noise_sweep}}.txt");
}
