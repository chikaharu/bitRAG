// 実験No.13: 仮想トークン空間
//
// Gv(α) の中で W 側 gram と E 側 gram が初めて「共起」した瞬間、
// 現実のどの文書にも存在しない gram 対 (g_w, g_e) = 仮想トークン対 が誕生する。
//
// 定義:
//   Gi_only = Gi - Gj  (W アンカー固有 gram)
//   Gj_only = Gj - Gi  (E アンカー固有 gram)
//   virtual_pair(g_w, g_e) = g_w ∈ Gv ∩ Gi_only
//                            ∧ g_e ∈ Gv ∩ Gj_only
//                            ∧ ∄ D_i : g_w ∈ D_i ∧ g_e ∈ D_i
//
// つまり「西遊記の文脈」と「後悔・失恋の文脈」が
// 単一の仮想文書 Gv の中でだけ共起している gram 対。
//
// 測定:
//   1. 各 α での |virtual_pairs(α)| → 仮想トークン空間の肥大化
//   2. 仮想トークン対の誕生 α（初めて共起する α）
//   3. 高 IDF×IDF の仮想トークン対 = 意味的に強い組み合わせ
//   4. 仮想トークン空間 vs. 実トークン空間の比較

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

fn interpolate(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
               alpha: f64, idf: &HashMap<String, f64>) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let mut sym: Vec<(&String, f64)> = gi.symmetric_difference(gj)
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let k = ((sym.len() as f64 * alpha) as usize).max(if alpha > 0.0 { 1 } else { 0 });
    let mut gv = inter;
    for (g, _) in sym.iter().take(k) { gv.insert((*g).clone()); }
    gv
}

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);

    // アンカー gram 集合
    let gi = gram_set("子供の時の愛読書は「西遊記」が第一であった。比喩談としてこれほどの傑作は、西洋には一つもないと思ふ。");
    let gj = gram_set("そこで金花は今更のやうに、彼女の軽率を後悔しながら、涼しい視線を外へ転じて、仕方なく更にきつぱりと、もう一度頭を振つて見せた。");

    let gi_only: BTreeSet<&String> = gi.difference(&gj).collect();
    let gj_only: BTreeSet<&String> = gj.difference(&gi).collect();

    println!("=== 実験No.13: 仮想トークン空間 ===");
    println!();
    println!("|Gi_only|={}  |Gj_only|={}  最大仮想対候補数={}",
        gi_only.len(), gj_only.len(), gi_only.len() * gj_only.len());
    println!();

    // ── 転置インデックスで「共通文書」チェック ──────────────────
    let mut inv: HashMap<&str, HashSet<usize>> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        for g in gl { inv.entry(g.as_str()).or_default().insert(i); }
    }

    // 仮想対かどうかを判定: ∄ D s.t. g_w ∈ D ∧ g_e ∈ D
    let is_virtual = |g_w: &str, g_e: &str| -> bool {
        let dw = inv.get(g_w);
        let de = inv.get(g_e);
        match (dw, de) {
            (Some(a), Some(b)) => a.is_disjoint(b),
            _ => true,
        }
    };

    // 全仮想対の事前計算（gi_only × gj_only の中で）
    let all_virtual_pairs: Vec<(&String, &String, f64)> = {
        let mut v = Vec::new();
        for gw in gi_only.iter() {
            for ge in gj_only.iter() {
                if is_virtual(gw.as_str(), ge.as_str()) {
                    let score = idf.get(*gw).unwrap_or(&1.0) * idf.get(*ge).unwrap_or(&1.0);
                    v.push((*gw, *ge, score));
                }
            }
        }
        v
    };

    println!("[全仮想トークン対の統計]");
    println!("  gi_only × gj_only の候補: {}",  gi_only.len() * gj_only.len());
    println!("  うち仮想対（共起なし）:    {}  ({:.1}%)",
        all_virtual_pairs.len(),
        all_virtual_pairs.len() as f64 / (gi_only.len() * gj_only.len()) as f64 * 100.0);
    println!("  実世界共起ペア:            {}  ({:.1}%)",
        gi_only.len() * gj_only.len() - all_virtual_pairs.len(),
        (gi_only.len() * gj_only.len() - all_virtual_pairs.len()) as f64
            / (gi_only.len() * gj_only.len()) as f64 * 100.0);
    println!();

    // 高 IDF×IDF の仮想トークン対トップ20
    let mut top_virt = all_virtual_pairs.clone();
    top_virt.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    println!("[意味的に強い仮想トークン対 TOP20  (IDF_w × IDF_e)]");
    println!("  W側gram(IDF)  ×  E側gram(IDF)  →  score");
    println!("  ──────────────────────────────────────────────────");
    for (gw, ge, s) in top_virt.iter().take(20) {
        let iw = idf.get(*gw).unwrap_or(&0.0);
        let ie = idf.get(*ge).unwrap_or(&0.0);
        println!("  「{}」({:.2}) × 「{}」({:.2})  → {:.2}", gw, iw, ge, ie, s);
    }
    println!();

    // ── α 掃引: Gv に含まれる仮想トークン対の増加 ────────────────
    let steps: Vec<f64> = (0..=50).map(|i| i as f64 * 0.02).collect();

    let mut vtok_counts: Vec<usize> = Vec::new();
    let mut gv_w_counts: Vec<usize> = Vec::new();
    let mut gv_e_counts: Vec<usize> = Vec::new();
    let mut gv_sizes: Vec<usize> = Vec::new();

    // 各仮想対の誕生 α を記録
    // key = (gw, ge), value = birth_alpha
    let mut birth_alpha: HashMap<(&String, &String), f64> = HashMap::new();

    for &alpha in &steps {
        let gv = interpolate(&gi, &gj, alpha, &idf);
        let gv_w: HashSet<&String> = gi_only.iter().filter(|g| gv.contains(g.as_str())).cloned().collect();
        let gv_e: HashSet<&String> = gj_only.iter().filter(|g| gv.contains(g.as_str())).cloned().collect();

        // この α での仮想トークン対の数を数える
        let mut count = 0usize;
        for gw in &gv_w {
            for ge in &gv_e {
                if is_virtual(gw.as_str(), ge.as_str()) {
                    count += 1;
                    birth_alpha.entry((*gw, *ge)).or_insert(alpha);
                }
            }
        }
        vtok_counts.push(count);
        gv_w_counts.push(gv_w.len());
        gv_e_counts.push(gv_e.len());
        gv_sizes.push(gv.len());
    }

    println!("[仮想トークン空間の肥大化曲線]");
    println!();
    println!("  α      |Gv|  Gv_W  Gv_E  |VT(α)|  VT増分  累積率");
    println!("  ────────────────────────────────────────────────────");
    let max_vt = *vtok_counts.iter().max().unwrap_or(&1) as f64;
    let mut prev_vt = 0usize;
    for (idx, &alpha) in steps.iter().enumerate() {
        let vt = vtok_counts[idx];
        let delta = vt as i64 - prev_vt as i64;
        let pct = vt as f64 / all_virtual_pairs.len() as f64 * 100.0;
        let bar_len = (vt as f64 / max_vt * 30.0) as usize;
        let bar: String = "▓".repeat(bar_len);
        if delta != 0 || idx % 5 == 0 {
            println!("  {:.2}  {:4}  {:4}  {:4}  {:7}  {:+6}  {:5.1}%  {}",
                alpha, gv_sizes[idx], gv_w_counts[idx], gv_e_counts[idx],
                vt, delta, pct, bar);
        }
        prev_vt = vt;
    }
    println!();

    // ── 仮想トークン対の誕生順 ──────────────────────────────────
    println!("[仮想トークン誕生ランキング（誕生α順、上位30件）]");
    let mut births: Vec<(f64, &String, &String, f64)> = birth_alpha.iter()
        .map(|((gw, ge), &a)| {
            let s = idf.get(*gw).unwrap_or(&1.0) * idf.get(*ge).unwrap_or(&1.0);
            (a, *gw, *ge, s)
        })
        .collect();
    births.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap()
        .then(b.3.partial_cmp(&a.3).unwrap()));
    println!("  birth_α  W側gram  ×  E側gram  (IDF積)");
    println!("  ─────────────────────────────────────────────");
    for (alpha, gw, ge, s) in births.iter().take(30) {
        println!("  α={:.2}  「{}」 × 「{}」  ({:.2})", alpha, gw, ge, s);
    }
    println!();

    // ── 仮想トークン空間の位相変化 ──────────────────────────────
    println!("[仮想トークン空間の位相変化]");
    println!();
    // birth_alpha のヒストグラム
    let mut hist: HashMap<u32, usize> = HashMap::new();
    for (_, _, _, _) in &births {
        // already collected
    }
    for (a, _, _, _) in &births {
        let bucket = (*a * 50.0) as u32;
        *hist.entry(bucket).or_default() += 1;
    }
    let mut hist_vec: Vec<(f64, usize)> = hist.iter()
        .map(|(&b, &c)| (b as f64 * 0.02, c))
        .collect();
    hist_vec.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    println!("  α区間  新生仮想トークン対数  バー");
    println!("  ───────────────────────────────────────────");
    let hist_max = hist_vec.iter().map(|(_, c)| *c).max().unwrap_or(1) as f64;
    for (a, c) in &hist_vec {
        let bar_len = (*c as f64 / hist_max * 40.0) as usize;
        let bar: String = "█".repeat(bar_len);
        println!("  α={:.2}  {:5}  {}", a, c, bar);
    }
    println!();

    // ── 最終サマリ ──────────────────────────────────────────────
    let vt_at_half = vtok_counts[steps.iter().position(|&a| (a-0.50).abs() < 0.001).unwrap_or(25)];
    let vt_at_max  = *vtok_counts.last().unwrap_or(&0);

    println!("[統計サマリ]");
    println!("  仮想トークン対の総数（最大）: {}", all_virtual_pairs.len());
    println!("  α=0.00 時点での活性仮想対:   {}  ({:.1}%)",
        vtok_counts[0], vtok_counts[0] as f64 / all_virtual_pairs.len() as f64 * 100.0);
    println!("  α=0.50 時点での活性仮想対:   {}  ({:.1}%)",
        vt_at_half, vt_at_half as f64 / all_virtual_pairs.len() as f64 * 100.0);
    println!("  α=1.00 時点での活性仮想対:   {}  ({:.1}%)",
        vt_at_max, vt_at_max as f64 / all_virtual_pairs.len() as f64 * 100.0);

    // 誕生α の四分位
    let mut birth_alphas: Vec<f64> = births.iter().map(|(a,_,_,_)| *a).collect();
    birth_alphas.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if !birth_alphas.is_empty() {
        let n = birth_alphas.len();
        println!("  誕生α 中央値:               {:.2}", birth_alphas[n/2]);
        println!("  誕生α 四分位 [25%,75%]:    [{:.2}, {:.2}]",
            birth_alphas[n/4], birth_alphas[n*3/4]);
        println!("  最初の誕生 α:              {:.2}", birth_alphas[0]);
        println!("  最後の誕生 α:              {:.2}", birth_alphas[n-1]);
    }

    println!();
    println!("[実トークン空間との比較]");
    let real_vocab_count: usize = {
        let mut s = BTreeSet::new();
        for gl in &gram_lists { for g in gl { s.insert(g.as_str()); } }
        s.len()
    };
    println!("  コーパス実語彙数:     {}", real_vocab_count);
    println!("  W固有gram数:          {} (実語彙の{:.1}%)", gi_only.len(),
        gi_only.len() as f64 / real_vocab_count as f64 * 100.0);
    println!("  E固有gram数:          {} (実語彙の{:.1}%)", gj_only.len(),
        gj_only.len() as f64 / real_vocab_count as f64 * 100.0);
    println!("  仮想トークン対総数:   {}", all_virtual_pairs.len());
    println!("  仮想対/実語彙比:      {:.2}x", all_virtual_pairs.len() as f64 / real_vocab_count as f64);
}
