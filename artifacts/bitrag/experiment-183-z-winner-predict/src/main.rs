// E183: ℤ で勝つ g を整数重み線形モデルで予測
//
// 入力 (E182 経験則):
//   gap > 0 となる g は『pop(doc[g]) rank 1 かつ unique_bits rank 1』に強く偏る
//   (5 / 5 件で pop rank ≤ 3、4 / 5 件で unique rank 1)。
//
// モデル:
//   score(g) = w_pop * pop_doc[g] + w_uniq * unique[g] + w_ham * ham_max[g]
//   w_* ∈ ℤ 整数のみ。f32 / f64 不使用 (公理 A0)。
//   予測勝者 = argmax_g score(g)。
//
// 学習:
//   4 ケース (法律 NDOC=8, Rust NDOC=16, Mix NDOC=20, Mix NDOC=32) を
//   学習集合とし、(w_pop, w_uniq, w_ham) を格子探索で決定。
//   目的関数 (lex 順):
//     1) Σ_case top-1 hit (argmax の g が gap > 0 か)
//     2) Σ_case top-2 hit (top-2 g に gap > 0 g を含むか)
//     3) Σ_case true winner recall (= |{top-2} ∩ true_winners| / |true_winners|, 整数 比)
//
// 検証:
//   leave-one-out: 4 ケース 各々を抜いて 3 ケースで学習 → 抜いたケースで eval。
//
// 出力: results/z_winner_predict.txt

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;

type Bitmap = [u64; WORDS];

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
fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] ^ b[w]).count_ones();
    }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM {
        return b;
    }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
    }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n {
        return build_bitmap(&chars[start..end]);
    }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}

#[derive(Clone)]
struct DocInfo {
    bm: Bitmap,
}

fn build_docs(chars: &[char], ndoc: usize) -> Vec<DocInfo> {
    let n = chars.len();
    let seg_w = n / ndoc;
    (0..ndoc)
        .map(|i| {
            let s = i * seg_w;
            let elen = if i == ndoc - 1 { n - i * seg_w } else { seg_w };
            DocInfo {
                bm: build_bitmap_wrap(chars, s, s + elen),
            }
        })
        .collect()
}

// ── F2 NxN inverse / pinv ──
type Mat = Vec<u64>;
fn mat_id(ndoc: usize) -> Mat {
    (0..ndoc).map(|i| 1u64 << i).collect()
}
fn mat_inv_f2(a: &Mat, ndoc: usize) -> Option<Mat> {
    let mut m = a.clone();
    let mut inv = mat_id(ndoc);
    for col in 0..ndoc {
        let mut piv = None;
        for r in col..ndoc {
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
        for r in 0..ndoc {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}
fn build_aat_f2(docs: &[DocInfo], ndoc: usize) -> Mat {
    let mut m: Mat = vec![0u64; ndoc];
    for i in 0..ndoc {
        let mut row = 0u64;
        for j in 0..ndoc {
            if and_pop(&docs[i].bm, &docs[j].bm) & 1 == 1 {
                row |= 1u64 << j;
            }
        }
        m[i] = row;
    }
    m
}
fn build_pinv_f2(docs: &[DocInfo], inv_aat: &Mat, ndoc: usize) -> Vec<u64> {
    let mut out = vec![0u64; V];
    for i in 0..ndoc {
        let row_i = inv_aat[i];
        let bm = &docs[i].bm;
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

// ── per-g features + gap ──
#[derive(Clone)]
struct GFeat {
    g: usize,
    pop_doc: i64,
    unique_bits: i64,
    ham_max: i64,
    gap: i64,
}

fn analyze_case(text: &str, ndoc: usize) -> Vec<GFeat> {
    let chars: Vec<char> = text.chars().collect();
    let docs = build_docs(&chars, ndoc);
    let aat = build_aat_f2(&docs, ndoc);
    let inv = mat_inv_f2(&aat, ndoc).expect("AAᵀ singular");
    let pinv = build_pinv_f2(&docs, &inv, ndoc);

    let mut union_others: Vec<Bitmap> = vec![[0u64; WORDS]; ndoc];
    for g in 0..ndoc {
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            for w in 0..WORDS {
                union_others[g][w] |= docs[j].bm[w];
            }
        }
    }

    let mut rows = Vec::with_capacity(ndoc);
    for g in 0..ndoc {
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let qvec: Vec<i64> = (0..ndoc).map(|i| and_pop(&docs[i].bm, &bhat) as i64).collect();
        let qg = qvec[g];
        let mut qmax_other = i64::MIN;
        for j in 0..ndoc {
            if j != g && qvec[j] > qmax_other {
                qmax_other = qvec[j];
            }
        }
        let mut hmax = 0u32;
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            let h = xor_pop(&docs[g].bm, &docs[j].bm);
            if h > hmax {
                hmax = h;
            }
        }
        let mut unique = 0u32;
        for w in 0..WORDS {
            unique += (docs[g].bm[w] & !union_others[g][w]).count_ones();
        }
        rows.push(GFeat {
            g,
            pop_doc: pop_bm(&docs[g].bm) as i64,
            unique_bits: unique as i64,
            ham_max: hmax as i64,
            gap: qg - qmax_other,
        });
    }
    rows
}

// ── スコア / 評価 ──
#[inline]
fn score(f: &GFeat, w: (i64, i64, i64)) -> i64 {
    w.0 * f.pop_doc + w.1 * f.unique_bits + w.2 * f.ham_max
}

fn rank_top_k(rows: &[GFeat], w: (i64, i64, i64), k: usize) -> Vec<usize> {
    // 安定: 同点は g 昇順
    let mut idx: Vec<usize> = (0..rows.len()).collect();
    idx.sort_by(|&a, &b| {
        score(&rows[b], w)
            .cmp(&score(&rows[a], w))
            .then(a.cmp(&b))
    });
    idx.into_iter().take(k).collect()
}

fn true_winners(rows: &[GFeat]) -> Vec<usize> {
    rows.iter().filter(|r| r.gap > 0).map(|r| r.g).collect()
}

#[derive(Clone, Copy)]
struct CaseEval {
    top1_hit: u32,
    top2_hit: u32,
    recall_num: u32, // |pred_top2 ∩ winners|
    recall_den: u32, // |winners|
}

fn eval_case(rows: &[GFeat], w: (i64, i64, i64)) -> CaseEval {
    let winners = true_winners(rows);
    let top1 = rank_top_k(rows, w, 1);
    let top2 = rank_top_k(rows, w, 2);
    let in_w = |g: &usize| winners.iter().any(|x| x == g);
    let top1_hit = if winners.is_empty() {
        0
    } else if in_w(&top1[0]) {
        1
    } else {
        0
    };
    let top2_hit = if winners.is_empty() {
        0
    } else if top2.iter().any(in_w) {
        1
    } else {
        0
    };
    let mut recall_num = 0u32;
    for g in &top2 {
        if in_w(g) {
            recall_num += 1;
        }
    }
    CaseEval {
        top1_hit,
        top2_hit,
        recall_num,
        recall_den: winners.len() as u32,
    }
}

// 格子探索: 各重み ∈ [LO, HI]、目的は (Σ top1, Σ top2, Σ recall_num*1000/recall_den) 辞書順最大
const LO: i64 = -5;
const HI: i64 = 10;
fn grid_search(cases: &[Vec<GFeat>]) -> ((i64, i64, i64), (u32, u32, u32)) {
    let mut best_w = (0i64, 0i64, 0i64);
    let mut best_score = (0u32, 0u32, 0u32);
    for wp in LO..=HI {
        for wu in LO..=HI {
            for wh in LO..=HI {
                let w = (wp, wu, wh);
                let mut s1 = 0u32;
                let mut s2 = 0u32;
                let mut rn_x1000 = 0u32;
                for c in cases {
                    let e = eval_case(c, w);
                    s1 += e.top1_hit;
                    s2 += e.top2_hit;
                    if e.recall_den > 0 {
                        rn_x1000 += e.recall_num * 1000 / e.recall_den;
                    }
                }
                let cur = (s1, s2, rn_x1000);
                if cur > best_score {
                    best_score = cur;
                    best_w = w;
                }
            }
        }
    }
    (best_w, best_score)
}

// ── コーパス (E182 と完全同一) ──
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

fn main() {
    let mut out = String::new();
    out.push_str("=== E183-OUT-START ℤ で勝つ g を整数重み線形モデルで予測 ===\n");
    out.push_str(&format!(
        "設定: N_GRAM={}, V={} bit, 公理 A0 遵守 (i64 のみ)\n",
        N_GRAM, V
    ));
    out.push_str(&format!("格子探索範囲: 各 w ∈ [{}, {}]\n\n", LO, HI));

    let case_specs: Vec<(&str, usize, fn() -> String)> = vec![
        ("法律", 8, load_law),
        ("GitHubRust", 16, load_rust),
        ("Mixture", 20, load_mixture),
        ("Mixture", 32, load_mixture),
    ];

    eprintln!("[E183] feature 抽出開始 ({} ケース)", case_specs.len());
    let mut cases: Vec<Vec<GFeat>> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    for (lab, ndoc, loader) in &case_specs {
        eprintln!("  - {}/NDOC={} ロード中…", lab, ndoc);
        let text = loader();
        let rows = analyze_case(&text, *ndoc);
        labels.push(format!("{}/NDOC={}", lab, ndoc));
        cases.push(rows);
    }

    // 真の winner を出力
    out.push_str("[各ケース 真の winner (gap>0)]\n");
    for (i, rows) in cases.iter().enumerate() {
        let w = true_winners(rows);
        let winners_s: Vec<String> = w
            .iter()
            .map(|g| format!("g={} (gap={})", g, rows.iter().find(|r| r.g == *g).unwrap().gap))
            .collect();
        out.push_str(&format!(
            "  {:18}  N={:3}  winners=[{}]\n",
            labels[i],
            rows.len(),
            winners_s.join(", "),
        ));
    }

    // ── 学習 (4 ケース 全部) ──
    eprintln!("[E183] 全ケース学習 grid search");
    let (best_w, best_score) = grid_search(&cases);
    out.push_str(&format!(
        "\n══════ 学習: 4 ケース 全部 (in-sample) ══════\n",
    ));
    out.push_str(&format!(
        "  最良重み (w_pop, w_uniq, w_ham) = ({}, {}, {})\n",
        best_w.0, best_w.1, best_w.2
    ));
    out.push_str(&format!(
        "  目的関数 (Σtop1, Σtop2, Σrecall*1000) = ({}, {}, {})\n",
        best_score.0, best_score.1, best_score.2
    ));

    // in-sample 詳細表
    out.push_str("\n[in-sample 予測詳細]\n");
    out.push_str("  case                    winners                top-1     top-2          hit1 hit2 recall\n");
    for (i, rows) in cases.iter().enumerate() {
        let e = eval_case(rows, best_w);
        let top1 = rank_top_k(rows, best_w, 1);
        let top2 = rank_top_k(rows, best_w, 2);
        let winners = true_winners(rows);
        out.push_str(&format!(
            "  {:22}  {:20}  g={:<3}    g={},g={:<3}     {}    {}    {}/{}\n",
            labels[i],
            format!("{:?}", winners),
            top1[0],
            top2[0],
            top2[1],
            e.top1_hit,
            e.top2_hit,
            e.recall_num,
            e.recall_den,
        ));
    }

    // ── leave-one-out ──
    out.push_str("\n══════ leave-one-out 検証 ══════\n");
    out.push_str("  各ケースを 1 件抜き、残り 3 件で重みを再学習 → 抜いたケースで予測\n\n");
    out.push_str("  held-out                train_w           top-1 top-2 hit1 hit2 recall  precision(top2)\n");
    let mut sum_top1 = 0u32;
    let mut sum_top2 = 0u32;
    let mut sum_rn = 0u32;
    let mut sum_rd = 0u32;
    let mut sum_pn = 0u32; // recall_num
    let mut sum_pd = 0u32; // top-2 size = 2 per case
    for hold in 0..cases.len() {
        let train: Vec<Vec<GFeat>> =
            cases.iter().enumerate().filter(|(i, _)| *i != hold).map(|(_, c)| c.clone()).collect();
        let (tw, _) = grid_search(&train);
        let test = &cases[hold];
        let e = eval_case(test, tw);
        let top1 = rank_top_k(test, tw, 1);
        let top2 = rank_top_k(test, tw, 2);
        let prec_n = e.recall_num;
        let prec_d = top2.len() as u32;
        out.push_str(&format!(
            "  {:22}  ({:>3},{:>3},{:>3})    g={:<3}  g={},g={:<3}   {}    {}    {}/{}    {}/{}\n",
            labels[hold],
            tw.0, tw.1, tw.2,
            top1[0], top2[0], top2[1],
            e.top1_hit, e.top2_hit,
            e.recall_num, e.recall_den,
            prec_n, prec_d,
        ));
        sum_top1 += e.top1_hit;
        sum_top2 += e.top2_hit;
        sum_rn += e.recall_num;
        sum_rd += e.recall_den;
        sum_pn += prec_n;
        sum_pd += prec_d;
    }
    out.push_str(&format!(
        "\n  [LOO 集計] top-1 acc = {}/{}   top-2 acc = {}/{}   recall = {}/{}   precision(top2) = {}/{}\n",
        sum_top1, cases.len(), sum_top2, cases.len(), sum_rn, sum_rd, sum_pn, sum_pd,
    ));

    // ── 予測精度 ASCII 表 ──
    out.push_str("\n══════ 予測精度 ASCII 表 (in-sample / LOO) ══════\n");
    out.push_str(&format!(
        "  +------------------------+--------+--------+\n  | metric                 | in-sam | LOO    |\n  +------------------------+--------+--------+\n  | top-1 hit (cases)      | {:>3}/{:<2} | {:>3}/{:<2} |\n  | top-2 hit (cases)      | {:>3}/{:<2} | {:>3}/{:<2} |\n  | winner recall (g 件)   | {:>3}/{:<2} | {:>3}/{:<2} |\n  +------------------------+--------+--------+\n",
        best_score.0, cases.len(),
        sum_top1, cases.len(),
        best_score.1, cases.len(),
        sum_top2, cases.len(),
        // in-sample recall
        {
            let mut rn = 0u32;
            for c in &cases { let e = eval_case(c, best_w); rn += e.recall_num; }
            rn
        },
        {
            let mut rd = 0u32;
            for c in &cases { rd += true_winners(c).len() as u32; }
            rd
        },
        sum_rn, sum_rd,
    ));

    // ── 解釈メモ ──
    out.push_str("\n══════ 解釈 ══════\n");
    out.push_str(
        "1. 重みは整数のみで構成されており、推論コストは i64 加算 3 回 / g。\n   未知コーパスで A·b̂ を解く前に『どの g が ℤ で勝ちそうか』を事前に見積もれる。\n2. E182 の経験則 (pop_doc / unique 双方が rank 上位) と整合する重みが\n   選ばれているかは『学習: 4 ケース 全部』セクションの符号で確認可能。\n3. LOO で top-1 が下がっても top-2 まで広げれば多くのケースを覆えることが\n   ASCII 表で読み取れる。\n",
    );
    out.push_str("\n=== E183-OUT-END ===\n");

    fs::create_dir_all("results").ok();
    fs::write("results/z_winner_predict.txt", &out).expect("write results");
    print!("{}", out);
}
