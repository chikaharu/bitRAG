// 実験No.76: 複式簿記モデル — 挿入・削除・置換の3演算体系
//
// 複式簿記の比喩:
//   勘定科目 (Account) = IDF 四分位バケット
//     Q1 = 低IDF  (流動資産: 汎用 gram)
//     Q2 = 中低IDF
//     Q3 = 中高IDF
//     Q4 = 高IDF  (固定資産: 希少 gram)
//
//   借方 (Debit)  = 削除 (gram が Gv から出ていく)
//   貸方 (Credit) = 挿入 (gram が Gv に入ってくる)
//
//   演算:
//     挿入 (Ins): 貸方 += 1  (Gv が増える)
//     削除 (Del): 借方 += 1  (Gv が減る)
//     置換 (Rep): 同一科目で 借方 += 1, 貸方 += 1  (Gv サイズ不変)
//
//   保存則の強さ:
//     E74 (全体保存): Σ借方 == Σ貸方  (全科目合算)
//     E76 (科目保存): ∀Q: Σ借方_Q == Σ貸方_Q  (科目ごと)
//
// 測定: 置換パス vs E74パス vs 挿入のみ の gold 被覆率・到達速度

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write;

use plotters::prelude::*;

// ─────────────────────────────────────────────────────────────────
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const BUGGY_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const RESULTS:    &str = "artifacts/bitrag/experiment-76/results";

const PAIR_NAMES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ─────────────────────────────────────────────────────────────────
// 勘定科目 (IDF 四分位)
// ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Account { Q1, Q2, Q3, Q4 }

impl Account {
    fn label(self) -> &'static str {
        match self {
            Account::Q1 => "Q1-流動(低IDF)",
            Account::Q2 => "Q2-中低IDF",
            Account::Q3 => "Q3-中高IDF",
            Account::Q4 => "Q4-固定(高IDF)",
        }
    }
}

fn assign_account(idf_val: f64, q: &[f64; 3]) -> Account {
    if idf_val <= q[0]      { Account::Q1 }
    else if idf_val <= q[1] { Account::Q2 }
    else if idf_val <= q[2] { Account::Q3 }
    else                    { Account::Q4 }
}

fn idf_quartiles(idf: &HashMap<String, f64>) -> [f64; 3] {
    let mut vals: Vec<f64> = idf.values().cloned().collect();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = vals.len();
    [vals[n / 4], vals[n / 2], vals[n * 3 / 4]]
}

// ─────────────────────────────────────────────────────────────────
// gram
// ─────────────────────────────────────────────────────────────────

fn gram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                g.insert(ch[i..i + n].iter().collect::<String>());
            }
        }
    }
    g
}

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists { for g in gl { *df.entry(g.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

fn gold_coverage(gv: &BTreeSet<String>, gj: &BTreeSet<String>) -> f64 {
    if gj.is_empty() { return 0.0; }
    gv.intersection(gj).count() as f64 / gj.len() as f64
}

fn idf_of(g: &str, idf: &HashMap<String, f64>) -> f64 {
    idf.get(g).copied().unwrap_or(0.0)
}

// ─────────────────────────────────────────────────────────────────
// 仕訳エントリ
// ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Entry {
    Rep { from: String, to: String, account: Account },
    Ins { gram: String, account: Account },
    Del { gram: String, account: Account },
}

impl Entry {
    fn label(&self) -> String {
        match self {
            Entry::Rep { from, to, account } =>
                format!("置換[{}] 「{}」→「{}」", account.label(), &from[..from.len().min(6)], &to[..to.len().min(6)]),
            Entry::Ins { gram, account } =>
                format!("挿入[{}] 「{}」", account.label(), &gram[..gram.len().min(6)]),
            Entry::Del { gram, account } =>
                format!("削除[{}] 「{}」", account.label(), &gram[..gram.len().min(6)]),
        }
    }
    fn debit_account(&self) -> Option<Account> {
        match self {
            Entry::Rep { account, .. } => Some(*account),
            Entry::Del { account, .. } => Some(*account),
            Entry::Ins { .. } => None,
        }
    }
    fn credit_account(&self) -> Option<Account> {
        match self {
            Entry::Rep { account, .. } => Some(*account),
            Entry::Ins { account, .. } => Some(*account),
            Entry::Del { .. } => None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────
// 置換計画の生成 (科目スコープ保存)
// 同一科目内で gi_only gram と gj_only gram をペアリング
// 余剰 gram は科目外 = 挿入/削除のみ
// ─────────────────────────────────────────────────────────────────

struct Ledger {
    entries:      Vec<Entry>,
    // 科目残高 (debit - credit) per account → 科目保存なら全て 0
    balances:     HashMap<Account, i64>,
}

fn build_ledger(
    gi_only: &BTreeSet<String>,
    gj_only: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
    q: &[f64; 3],
) -> Ledger {
    // 科目ごとに分類
    let mut del_by_q: HashMap<Account, Vec<String>> = HashMap::new();
    let mut ins_by_q: HashMap<Account, Vec<String>> = HashMap::new();

    for g in gi_only {
        let acc = assign_account(idf_of(g, idf), q);
        del_by_q.entry(acc).or_default().push(g.clone());
    }
    for g in gj_only {
        let acc = assign_account(idf_of(g, idf), q);
        ins_by_q.entry(acc).or_default().push(g.clone());
    }

    // IDF 降順ソート
    for v in del_by_q.values_mut() {
        v.sort_by(|a, b| idf_of(b, idf).partial_cmp(&idf_of(a, idf)).unwrap());
    }
    for v in ins_by_q.values_mut() {
        v.sort_by(|a, b| idf_of(b, idf).partial_cmp(&idf_of(a, idf)).unwrap());
    }

    let mut entries = Vec::new();
    let mut balances: HashMap<Account, i64> = HashMap::new();

    // 同一科目内: 置換
    for acc in [Account::Q4, Account::Q3, Account::Q2, Account::Q1] {
        let dels = del_by_q.remove(&acc).unwrap_or_default();
        let inss = ins_by_q.remove(&acc).unwrap_or_default();
        let pairs = dels.len().min(inss.len());

        for i in 0..pairs {
            entries.push(Entry::Rep { from: dels[i].clone(), to: inss[i].clone(), account: acc });
            // 借方+1, 貸方+1 → 残高変動なし
        }

        // 科目内余剰 del (科目保存なら削除のみで貸方なし → 残高がずれる)
        for g in dels.iter().skip(pairs) {
            entries.push(Entry::Del { gram: g.clone(), account: acc });
            *balances.entry(acc).or_default() += 1; // debit excess
        }

        // 科目内余剰 ins (科目保存なら挿入のみで借方なし → 残高がずれる)
        for g in inss.iter().skip(pairs) {
            entries.push(Entry::Ins { gram: g.clone(), account: acc });
            *balances.entry(acc).or_default() -= 1; // credit excess
        }
    }

    Ledger { entries, balances }
}

// ─────────────────────────────────────────────────────────────────
// パスのシミュレーション
// ─────────────────────────────────────────────────────────────────

fn simulate_ledger(
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    entries: &[Entry],
) -> (Vec<f64>, Option<usize>) {
    let mut gv = gi.clone();
    let mut curve = vec![gold_coverage(&gv, gj)];
    let mut k_star = None;

    for (step, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Rep { from, to, .. } => { gv.remove(from); gv.insert(to.clone()); }
            Entry::Del { gram, .. }     => { gv.remove(gram); }
            Entry::Ins { gram, .. }     => { gv.insert(gram.clone()); }
        }
        let cov = gold_coverage(&gv, gj);
        curve.push(cov);
        if cov >= 1.0 && k_star.is_none() { k_star = Some(step + 1); }
    }

    (curve, k_star)
}

// E74 パス: IDF 降順のクロス科目スワップ
fn simulate_e74(
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    gi_only: &BTreeSet<String>,
    gj_only: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
) -> (Vec<f64>, Option<usize>) {
    let mut del_seq: Vec<&String> = gi_only.iter().collect();
    let mut ins_seq: Vec<&String> = gj_only.iter().collect();
    del_seq.sort_by(|a, b| idf_of(b, idf).partial_cmp(&idf_of(a, idf)).unwrap());
    ins_seq.sort_by(|a, b| idf_of(b, idf).partial_cmp(&idf_of(a, idf)).unwrap());

    let mut gv = gi.clone();
    let mut curve = vec![gold_coverage(&gv, gj)];
    let mut k_star = None;

    for (step, (d, i)) in del_seq.iter().zip(ins_seq.iter()).enumerate() {
        gv.remove(*d);
        gv.insert((*i).clone());
        let cov = gold_coverage(&gv, gj);
        curve.push(cov);
        if cov >= 1.0 && k_star.is_none() { k_star = Some(step + 1); }
    }

    // 余剰 ins (E74 では削除が枯渇したら挿入のみ継続)
    let n_pairs = del_seq.len().min(ins_seq.len());
    for (step, i) in ins_seq.iter().skip(n_pairs).enumerate() {
        gv.insert((*i).clone());
        let cov = gold_coverage(&gv, gj);
        curve.push(cov);
        if cov >= 1.0 && k_star.is_none() { k_star = Some(n_pairs + step + 1); }
    }

    (curve, k_star)
}

// 挿入のみ
fn simulate_ins_only(
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    gj_only: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
) -> (Vec<f64>, Option<usize>) {
    let mut ins_seq: Vec<&String> = gj_only.iter().collect();
    ins_seq.sort_by(|a, b| idf_of(b, idf).partial_cmp(&idf_of(a, idf)).unwrap());

    let mut gv = gi.clone();
    let mut curve = vec![gold_coverage(&gv, gj)];
    let mut k_star = None;

    for (step, i) in ins_seq.iter().enumerate() {
        gv.insert((*i).clone());
        let cov = gold_coverage(&gv, gj);
        curve.push(cov);
        if cov >= 1.0 && k_star.is_none() { k_star = Some(step + 1); }
    }

    (curve, k_star)
}

// ─────────────────────────────────────────────────────────────────
// PNG
// ─────────────────────────────────────────────────────────────────

fn draw_paths(
    path: &str,
    curves: &[(&str, Vec<f64>, RGBColor)],
) -> Result<(), Box<dyn std::error::Error>> {
    let max_len = curves.iter().map(|(_, c, _)| c.len()).max().unwrap_or(10);
    let root = BitMapBackend::new(path, (800, 360)).into_drawing_area();
    root.fill(&WHITE)?;

    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0f64..max_len as f64, 0f64..1.05f64)?;

    chart.configure_mesh().disable_mesh().draw()?;

    for (_, curve, color) in curves {
        let data: Vec<(f64, f64)> = curve.iter().enumerate()
            .map(|(x, &y)| (x as f64, y)).collect();
        chart.draw_series(LineSeries::new(data, color.stroke_width(2)))?;
    }

    root.present()?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────
// ファイルロード
// ─────────────────────────────────────────────────────────────────

fn load_corpus(dir: &str) -> Vec<BTreeSet<String>> {
    let mut out = Vec::new();
    fn walk(dir: &str, out: &mut Vec<BTreeSet<String>>) {
        if let Ok(entries) = fs::read_dir(dir) {
            let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                if p.is_dir() { walk(p.to_str().unwrap(), out); }
                else if p.extension().map(|e| e == "rs").unwrap_or(false) {
                    if let Ok(t) = fs::read_to_string(&p) { out.push(gram_set(&t)); }
                }
            }
        }
    }
    walk(dir, &mut out);
    out
}

fn load_file(path: &str) -> Option<BTreeSet<String>> {
    fs::read_to_string(path).ok().map(|t| gram_set(&t))
}

// ─────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(RESULTS).unwrap();

    let corpus_grams = load_corpus(CORPUS_DIR);
    let idf = build_idf(&corpus_grams);
    let q = idf_quartiles(&idf);

    let mut report = String::new();
    report.push_str("# 実験No.76: 複式簿記モデル — 挿入・削除・置換の3演算体系\n\n");
    report.push_str("## 複式簿記モデル\n\n");
    report.push_str("```\n");
    report.push_str("勘定科目 (Account) = IDF 四分位バケット\n");
    report.push_str("  Q1 = 低IDF  (流動資産: corpus 頻出 gram)\n");
    report.push_str("  Q4 = 高IDF  (固定資産: corpus 希少 gram)\n\n");
    report.push_str("借方 (Debit)  = 削除   貸方 (Credit) = 挿入\n\n");
    report.push_str("演算:\n");
    report.push_str("  挿入 (Ins): 貸方 += 1  → |Gv| +1  (破裂)\n");
    report.push_str("  削除 (Del): 借方 += 1  → |Gv| -1  (破裂)\n");
    report.push_str("  置換 (Rep): 同一科目で借方+1 貸方+1 → |Gv| 不変 (保存)\n\n");
    report.push_str("保存則:\n");
    report.push_str("  弱 (E74): Σ全科目借方 == Σ全科目貸方\n");
    report.push_str("  強 (E76): ∀Q: 科目Q の借方 == 科目Q の貸方  (置換スコープ)\n");
    report.push_str("```\n\n");
    report.push_str(&format!(
        "IDF 四分位閾値: Q1≤{:.3} / Q2≤{:.3} / Q3≤{:.3} / Q4>{:.3}\n\n",
        q[0], q[1], q[2], q[2],
    ));

    // ─────────────────────────────────────────────
    // 各ペアの実行
    // ─────────────────────────────────────────────

    report.push_str("## ペア別結果\n\n");

    for pair_name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, pair_name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, pair_name);
        let gi = match load_file(&buggy_path) { Some(g) => g, None => continue };
        let gj = match load_file(&gold_path)  { Some(g) => g, None => continue };

        let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
        let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();

        // 台帳生成
        let ledger = build_ledger(&gi_only, &gj_only, &idf, &q);

        // 置換型パス (E76)
        let (cov_rep, k_rep) = simulate_ledger(&gi, &gj, &ledger.entries);

        // E74 クロス科目保存パス
        let (cov_e74, k_e74) = simulate_e74(&gi, &gj, &gi_only, &gj_only, &idf);

        // 挿入のみ
        let (cov_ins, k_ins) = simulate_ins_only(&gi, &gj, &gj_only, &idf);

        report.push_str(&format!("### ペア: {}\n\n", pair_name));
        report.push_str(&format!(
            "|Gi_only|={} |Gj_only|={} 初期被覆={:.4}\n\n",
            gi_only.len(), gj_only.len(), gold_coverage(&gi, &gj),
        ));

        // 科目別内訳
        report.push_str("**科目別 gram 分布:**\n\n");
        report.push_str("| 科目 | 削除側(buggy) | 挿入側(gold) | 置換ペア数 | 科目残高 |\n");
        report.push_str("|---|---|---|---|---|\n");

        for acc in [Account::Q4, Account::Q3, Account::Q2, Account::Q1] {
            let del_n = gi_only.iter()
                .filter(|g| assign_account(idf_of(g, &idf), &q) == acc).count();
            let ins_n = gj_only.iter()
                .filter(|g| assign_account(idf_of(g, &idf), &q) == acc).count();
            let pairs = del_n.min(ins_n);
            let balance = ledger.balances.get(&acc).copied().unwrap_or(0);
            let bal_str = if balance == 0 { "✓ 0 (科目保存)".to_string() }
                          else { format!("{:+}", balance) };
            report.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                acc.label(), del_n, ins_n, pairs, bal_str,
            ));
        }
        report.push_str("\n");

        // 仕訳帳 先頭10件
        report.push_str("**仕訳帳 (先頭10件):**\n\n");
        for e in ledger.entries.iter().take(10) {
            report.push_str(&format!("  {}\n", e.label()));
        }
        report.push_str("\n");

        // 科目保存確認
        let all_balanced = ledger.balances.values().all(|&b| b == 0);
        report.push_str(&format!(
            "**科目スコープ保存則**: {}\n\n",
            if all_balanced { "✓ 全科目 借方==貸方" } else { "△ 科目内余剰あり (クロス科目補完が必要)" }
        ));

        // 3パス比較
        report.push_str("**3パス比較:**\n\n");
        report.push_str("| パス | 保存則 | 総手順数 | k* (gold=1.0到達) | 最終gold被覆 |\n");
        report.push_str("|---|---|---|---|---|\n");

        let k_str = |k: Option<usize>, total: usize| match k {
            Some(k) => format!("k={}", k),
            None => format!("未達"),
        };
        let total_rep = ledger.entries.len();
        let total_e74 = gi_only.len().min(gj_only.len()) + gj_only.len().saturating_sub(gi_only.len());
        let total_ins = gj_only.len();

        report.push_str(&format!(
            "| 置換 E76 (科目保存) | ∀Q: 借方==貸方 | {} | {} | {:.4} |\n",
            total_rep, k_str(k_rep, total_rep), cov_rep.last().copied().unwrap_or(0.0),
        ));
        report.push_str(&format!(
            "| E74 (全体保存) | Σ借方==Σ貸方 | {} | {} | {:.4} |\n",
            total_e74, k_str(k_e74, total_e74), cov_e74.last().copied().unwrap_or(0.0),
        ));
        report.push_str(&format!(
            "| 挿入のみ (破裂) | なし | {} | {} | {:.4} |\n",
            total_ins, k_str(k_ins, total_ins), cov_ins.last().copied().unwrap_or(0.0),
        ));
        report.push_str("\n");

        // PNG
        let png_path = format!("{}/ledger_{}.png", RESULTS, pair_name);
        let curves: Vec<(&str, Vec<f64>, RGBColor)> = vec![
            ("E76置換", cov_rep.clone(), RED),
            ("E74全体保存", cov_e74.clone(), BLUE),
            ("挿入のみ", cov_ins.clone(), GREEN),
        ];
        match draw_paths(&png_path, &curves) {
            Ok(_)  => { report.push_str(&format!("グラフ: `{}`\n\n", png_path)); }
            Err(e) => eprintln!("PNG error: {}", e),
        }
    }

    // ─────────────────────────────────────────────
    // 総括: 複式簿記モデル vs E74 の k* 比較
    // ─────────────────────────────────────────────

    report.push_str("## 総括\n\n");
    report.push_str("| ペア | E76置換 k* | E74 k* | 挿入のみ k* | 科目保存 |\n");
    report.push_str("|---|---|---|---|---|\n");

    for pair_name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, pair_name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, pair_name);
        if let (Some(gi), Some(gj)) = (load_file(&buggy_path), load_file(&gold_path)) {
            let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
            let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();
            let ledger  = build_ledger(&gi_only, &gj_only, &idf, &q);
            let (_, k_rep) = simulate_ledger(&gi, &gj, &ledger.entries);
            let (_, k_e74) = simulate_e74(&gi, &gj, &gi_only, &gj_only, &idf);
            let (_, k_ins) = simulate_ins_only(&gi, &gj, &gj_only, &idf);
            let balanced = ledger.balances.values().all(|&b| b == 0);
            let fmt = |k: Option<usize>| match k { Some(k) => format!("{}", k), None => "未達".to_string() };
            report.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                pair_name, fmt(k_rep), fmt(k_e74), fmt(k_ins),
                if balanced { "✓" } else { "△余剰あり" },
            ));
        }
    }

    report.push_str("\n## 考察\n\n");
    report.push_str("### 置換 vs 挿入のみ vs E74\n\n");
    report.push_str("- **挿入のみ**: k* = |Gj_only|。最も少ない手順で gold に到達するが |Gv| が肥大する。\n");
    report.push_str("- **E74 (全体保存)**: k* = |Gj_only| (削除が余剰の場合は同等)。|Gv| 一定。\n");
    report.push_str("- **E76 (置換)**: k* は科目内のペアリングに依存。\n");
    report.push_str("  同一科目内に対応する gram がなければ置換不能 → 余剰が発生。\n\n");
    report.push_str("### 複式簿記の意義\n\n");
    report.push_str("```\n");
    report.push_str("置換 (Rep) の利点:\n");
    report.push_str("  - |Gv| を保ちながら gram の「価値」を同一科目内で移転\n");
    report.push_str("  - 科目スコープ保存 = IDF レンジを壊さずに修正\n");
    report.push_str("  - 「高IDF固定資産の buggy gram」を「高IDF固定資産の gold gram」に直接交換\n\n");
    report.push_str("破綻条件:\n");
    report.push_str("  |Gi_only ∩ 科目Q| ≠ |Gj_only ∩ 科目Q| の場合、科目内余剰が生じる\n");
    report.push_str("  → 余剰分は「科目外振替 (クロス科目)」として E74 的に処理するか\n");
    report.push_str("    「未決仕訳 (未消化修正)」として残す\n");
    report.push_str("```\n");

    let md_path = format!("{}/result.md", RESULTS);
    let mut f = fs::File::create(&md_path).unwrap();
    f.write_all(report.as_bytes()).unwrap();
    println!("{}", report);
    println!("=== 保存: {} ===", md_path);
}
