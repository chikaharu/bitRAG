// E206: Sign2 多平面 bitRAG 統合パイプライン
//
// 目的:
//   E167-E173 で確立した Sign2 (+/0/−/Spare) 表現を、
//   E175c (符号付き AND) / E176d (F2 prune) / E180 (recall 予測) /
//   E183 (線形予測) / E172 (Spare ⇔ UTF-8 lead) の知見と統合し、
//   従来単一平面 bitRAG の retrieval 精度上限を 3 平面分離で打ち破れるかを検証する。
//
// 設計 (Stage A→B→C, ブロックパッチワーク前段):
//   ● 3 平面構成: 各 4-gram について UTF-8 バイト列の Sign2 スロット集計から
//                 (+):cnt_plus > cnt_minus,
//                 (−):cnt_minus > cnt_plus,
//                 (*):cnt_spare > 0  (UTF-8 lead 兆候)
//                 の 3 つの bit を独立な平面 B+, B−, B* に立てる。
//   ● 各 doc は 3 つの Bitmap[1024] (= 65536 bit/平面) を持つ。
//   ● Stage A (符号付き AND): score_signed(q,d) = and_pop(B+_q,B+_d) + and_pop(B−_q,B−_d)
//                              − and_pop(B+_q,B−_d) − and_pop(B−_q,B+_d)
//                              (E175c の符号 merge を平面分離形に拡張)
//   ● Stage B (Spare マスク): cand を Stage A 上位に絞った後、
//                              B*_q AND NOT B*_d の差 bit が小さい方を優先 (E172 利用)。
//   ● Stage C (F2 線形予測): 各平面で AAᵀ ∈ GF(2) を反転して A⁺ を構成し、
//                              q を 3 平面で投票 → 多数決 (E176d 風) で確定。
//   ● 末尾に Stage A / Stage A+B / Stage A+B+C の e2e recall@1/@3 を表化。
//
// 公理 A0: f32/f64 完全不使用。整数 / popcount / AND / OR / XOR / 比較のみ。
// 環境変数: BITRAG_CORPUS = law / rust / mixture (デフォルト law)。
//          NDOC は内部 sweep ({8, 16, 24, 32}) で固定。

use std::env;
use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64; // 65536 bit
const NDOC_SWEEP: [usize; 4] = [8, 16, 24, 32];
const TOPK_STAGE_B: usize = 4;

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
    // popcount(a AND NOT b)
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & !b[w]).count_ones();
    }
    s
}
#[inline]
fn test_bit(b: &Bitmap, p: usize) -> bool {
    (b[p >> 6] >> (p & 63)) & 1 == 1
}

// ─── Sign2 スロット集計 (公理 A0 準拠の純整数) ─────────────
// byte b → 4 個の sign2 コード:
//   slots[0] = b        & 0b11
//   slots[1] = (b >> 2) & 0b11
//   slots[2] = (b >> 4) & 0b11
//   slots[3] = (b >> 6) & 0b11
// コード: 00=Zero, 01=Plus, 10=Minus, 11=Spare
//
// 4-gram (chars) → UTF-8 bytes → 全スロットの (Plus, Minus, Spare) カウントを返す。
#[inline]
fn gram_sign2_counts(gram: &[char]) -> (u16, u16, u16) {
    let mut buf = [0u8; 16]; // 4 chars × 最大 4 byte
    let mut len = 0;
    for &c in gram {
        let n = c.len_utf8();
        if len + n > buf.len() {
            break;
        }
        c.encode_utf8(&mut buf[len..len + n]);
        len += n;
    }
    let mut cp: u16 = 0; // Plus
    let mut cm: u16 = 0; // Minus
    let mut cs: u16 = 0; // Spare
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

// ─── Stage A: 符号付き AND スコア ─────────────────────────
// score_signed(q, d) = and_pop(q+, d+) + and_pop(q−, d−)
//                    − and_pop(q+, d−) − and_pop(q−, d+)
fn score_stage_a(q: &PlaneTriple, d: &PlaneTriple) -> i64 {
    let pp = and_pop(&q.plus, &d.plus) as i64;
    let mm = and_pop(&q.minus, &d.minus) as i64;
    let pm = and_pop(&q.plus, &d.minus) as i64;
    let mp = and_pop(&q.minus, &d.plus) as i64;
    pp + mm - pm - mp
}

// ─── Stage B: Spare マスク差 (UTF-8 構造整合) ─────────────
// 小さいほど q と d の UTF-8 lead bit パターンが整合 → 加点
// score_b(q, d) = − (popcount(q* AND NOT d*) + popcount(d* AND NOT q*))
fn score_stage_b(q: &PlaneTriple, d: &PlaneTriple) -> i64 {
    let a = andnot_pop(&q.spare, &d.spare) as i64;
    let b = andnot_pop(&d.spare, &q.spare) as i64;
    -(a + b)
}

// ─── Stage C: 平面ごと F2 線形投票 ────────────────────────
//
// 各平面 P ∈ {plus, minus, spare} について:
//   行列 A_P ∈ {0,1}^{NDOC × V}
//   AAᵀ_P ∈ GF(2)^{NDOC × NDOC} を ガウス消去で反転 → inv
//   A⁺_P[v] = (Σ_i A_P[i][v] · inv[i]) ∈ GF(2)^{NDOC}
//   q の投票 vote_P(q) = ⊕_{v ∈ q_P} A⁺_P[v]   (NDOC bit)
//   集計 vote(q) = vote_plus + vote_minus + vote_spare  (整数加算 0..3 per bit)
//   argmax i で復元候補とする。NDOC ≤ 64 のとき 1 行 = u64。
//
// AAᵀ が特異なら投票は構成しない (None を返す)。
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
    let mut out = vec![0u64; V];
    for i in 0..n {
        let row_i = inv[i];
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
fn vote_plane(pinv: &[Row], q_plane: &Bitmap) -> Row {
    let mut acc: Row = 0;
    for w in 0..WORDS {
        let mut word = q_plane[w];
        while word != 0 {
            let bit = word.trailing_zeros() as usize;
            let v = w * 64 + bit;
            acc ^= pinv[v];
            word &= word - 1;
        }
    }
    acc
}

// ─── recall@k 計算 (引数: 各 doc を query にしたときのスコア表) ─
// scores[q][d] = i64. 大きいほど良い。tie-break は doc index 昇順。
fn recall_at_k(scores: &[Vec<i64>], k: usize) -> u32 {
    let n = scores.len();
    let mut hit = 0u32;
    for q in 0..n {
        // 上位 k を選ぶ (n は小さいので部分ソート)
        let mut idx: Vec<usize> = (0..n).collect();
        idx.sort_by(|&a, &b| scores[q][b].cmp(&scores[q][a]).then(a.cmp(&b)));
        if idx[..k.min(n)].contains(&q) {
            hit += 1;
        }
    }
    hit
}

// ─── プルーン (E176d 風 popcount キャップ) ────────────────
// 各平面で popcount > cap を超える bit は、「最も hash 衝突しがちな上位」を AND マスクで削る。
// 具体的には全 doc の OR を取り、そこから cap 個まで残して mask を作る (deterministic top-cap)。
// プルーン後の平面で Stage A/C を再評価。
fn build_keep_mask_topcap(planes: &[Bitmap], cap: usize) -> Bitmap {
    // 各 bit の doc 出現数を u8 にカウント (NDOC ≤ 32 想定)
    let mut cnt = vec![0u8; V];
    for p in planes {
        for w in 0..WORDS {
            let mut word = p[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                cnt[w * 64 + bit] += 1;
                word &= word - 1;
            }
        }
    }
    // 出現数が低い (= 識別力が高い) bit を優先して cap 個残す
    let mut idx: Vec<u32> = (0..V as u32).filter(|&i| cnt[i as usize] > 0).collect();
    idx.sort_by(|&a, &b| cnt[a as usize].cmp(&cnt[b as usize]).then(a.cmp(&b)));
    let take = idx.len().min(cap);
    let mut mask = [0u64; WORDS];
    for &i in &idx[..take] {
        let i = i as usize;
        mask[i >> 6] |= 1u64 << (i & 63);
    }
    mask
}
fn apply_mask(p: &Bitmap, m: &Bitmap) -> Bitmap {
    let mut o = [0u64; WORDS];
    for w in 0..WORDS {
        o[w] = p[w] & m[w];
    }
    o
}

// ─── コーパス (E176d/E204 と同一) ─────────────────────────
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

// ─── 1 ケース (corpus, NDOC) を実行 ───────────────────────
fn run_case(label: &str, ndoc: usize, chars: &[char], out: &mut String) {
    if ndoc > 64 {
        out.push_str(&format!("\n[skip] NDOC={} > 64 (Row=u64 上限)\n", ndoc));
        return;
    }
    let docs = build_doc_planes(chars, ndoc);
    let pop_p: Vec<u32> = docs.iter().map(|t| pop_bm(&t.plus)).collect();
    let pop_m: Vec<u32> = docs.iter().map(|t| pop_bm(&t.minus)).collect();
    let pop_s: Vec<u32> = docs.iter().map(|t| pop_bm(&t.spare)).collect();

    out.push_str(&format!(
        "\n══════ {} (chars={}, seg_w={}, NDOC={}) ══════\n",
        label,
        chars.len(),
        chars.len() / ndoc,
        ndoc
    ));
    out.push_str(&format!(
        "  pop B+ min/max = {}/{}, B− min/max = {}/{}, B* min/max = {}/{}\n",
        pop_p.iter().min().copied().unwrap_or(0),
        pop_p.iter().max().copied().unwrap_or(0),
        pop_m.iter().min().copied().unwrap_or(0),
        pop_m.iter().max().copied().unwrap_or(0),
        pop_s.iter().min().copied().unwrap_or(0),
        pop_s.iter().max().copied().unwrap_or(0),
    ));

    // ─── Stage A: 符号付き AND ─────────
    let mut sa = vec![vec![0i64; ndoc]; ndoc];
    for q in 0..ndoc {
        for d in 0..ndoc {
            sa[q][d] = score_stage_a(&docs[q], &docs[d]);
        }
    }
    let r1_a = recall_at_k(&sa, 1);
    let r3_a = recall_at_k(&sa, 3);

    // ─── Stage A + B: Spare マスク差を加点 (重み 1) ─
    let mut sab = sa.clone();
    for q in 0..ndoc {
        for d in 0..ndoc {
            sab[q][d] += score_stage_b(&docs[q], &docs[d]);
        }
    }
    let r1_ab = recall_at_k(&sab, 1);
    let r3_ab = recall_at_k(&sab, 3);

    // ─── Stage C: 平面ごと F2 投票 ─────
    // AAᵀ 反転を 3 平面で個別構成。失敗した平面はスキップ (vote=0)。
    let plus_planes: Vec<Bitmap> = docs.iter().map(|t| t.plus).collect();
    let minus_planes: Vec<Bitmap> = docs.iter().map(|t| t.minus).collect();
    let spare_planes: Vec<Bitmap> = docs.iter().map(|t| t.spare).collect();
    let inv_p = mat_inv_f2(&build_aat_for(&plus_planes), ndoc);
    let inv_m = mat_inv_f2(&build_aat_for(&minus_planes), ndoc);
    let inv_s = mat_inv_f2(&build_aat_for(&spare_planes), ndoc);
    let pinv_p = inv_p.as_ref().map(|inv| build_pinv_for(&plus_planes, inv));
    let pinv_m = inv_m.as_ref().map(|inv| build_pinv_for(&minus_planes, inv));
    let pinv_s = inv_s.as_ref().map(|inv| build_pinv_for(&spare_planes, inv));

    out.push_str(&format!(
        "  AAᵀ F2 反転: B+={}, B−={}, B*={}\n",
        if pinv_p.is_some() { "✓" } else { "✗" },
        if pinv_m.is_some() { "✓" } else { "✗" },
        if pinv_s.is_some() { "✓" } else { "✗" },
    ));

    let vote_count = |q: usize, d: usize| -> i64 {
        // 各平面で vote の bit d が立っていれば +1
        let mut s = 0i64;
        if let Some(pi) = &pinv_p {
            if (vote_plane(pi, &docs[q].plus) >> d) & 1 == 1 {
                s += 1;
            }
        }
        if let Some(pi) = &pinv_m {
            if (vote_plane(pi, &docs[q].minus) >> d) & 1 == 1 {
                s += 1;
            }
        }
        if let Some(pi) = &pinv_s {
            if (vote_plane(pi, &docs[q].spare) >> d) & 1 == 1 {
                s += 1;
            }
        }
        s
    };

    let mut sc = vec![vec![0i64; ndoc]; ndoc];
    for q in 0..ndoc {
        for d in 0..ndoc {
            sc[q][d] = vote_count(q, d);
        }
    }
    let r1_c = recall_at_k(&sc, 1);
    let r3_c = recall_at_k(&sc, 3);

    // ─── E2E: A + B + λ·C (λ=10 で C 投票が tie-break を支配) ─
    let mut sabc = sab.clone();
    for q in 0..ndoc {
        for d in 0..ndoc {
            sabc[q][d] += 10 * sc[q][d];
        }
    }
    let r1_abc = recall_at_k(&sabc, 1);
    let r3_abc = recall_at_k(&sabc, 3);

    // ─── E176d 風 prune: cap=512 (各平面共通マスク) で再評価 ─
    let cap = 512usize;
    let mask_p = build_keep_mask_topcap(&plus_planes, cap);
    let mask_m = build_keep_mask_topcap(&minus_planes, cap);
    let mask_s = build_keep_mask_topcap(&spare_planes, cap);
    let docs_pr: Vec<PlaneTriple> = docs
        .iter()
        .map(|t| PlaneTriple {
            plus: apply_mask(&t.plus, &mask_p),
            minus: apply_mask(&t.minus, &mask_m),
            spare: apply_mask(&t.spare, &mask_s),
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

    // ─── Stage B 再ランク用候補数の効果 (情報用) ─
    // Stage A 上位 TOPK_STAGE_B のみで Stage B を再適用 → 簡易 2-stage retrieval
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

    // ─── 表出力 ───
    out.push_str(&format!(
        "\n  ┌─────────────────────────────────────┬──────────┬──────────┐\n"
    ));
    out.push_str("  │ ステージ                            │ recall@1 │ recall@3 │\n");
    out.push_str("  ├─────────────────────────────────────┼──────────┼──────────┤\n");
    let row = |out: &mut String, name: &str, r1: u32, r3: u32| {
        out.push_str(&format!(
            "  │ {:<35} │ {:>4} /{:<3} │ {:>4} /{:<3} │\n",
            name, r1, ndoc, r3, ndoc
        ));
    };
    row(out, "A: 符号付き AND (E175c 拡張)", r1_a, r3_a);
    row(out, "A+B: Spare マスク差を加点 (E172)", r1_ab, r3_ab);
    row(
        out,
        &format!("A→B 二段 (top-{} 再ランク)", TOPK_STAGE_B),
        r1_2s,
        r3_2s,
    );
    row(out, "C: 平面ごと F2 投票 (E176d 流)", r1_c, r3_c);
    row(out, "A+B+10·C: e2e 統合", r1_abc, r3_abc);
    row(out, "A on prune cap=512 (E176d 風)", r1_pr, r3_pr);
    out.push_str(&format!(
        "  └─────────────────────────────────────┴──────────┴──────────┘\n"
    ));

    // 自己整合チェック (sanity): 対角の sa[q][q] は最大であるべき (殆どの場合)
    let mut diag_top = 0u32;
    for q in 0..ndoc {
        let max = (0..ndoc).map(|d| sa[q][d]).max().unwrap_or(0);
        if sa[q][q] == max {
            diag_top += 1;
        }
    }
    out.push_str(&format!(
        "  sanity: diag(score_A) が行最大の比率 = {}/{}\n",
        diag_top, ndoc
    ));
}

fn corpus_label_and_text(name: &str) -> (String, String) {
    match name {
        "rust" => ("GitHubRust".to_string(), load_rust()),
        "mixture" => ("Mixture".to_string(), load_mixture()),
        _ => ("Law".to_string(), load_law()),
    }
}

fn main() {
    let corpus = env::var("BITRAG_CORPUS").unwrap_or_else(|_| "law".to_string());
    let (label, text) = corpus_label_and_text(&corpus);
    let chars: Vec<char> = text.chars().collect();

    let mut out = String::new();
    out.push_str("=== E206-OUT-START Sign2 多平面 bitRAG 統合パイプライン ===\n");
    out.push_str(&format!(
        "設定: N_GRAM={}, V={} bit, NDOC sweep={:?}, TOPK_B={}, 公理 A0 遵守\n",
        N_GRAM, V, NDOC_SWEEP, TOPK_STAGE_B
    ));
    out.push_str(&format!(
        "コーパス: {} (env BITRAG_CORPUS={}), chars={}\n",
        label,
        corpus,
        chars.len()
    ));
    out.push_str(
        "目的: Sign2 (+/−/*) 3 平面分離 + 符号付き AND (E175c) + Spare マスク差 (E172)\n      + F2 平面投票 (E176d) を統合し、単一平面 bitRAG を超える recall@1/@3\n      が得られるかを検証する。\n",
    );

    for &n in &NDOC_SWEEP {
        run_case(&label, n, &chars, &mut out);
    }

    out.push_str("\n=== E206-OUT-END ===\n");

    fs::create_dir_all("results").ok();
    let path = format!("results/sign2_multiplane_{}.txt", corpus);
    fs::write(&path, &out).expect("write results");
    print!("{}", out);
    eprintln!("OK: {}", path);
}
