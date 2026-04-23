// E206: 勝者セグメントの構造特徴 (pop_doc / unique_bits / ham_max / pop_bhat) を
//        整数線形モデルで一般 NDOC の gap に外挿する予測式
//
// 背景:
//   E204 で 4 特徴 (+ gap) は rotate 不変 (= セグメント内容のみで決まる)
//   ことを確認済み。本実験では学習用 (Rust NDOC=16, Mix NDOC=32) の
//   per-orig 特徴と gap を結合し、整数線形回帰で gap を最も説明する
//   係数を求めて、未学習 NDOC (Rust NDOC=8,32, Mix NDOC=20) で
//   予測 gap と実測 gap を比較する。
//
// 公理 A0: f32/f64 不使用。i64/u64/u32/usize/i128 のみ。
// 出力: results/gap_prediction_formula.txt (ASCII)
//
// 学習方式:
//   coordinate descent over integer coefficients (a,b,c,d,e):
//     pred_i = a*pop_doc_i + b*unique_i + c*ham_max_i + d*pop_bhat_i + e
//   損失は L1 (sum |gap_i - pred_i|)。
//   各座標 j の更新では、現状の他成分残差 r_i に対し
//   候補 c_j ∈ { round(r_i / x_ij) | x_ij != 0 } を全列挙して L1 最小値を選ぶ。
//   intercept は残差中央値の整数丸め。
//   特徴のスケール差を吸収するため、特徴ごとに固定の整数 D_j (= 学習集合の
//   max(|x_ij|)) で割った縮約特徴 x'_ij = x_ij / D_j を内部で使い、
//   得た係数 c_j' を最終的に c_j = c_j' / D_j (整数比) として表示する。
//   実装は最終予測時も整数のみで pred = sum( c_j' * x_ij div D_j ) + e と評価する。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64; // 65536 bit

type Bitmap = [u64; WORDS];

// ── ビット操作 ─────────────────────────────────────────────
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

// ── F2 線形代数 (E182/E203/E204 と同一) ────────────────────
type Row = u64;
type Mat = Vec<Row>;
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
fn build_aat_f2(docs: &[Bitmap], ndoc: usize) -> Mat {
    let mut m: Mat = vec![0u64; ndoc];
    for i in 0..ndoc {
        let mut row = 0u64;
        for j in 0..ndoc {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u64 << j;
            }
        }
        m[i] = row;
    }
    m
}
fn build_pinv_f2(docs: &[Bitmap], inv_aat: &Mat, ndoc: usize) -> Vec<u64> {
    let mut out = vec![0u64; V];
    for i in 0..ndoc {
        let row_i = inv_aat[i];
        let bm = &docs[i];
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

// ── 特徴抽出 ──────────────────────────────────────────────
#[derive(Clone, Debug)]
struct Sample {
    g: usize,
    pop_doc: i64,
    unique_bits: i64,
    ham_max: i64,
    pop_bhat: i64,
    gap: i64,
}

fn extract_features(_label: &str, ndoc: usize, text: &str) -> Vec<Sample> {
    let chars: Vec<char> = text.chars().collect();
    let seg_w = chars.len() / ndoc;
    let total = ndoc * seg_w;
    let trimmed = &chars[..total];
    let docs: Vec<Bitmap> = (0..ndoc)
        .map(|i| build_bitmap(&trimmed[i * seg_w..(i + 1) * seg_w]))
        .collect();

    let aat = build_aat_f2(&docs, ndoc);
    let inv_opt = mat_inv_f2(&aat, ndoc);
    let singular = inv_opt.is_none();
    let mut out = Vec::new();
    if singular {
        // 特異な場合は gap が定義できないので空で返す
        return out;
    }
    let inv = inv_opt.unwrap();
    let pinv = build_pinv_f2(&docs, &inv, ndoc);

    let mut union_others: Vec<Bitmap> = vec![[0u64; WORDS]; ndoc];
    for g in 0..ndoc {
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            for w in 0..WORDS {
                union_others[g][w] |= docs[j][w];
            }
        }
    }
    for g in 0..ndoc {
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let pop_bhat = pop_bm(&bhat) as i64;
        let qvec: Vec<i64> = (0..ndoc).map(|i| and_pop(&docs[i], &bhat) as i64).collect();
        let qg = qvec[g];
        let mut qmax_other = i64::MIN;
        for j in 0..ndoc {
            if j != g && qvec[j] > qmax_other {
                qmax_other = qvec[j];
            }
        }
        let gap = qg - qmax_other;
        let pop_doc = pop_bm(&docs[g]) as i64;
        let mut uniq: i64 = 0;
        for w in 0..WORDS {
            uniq += (docs[g][w] & !union_others[g][w]).count_ones() as i64;
        }
        let mut hmax: i64 = 0;
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            let h = xor_pop(&docs[g], &docs[j]) as i64;
            if h > hmax {
                hmax = h;
            }
        }
        out.push(Sample {
            g,
            pop_doc,
            unique_bits: uniq,
            ham_max: hmax,
            pop_bhat,
            gap,
        });
    }
    out
}

// ── 整数線形モデル (coordinate descent, L1) ─────────────────
//
// pred_i = sum_j ( c_j * x_ij div d_j ) + e   (整数演算のみ)
// 特徴は 4 個。スケール正規化のため d_j = 学習集合 max(|x_ij|) を採用。

fn round_div(num: i64, den: i64) -> i64 {
    // 銀行家ではない普通の四捨五入 (away from zero)
    if den == 0 {
        return 0;
    }
    let sign = if (num < 0) ^ (den < 0) { -1 } else { 1 };
    let n = num.abs();
    let d = den.abs();
    sign * ((n + d / 2) / d)
}

fn predict(c: &[i64; 4], d: &[i64; 4], e: i64, x: &[i64; 4]) -> i64 {
    let mut s = e;
    for j in 0..4 {
        // c_j * x_j を d_j で割る (round)
        s += round_div(c[j] * x[j], d[j]);
    }
    s
}

fn l1_loss(c: &[i64; 4], d: &[i64; 4], e: i64, samples: &[Sample]) -> i64 {
    let mut s: i64 = 0;
    for sm in samples {
        let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
        let p = predict(c, d, e, &x);
        s += (sm.gap - p).abs();
    }
    s
}

fn integer_median(vals: &mut Vec<i64>) -> i64 {
    if vals.is_empty() {
        return 0;
    }
    vals.sort();
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        // 偶数個: 上下中央値の整数平均 (床)
        let a = vals[n / 2 - 1];
        let b = vals[n / 2];
        // (a+b) を 2 で割る (round half toward zero)
        if a + b >= 0 {
            (a + b) / 2
        } else {
            -((-(a + b)) / 2)
        }
    }
}

fn fit_int_linear(samples: &[Sample], iters: usize) -> ([i64; 4], [i64; 4], i64) {
    // d_j = max(|x_ij|), 0 のときは 1
    let mut d = [1i64; 4];
    for sm in samples {
        let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
        for j in 0..4 {
            if x[j].abs() > d[j] {
                d[j] = x[j].abs();
            }
        }
    }
    for j in 0..4 {
        if d[j] == 0 {
            d[j] = 1;
        }
    }
    let mut c = [0i64; 4];
    let mut e: i64 = {
        let mut v: Vec<i64> = samples.iter().map(|s| s.gap).collect();
        integer_median(&mut v)
    };
    for _ in 0..iters {
        for j in 0..4 {
            // 残差 r_i = gap_i - (sum_{k!=j} round_div(c_k * x_ik, d_k)) - e
            let mut residuals: Vec<(i64, i64)> = Vec::with_capacity(samples.len());
            for sm in samples {
                let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
                let mut other = e;
                for k in 0..4 {
                    if k != j {
                        other += round_div(c[k] * x[k], d[k]);
                    }
                }
                let r = sm.gap - other; // r_i ≈ round_div(c_j * x_ij, d_j)
                residuals.push((r, x[j]));
            }
            // 候補 c_j: 0, 現状, round(r_i * d[j] / x_ij) for x != 0
            let mut cands: Vec<i64> = Vec::new();
            cands.push(0);
            cands.push(c[j]);
            for &(r, xj) in &residuals {
                if xj != 0 {
                    let cand = round_div(r * d[j], xj);
                    cands.push(cand);
                    cands.push(cand + 1);
                    cands.push(cand - 1);
                }
            }
            cands.sort();
            cands.dedup();
            // 評価
            let mut best = c[j];
            let mut best_loss = i64::MAX;
            for &cand in &cands {
                let mut loss: i64 = 0;
                for &(r, xj) in &residuals {
                    let p = round_div(cand * xj, d[j]);
                    loss += (r - p).abs();
                }
                if loss < best_loss {
                    best_loss = loss;
                    best = cand;
                }
            }
            c[j] = best;
        }
        // intercept 更新 = 残差中央値
        let mut resids: Vec<i64> = samples
            .iter()
            .map(|sm| {
                let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
                let mut p: i64 = 0;
                for k in 0..4 {
                    p += round_div(c[k] * x[k], d[k]);
                }
                sm.gap - p
            })
            .collect();
        e = integer_median(&mut resids);
    }
    (c, d, e)
}

// ── コーパス (E182/E204 と同一) ────────────────────────────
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
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}

fn main() {
    let mut out = String::new();
    out.push_str("=== E206-OUT-START 整数線形 gap 予測式の学習と外挿検証 ===\n");
    out.push_str(&format!(
        "設定: N_GRAM={}, V={} bit, 公理 A0 遵守 (整数のみ)\n",
        N_GRAM, V
    ));
    out.push_str(
        "特徴: x1=pop_doc, x2=unique_bits, x3=ham_max, x4=pop_b̂\n\
         モデル: gap ≈ round( c1*x1/D1 + c2*x2/D2 + c3*x3/D3 + c4*x4/D4 ) + e\n\
         学習: coordinate descent + L1 損失 (整数係数, 整数除算)\n",
    );

    out.push_str("\n[1] 特徴抽出 (k=0 のみ; E204 で rotate 不変を確認済)\n");
    let rust_text = load_rust();
    let law_mix_text = load_mixture();

    let cases: Vec<(&str, usize, &str)> = vec![
        ("RustN8", 8, rust_text.as_str()),
        ("RustN16", 16, rust_text.as_str()),
        ("RustN32", 32, rust_text.as_str()),
        ("MixN20", 20, law_mix_text.as_str()),
        ("MixN32", 32, law_mix_text.as_str()),
    ];
    let mut all: Vec<(String, Vec<Sample>)> = Vec::new();
    for (name, ndoc, text) in &cases {
        let s = extract_features(name, *ndoc, text);
        out.push_str(&format!(
            "  {:8} ndoc={:3}  samples={}  ({})\n",
            name,
            ndoc,
            s.len(),
            if s.is_empty() {
                "AAᵀ_F2 特異 → 除外"
            } else {
                "OK"
            }
        ));
        all.push((name.to_string(), s));
    }

    // 学習集合 = RustN16 + MixN32
    let train_names = ["RustN16", "MixN32"];
    let mut train: Vec<Sample> = Vec::new();
    for (name, s) in &all {
        if train_names.contains(&name.as_str()) {
            train.extend(s.iter().cloned());
        }
    }
    out.push_str(&format!(
        "\n[2] 学習集合: {:?}, 合計 {} サンプル\n",
        train_names,
        train.len()
    ));

    if train.is_empty() {
        out.push_str("  学習集合が空 → 終了\n");
        out.push_str("\n=== E206-OUT-END ===\n");
        fs::create_dir_all("results").ok();
        fs::write("results/gap_prediction_formula.txt", &out).expect("write results");
        print!("{}", out);
        return;
    }

    let (c, d, e) = fit_int_linear(&train, 30);
    out.push_str("\n[3] 学習済 整数線形モデル\n");
    out.push_str(&format!(
        "  D = (D1,D2,D3,D4) = ({}, {}, {}, {})  (= 各特徴の学習集合 max|x|)\n",
        d[0], d[1], d[2], d[3]
    ));
    out.push_str(&format!(
        "  c = (c1,c2,c3,c4) = ({}, {}, {}, {})\n",
        c[0], c[1], c[2], c[3]
    ));
    out.push_str(&format!("  intercept e = {}\n", e));
    out.push_str(&format!(
        "  式: gap_pred = round({}*pop_doc/{}) + round({}*unique/{}) + round({}*ham_max/{}) + round({}*pop_b̂/{}) + ({})\n",
        c[0], d[0], c[1], d[1], c[2], d[2], c[3], d[3], e
    ));
    let train_l1 = l1_loss(&c, &d, e, &train);
    out.push_str(&format!(
        "  学習 L1 = {}  ({} サンプル, MAE_int = {})\n",
        train_l1,
        train.len(),
        train_l1 / train.len() as i64
    ));

    // ── 4) per-case 予測 vs 実測 ──
    out.push_str("\n[4] per-case 予測 vs 実測 (* = 学習に含む)\n");
    out.push_str(
        "  case        n   sumGap  sumPred  sumAbsErr  MAE  maxAbsErr  signMatch  gap>0_actual  gap>0_pred\n",
    );
    for (name, s) in &all {
        if s.is_empty() {
            out.push_str(&format!("  {:10}  0   --       --        --         --   --         --         --        --\n", name));
            continue;
        }
        let is_train = train_names.contains(&name.as_str());
        let mut sum_gap: i64 = 0;
        let mut sum_pred: i64 = 0;
        let mut sum_abs: i64 = 0;
        let mut max_abs: i64 = 0;
        let mut sign_match: usize = 0;
        let mut gap_pos_act: usize = 0;
        let mut gap_pos_pred: usize = 0;
        for sm in s {
            let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
            let p = predict(&c, &d, e, &x);
            sum_gap += sm.gap;
            sum_pred += p;
            let er = (sm.gap - p).abs();
            sum_abs += er;
            if er > max_abs {
                max_abs = er;
            }
            let sg = sm.gap.signum();
            let sp = p.signum();
            if sg == sp {
                sign_match += 1;
            }
            if sm.gap > 0 {
                gap_pos_act += 1;
            }
            if p > 0 {
                gap_pos_pred += 1;
            }
        }
        let mark = if is_train { "*" } else { " " };
        out.push_str(&format!(
            "  {:10}{} {:3}  {:7} {:7}  {:8}   {:4}  {:8}    {:3}/{:3}    {:3}        {:3}\n",
            name,
            mark,
            s.len(),
            sum_gap,
            sum_pred,
            sum_abs,
            sum_abs / s.len() as i64,
            max_abs,
            sign_match,
            s.len(),
            gap_pos_act,
            gap_pos_pred
        ));
    }

    // ── 5) 詳細表 (per-orig 予測) ──
    out.push_str("\n[5] per-orig 予測詳細\n");
    for (name, s) in &all {
        if s.is_empty() {
            continue;
        }
        let is_train = train_names.contains(&name.as_str());
        out.push_str(&format!(
            "\n  ── {} {} ──\n",
            name,
            if is_train { "(TRAIN)" } else { "(TEST)" }
        ));
        out.push_str(
            "    g    pop_doc  unique  ham_max  pop_b̂   gap   pred  err\n",
        );
        for sm in s {
            let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
            let p = predict(&c, &d, e, &x);
            out.push_str(&format!(
                "    {:3}  {:6}   {:6}  {:6}   {:6}  {:5}  {:5}  {:4}\n",
                sm.g,
                sm.pop_doc,
                sm.unique_bits,
                sm.ham_max,
                sm.pop_bhat,
                sm.gap,
                p,
                sm.gap - p
            ));
        }
    }

    // ── 6) 考察 ──
    out.push_str("\n[6] 考察\n");
    let mut total_train_n: usize = 0;
    let mut total_test_n: usize = 0;
    let mut total_test_l1: i64 = 0;
    let mut total_test_signmatch: usize = 0;
    for (name, s) in &all {
        if s.is_empty() {
            continue;
        }
        let is_train = train_names.contains(&name.as_str());
        for sm in s {
            let x = [sm.pop_doc, sm.unique_bits, sm.ham_max, sm.pop_bhat];
            let p = predict(&c, &d, e, &x);
            if is_train {
                total_train_n += 1;
            } else {
                total_test_n += 1;
                total_test_l1 += (sm.gap - p).abs();
                if sm.gap.signum() == p.signum() {
                    total_test_signmatch += 1;
                }
            }
        }
    }
    out.push_str(&format!(
        "  学習サンプル数 = {}, テストサンプル数 = {}\n",
        total_train_n, total_test_n
    ));
    if total_test_n > 0 {
        out.push_str(&format!(
            "  未学習 NDOC 上での L1 合計 = {}, MAE = {}, sign 一致率 = {}/{}\n",
            total_test_l1,
            total_test_l1 / total_test_n as i64,
            total_test_signmatch,
            total_test_n
        ));
    }
    out.push_str(
        "  ・学習特徴は E204 で rotate 不変が確認済なので、本予測式は\n    『セグメント内容のみ』から gap を見積もる外挿器として機能する。\n\
         ・整数係数 (c_j / D_j) の符号と大きさが、E182 が候補とした\n    pop_doc / unique_bits / ham_max / pop_b̂ の中で gap への寄与の\n    向きと相対重要度を示す (D_j で正規化済)。\n\
         ・未学習 NDOC での MAE と sign 一致率が、絶対値予測 / 勝者判定の\n    どちらに有用かを切り分ける指標となる。\n",
    );

    out.push_str("\n=== E206-OUT-END ===\n");
    fs::create_dir_all("results").ok();
    fs::write("results/gap_prediction_formula.txt", &out).expect("write results");
    print!("{}", out);
}
