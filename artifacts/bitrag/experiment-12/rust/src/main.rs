// 実験No.12: 虚構挿入による意味空間の肥大化
//
// アンカー W (西遊記) と E (後悔・失恋) を固定し、
// α を 0.00 → 1.00 で掃引。
// 各 α で Gv を生成し、スコア > 0 になった瞬間を
// その文書の「虚構挿入点」として記録。
// 空間サイズ |Gv| と到達可能文書数 |R(α)| を追跡し
// 意味空間の肥大化を示す。

use std::collections::{BTreeSet, HashMap};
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
               alpha: f64, idf: &HashMap<String, f64>)
    -> BTreeSet<String>
{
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

fn score_doc(gv: &BTreeSet<String>, di: &BTreeSet<String>,
             idf: &HashMap<String, f64>) -> f64 {
    gv.intersection(di).map(|g| idf.get(g).copied().unwrap_or(0.0)).sum()
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n_docs = texts.len();

    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);

    // アンカー固定
    let gi = gram_set("子供の時の愛読書は「西遊記」が第一であった。比喩談としてこれほどの傑作は、西洋には一つもないと思ふ。");
    let gj = gram_set("そこで金花は今更のやうに、彼女の軽率を後悔しながら、涼しい視線を外へ転じて、仕方なく更にきつぱりと、もう一度頭を振つて見せた。");

    println!("=== 実験No.12: 虚構挿入による意味空間の肥大化 ===");
    println!();
    println!("|Gi|={} |Gj|={} |Gi∩Gj|={} |Gi△Gj|={}",
        gi.len(), gj.len(),
        gi.intersection(&gj).count(),
        gi.symmetric_difference(&gj).count());
    println!();

    // α 掃引: 0.00 〜 1.00 を 0.02 刻み
    let steps: Vec<f64> = (0..=50).map(|i| i as f64 * 0.02).collect();

    // 各文書の虚構挿入点 (最初にscore > 0 になった α)
    let mut insertion_alpha: Vec<Option<f64>> = vec![None; n_docs];
    // α ごとのデータ
    let mut gv_sizes: Vec<usize> = Vec::new();
    let mut reachable_counts: Vec<usize> = Vec::new();
    // 各 α で新たに挿入された文書
    let mut new_insertions: Vec<Vec<usize>> = Vec::new();

    for &alpha in &steps {
        let gv = interpolate(&gi, &gj, alpha, &idf);
        let gv_size = gv.len();
        let mut newly_inserted: Vec<usize> = Vec::new();

        for (i, gl) in gram_lists.iter().enumerate() {
            if insertion_alpha[i].is_some() { continue; }
            let s = score_doc(&gv, gl, &idf);
            if s > 0.0 {
                insertion_alpha[i] = Some(alpha);
                newly_inserted.push(i);
            }
        }

        let reachable = insertion_alpha.iter().filter(|x| x.is_some()).count();
        gv_sizes.push(gv_size);
        reachable_counts.push(reachable);
        new_insertions.push(newly_inserted);
    }

    // ── 肥大化曲線 ────────────────────────────────────────
    println!("[意味空間の肥大化曲線]");
    println!();
    println!("  α      |Gv|  |R(α)|  新挿入  累積率");
    println!("  ─────────────────────────────────────");
    let bar_max = 40usize;
    for (idx, &alpha) in steps.iter().enumerate() {
        let gv_s = gv_sizes[idx];
        let reach = reachable_counts[idx];
        let new_n = new_insertions[idx].len();
        let pct = reach as f64 / n_docs as f64 * 100.0;
        let bar_len = (pct / 100.0 * bar_max as f64) as usize;
        let bar: String = "█".repeat(bar_len);
        if new_n > 0 || idx % 5 == 0 {
            println!("  {:.2}  {:4}  {:5}  {:+5}   {:5.1}%  {}",
                alpha, gv_s, reach, new_n, pct, bar);
        }
    }
    println!();

    // ── 虚構挿入点ランキング ───────────────────────────────
    println!("[虚構挿入点ランキング — 最初に挿入された順]");
    println!();
    let mut insertion_order: Vec<(f64, usize)> = insertion_alpha.iter()
        .enumerate()
        .filter_map(|(i, a)| a.map(|alpha| (alpha, i)))
        .collect();
    insertion_order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));

    println!("  α_ins  文書");
    println!("  ─────────────────────────────────────────────────────");
    for (alpha, i) in &insertion_order {
        // アンカー自身は目印付き
        let label = if *alpha <= 0.02 { " ★" } else { "  " };
        println!("  {:.2}{}  {}", alpha, label, shorten(texts[*i], 50));
    }

    // 未到達文書
    let unreachable: Vec<usize> = (0..n_docs)
        .filter(|&i| insertion_alpha[i].is_none())
        .collect();
    if !unreachable.is_empty() {
        println!();
        println!("[α=1.0 でも未到達: {} 文]", unreachable.len());
        for i in &unreachable {
            println!("  × {}", shorten(texts[*i], 55));
        }
    }

    // ── 各 α での新規挿入リスト ───────────────────────────
    println!();
    println!("[α 別の虚構挿入イベント（新規挿入がある α のみ）]");
    println!();
    for (idx, &alpha) in steps.iter().enumerate() {
        let newly = &new_insertions[idx];
        if newly.is_empty() { continue; }
        let gv_s = gv_sizes[idx];
        println!("  α={:.2}  |Gv|={}  新規+{}:",
            alpha, gv_s, newly.len());
        for &i in newly {
            let s = {
                let gv = interpolate(&gi, &gj, alpha, &idf);
                score_doc(&gv, &gram_lists[i], &idf)
            };
            println!("    [{:.2}] {}", s, shorten(texts[i], 55));
        }
    }

    // ── 統計サマリ ────────────────────────────────────────
    println!();
    println!("[統計サマリ]");
    println!("  コーパス文書数:   {}", n_docs);
    println!("  α=0.0 で到達:     {}",
        reachable_counts[0]);
    println!("  α=0.5 で到達:     {}",
        reachable_counts[steps.iter().position(|&a| (a-0.5).abs() < 0.001).unwrap_or(25)]);
    println!("  α=1.0 で到達:     {}",
        reachable_counts.last().unwrap_or(&0));
    println!("  最大 |Gv|:        {}  (α=1.0)",
        gv_sizes.last().unwrap_or(&0));
    println!("  Gv 拡張倍率:      {:.1}x  (α=0→1)",
        *gv_sizes.last().unwrap_or(&1) as f64 / gv_sizes[0].max(1) as f64);
    // 最も多く挿入が起きた α
    let (peak_idx, peak_vec) = new_insertions.iter().enumerate()
        .max_by_key(|(_, v)| v.len()).unwrap();
    println!("  最大挿入イベント: α={:.2} で {} 文同時挿入",
        steps[peak_idx], peak_vec.len());
}
