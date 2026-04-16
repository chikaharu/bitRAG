/// E60: 中間状態遷移のための語彙探索
///
/// gold fix 経路上の非単調遷移点において、
/// 脱出に必要な語彙を expansion/substitution/rearrangement に分類する。
/// 出力: results/<file>_vocab.png + results/summary.md

use plotters::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::process::{Command, Stdio};

// ────────────────────────────────────────────────────────────────────────────
// 定数
// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const AUX_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset/auxiliary";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-60/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// Rust キーワード一覧
const KEYWORDS: &[&str] = &[
    "as","async","await","break","const","continue","crate","dyn","else","enum",
    "extern","false","fn","for","if","impl","in","let","loop","match","mod",
    "move","mut","pub","ref","return","self","Self","static","struct","super",
    "trait","true","type","unsafe","use","where","while","box","do","final",
    "macro","override","priv","typeof","unsized","virtual","yield","abstract",
    "become","feature","allow","deny","warn",
];

// ────────────────────────────────────────────────────────────────────────────
// トークン型
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum TokenKind {
    Keyword,
    Identifier,
    Literal,
    Operator,
    Punctuation,
    Annotation,   // //@ //~ #[...]
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Token {
    kind:  TokenKind,
    value: String,
}

// ────────────────────────────────────────────────────────────────────────────
// 字句解析（簡易 Rust トークナイザ）
// ────────────────────────────────────────────────────────────────────────────
fn tokenize(src: &str) -> Vec<Token> {
    let kw_set: HashSet<&str> = KEYWORDS.iter().cloned().collect();
    let mut tokens = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        // スペース・改行 スキップ
        if c.is_whitespace() { i += 1; continue; }

        // ラインコメント / アノテーション
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' { i += 1; }
            continue;
        }

        // ブロックコメント
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i+1] == '/') { i += 1; }
            i += 2;
            continue;
        }

        // 文字列リテラル
        if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' { i += 1; }
                i += 1;
            }
            i += 1;
            tokens.push(Token { kind: TokenKind::Literal, value: "<str>".into() });
            continue;
        }

        // 文字リテラル
        if c == '\'' && i + 2 < chars.len() {
            i += 1;
            while i < chars.len() && chars[i] != '\'' { i += 1; }
            i += 1;
            tokens.push(Token { kind: TokenKind::Literal, value: "<char>".into() });
            continue;
        }

        // 識別子 / キーワード
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') { i += 1; }
            let word: String = chars[start..i].iter().collect();
            let kind = if kw_set.contains(word.as_str()) { TokenKind::Keyword } else { TokenKind::Identifier };
            tokens.push(Token { kind, value: word });
            continue;
        }

        // 数値リテラル
        if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') { i += 1; }
            tokens.push(Token { kind: TokenKind::Literal, value: "<num>".into() });
            continue;
        }

        // 複合演算子（2文字）
        if i + 1 < chars.len() {
            let two: String = [chars[i], chars[i+1]].iter().collect();
            if matches!(two.as_str(), "::" | "->" | "=>" | ".." | "<<" | ">>" | "<=" | ">=" | "==" | "!=" | "+=" | "-=" | "*=" | "/=" | "&&" | "||" ) {
                tokens.push(Token { kind: TokenKind::Operator, value: two });
                i += 2;
                continue;
            }
        }

        // 1文字 演算子/句読点
        let kind = match c {
            ';' | ',' | '.' | '@' | '#' | '~' | '_' => TokenKind::Punctuation,
            '{' | '}' | '(' | ')' | '[' | ']'        => TokenKind::Punctuation,
            _                                          => TokenKind::Operator,
        };
        tokens.push(Token { kind, value: c.to_string() });
        i += 1;
    }
    tokens
}

// ────────────────────────────────────────────────────────────────────────────
// アノテーション除去
// ────────────────────────────────────────────────────────────────────────────
fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@")
                && !t.starts_with("//~")
                && !t.starts_with("// compile-flags")
                && !t.starts_with("// edition")
                && !t.starts_with("// revisions")
                && !t.starts_with("// aux-build")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

// ────────────────────────────────────────────────────────────────────────────
// LCS diff（E59 と同実装）
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp {
    Keep(String),
    Delete(String),
    Insert(String),
}

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len();
    let n = new.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i+1][j+1] + 1
            } else {
                dp[i+1][j].max(dp[i][j+1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i].to_string()));
            i += 1; j += 1;
        } else if j < n && (i >= m || dp[i][j+1] >= dp[i+1][j]) {
            ops.push(DiffOp::Insert(new[j].to_string()));
            j += 1;
        } else {
            ops.push(DiffOp::Delete(old[i].to_string()));
            i += 1;
        }
    }
    ops
}

/// N 番目の変更を適用した状態のコードを返す
fn state_at(ops: &[DiffOp], changes: &[usize], step: usize) -> String {
    let applied: HashSet<usize> = changes[..step].iter().cloned().collect();
    let lines: Vec<&str> = ops.iter().enumerate().filter_map(|(idx, op)| {
        match op {
            DiffOp::Keep(l)   => Some(l.as_str()),
            DiffOp::Insert(l) => if applied.contains(&idx) { Some(l.as_str()) } else { None },
            DiffOp::Delete(l) => if applied.contains(&idx) { None } else { Some(l.as_str()) },
        }
    }).collect();
    lines.join("\n")
}

// ────────────────────────────────────────────────────────────────────────────
// u8 距離（E59 の距離軌跡を再現するため）
// ────────────────────────────────────────────────────────────────────────────
fn u8_hist(code: &str) -> [i64; 256] {
    let mut h = [0i64; 256];
    for b in code.bytes() { h[b as usize] += 1; }
    h
}
fn l2_256(a: &[i64; 256], b: &[i64; 256]) -> f64 {
    a.iter().zip(b.iter()).map(|(x,y)| (*x-*y).pow(2) as f64).sum::<f64>().sqrt()
}

// ────────────────────────────────────────────────────────────────────────────
// 語彙分析
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Default)]
struct VocabAnalysis {
    /// gold の全識別子 multiset  (value → count)
    gold_idents:  HashMap<String, usize>,
    /// buggy の全識別子 multiset
    buggy_idents: HashMap<String, usize>,
    /// gold のみに存在する識別子（expansion）
    expansion:    Vec<String>,
    /// buggy のみに存在する識別子（dropped）
    dropped:      Vec<String>,
    /// 共通識別子
    shared:       Vec<String>,
    /// closure rate = |shared distinct idents| / |gold distinct idents|
    closure_rate: f64,
}

fn vocab_analysis(buggy: &str, gold: &str) -> VocabAnalysis {
    let mut va = VocabAnalysis::default();

    for tok in tokenize(buggy) {
        if tok.kind == TokenKind::Identifier {
            *va.buggy_idents.entry(tok.value).or_insert(0) += 1;
        }
    }
    for tok in tokenize(gold) {
        if tok.kind == TokenKind::Identifier {
            *va.gold_idents.entry(tok.value).or_insert(0) += 1;
        }
    }

    let buggy_set: HashSet<&String> = va.buggy_idents.keys().collect();
    let gold_set:  HashSet<&String> = va.gold_idents.keys().collect();

    va.expansion = gold_set.difference(&buggy_set).map(|s| (*s).clone()).collect();
    va.dropped   = buggy_set.difference(&gold_set).map(|s| (*s).clone()).collect();
    va.shared    = gold_set.intersection(&buggy_set).map(|s| (*s).clone()).collect();

    va.expansion.sort();
    va.dropped.sort();
    va.shared.sort();

    let n_gold = gold_set.len();
    va.closure_rate = if n_gold == 0 { 1.0 }
        else { va.shared.len() as f64 / n_gold as f64 };

    va
}

// ────────────────────────────────────────────────────────────────────────────
// 非単調遷移点の分析
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug)]
struct TransitionAnalysis {
    step:          usize,
    dist_before:   f64,
    dist_after:    f64,
    /// 挿入行のトークン中、expansion なものの一覧
    new_expansion: Vec<String>,
    /// 挿入行のトークン中、buggy 内に既存のもの
    new_shared:    Vec<String>,
    is_nonmonotone: bool,
}

fn analyze_transitions(
    ops: &[DiffOp],
    changes: &[usize],
    buggy_vocab: &HashSet<String>,
    gold_u8: &[i64; 256],
) -> Vec<TransitionAnalysis> {
    let mut results = Vec::new();
    let n = changes.len();

    for step in 0..n {
        let code_before = state_at(ops, changes, step);
        let code_after  = state_at(ops, changes, step + 1);

        let d_before = l2_256(&u8_hist(&code_before), gold_u8);
        let d_after  = l2_256(&u8_hist(&code_after),  gold_u8);
        let is_nm = d_after > d_before;

        // この step で適用される編集操作のインデックス
        let op_idx = changes[step];
        let op = &ops[op_idx];

        // 挿入されるトークンを分析
        let mut new_expansion = Vec::new();
        let mut new_shared    = Vec::new();
        if let DiffOp::Insert(line) = op {
            for tok in tokenize(line) {
                if tok.kind == TokenKind::Identifier {
                    if buggy_vocab.contains(&tok.value) {
                        new_shared.push(tok.value);
                    } else {
                        new_expansion.push(tok.value);
                    }
                }
            }
        }
        new_expansion.dedup();
        new_shared.dedup();

        results.push(TransitionAnalysis {
            step,
            dist_before: d_before,
            dist_after:  d_after,
            new_expansion,
            new_shared,
            is_nonmonotone: is_nm,
        });
    }
    results
}

// ────────────────────────────────────────────────────────────────────────────
// Plotters: 語彙構成 棒グラフ（フォントなし）
// ────────────────────────────────────────────────────────────────────────────
fn plot_vocab_bar(
    filename: &str,
    analyses: &[(&str, &VocabAnalysis)],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/vocab_overview.png");
    let (w, h) = (900u32, 420u32);
    let margin  = 40u32;
    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let n = analyses.len();
    let bar_h = (h - margin * 2) / n as u32;
    let bar_gap = bar_h / 6;
    let bar_inner = bar_h - bar_gap * 2;
    let plot_w = w - margin * 2;

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32), (margin as i32, (h - margin) as i32)],
        BLACK,
    ))?;
    root.draw(&PathElement::new(
        vec![(margin as i32, (h - margin) as i32), ((w - margin) as i32, (h - margin) as i32)],
        BLACK,
    ))?;

    // closure rate (青) と expansion rate (赤) の横棒
    for (idx, (_name, va)) in analyses.iter().enumerate() {
        let y_top = margin + idx as u32 * bar_h + bar_gap;
        let shared_px  = (va.closure_rate * plot_w as f64) as u32;
        let expan_px   = ((1.0 - va.closure_rate) * plot_w as f64) as u32;

        // 共有語彙（青）
        root.draw(&Rectangle::new(
            [(margin as i32, y_top as i32),
             ((margin + shared_px) as i32, (y_top + bar_inner) as i32)],
            BLUE.filled(),
        ))?;
        // 拡張語彙（赤）
        if expan_px > 0 {
            root.draw(&Rectangle::new(
                [((margin + shared_px) as i32, y_top as i32),
                 ((margin + shared_px + expan_px) as i32, (y_top + bar_inner) as i32)],
                RED.filled(),
            ))?;
        }
        // ファイル名位置マーカー（小さな黒線）
        root.draw(&PathElement::new(
            vec![(margin as i32 - 3, y_top as i32),
                 (margin as i32 - 3, (y_top + bar_inner) as i32)],
            BLACK,
        ))?;
    }

    // 凡例: 左下に短い線2本
    let lx = (w - margin - 160) as i32;
    let ly = (h - margin + 8) as i32;
    root.draw(&Rectangle::new([(lx, ly), (lx + 20, ly + 8)], BLUE.filled()))?;
    root.draw(&Rectangle::new([(lx + 80, ly), (lx + 100, ly + 8)], RED.filled()))?;

    root.present()?;
    println!("  → {out_path}");
    Ok(())
}

/// 非単調遷移点の expansion/shared 積み上げグラフ
fn plot_transition_map(
    filename: &str,
    transitions: &[TransitionAnalysis],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/{filename}_transitions.png");
    let (w, h) = (900u32, 340u32);
    let margin = 40u32;
    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let n = transitions.len();
    if n == 0 { root.present()?; return Ok(()); }

    let max_d = transitions.iter().map(|t| t.dist_before.max(t.dist_after))
        .fold(1.0f64, f64::max) * 1.1;
    let plot_w = w - margin * 2;
    let plot_h = h - margin * 2;

    let to_px = |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / n as f64 * plot_w as f64) as i32;
        let y = (margin + plot_h) as i32 - (val / max_d * plot_h as f64) as i32;
        (x, y)
    };

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32), (margin as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;
    root.draw(&PathElement::new(
        vec![(margin as i32, (margin + plot_h) as i32), ((margin + plot_w) as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;

    // 距離軌跡
    for i in 0..n - 1 {
        let (x0, y0) = to_px(i,   transitions[i].dist_before);
        let (x1, y1) = to_px(i+1, transitions[i+1].dist_before);
        root.draw(&PathElement::new(vec![(x0, y0), (x1, y1)], BLUE.stroke_width(2)))?;
    }

    // 非単調遷移点 → 赤丸 (expansion あり) / 橙丸 (sharedのみ)
    for t in transitions.iter() {
        if t.is_nonmonotone {
            let (cx, cy) = to_px(t.step, t.dist_before);
            let color = if !t.new_expansion.is_empty() { &RED } else { &RGBColor(255, 140, 0) };
            root.draw(&Circle::new((cx, cy), 7, color.filled()))?;
        }
    }

    root.present()?;
    println!("  → {out_path}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // typeid-consistency 用 aux rlibs
    let aux_flags = build_aux_rlibs();

    let mut summary_rows: Vec<SummaryRow> = Vec::new();
    let mut all_va: Vec<(&str, VocabAnalysis)> = Vec::new();

    for &name in FILES {
        println!("\n{}", "=".repeat(60));
        println!("FILE: {name}");
        println!("{}", "=".repeat(60));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        // ── 語彙分析 ──────────────────────────────────────────────────────
        let va = vocab_analysis(&buggy, &gold);

        println!("  [vocab] gold identifiers : {}", va.gold_idents.len());
        println!("  [vocab] buggy identifiers: {}", va.buggy_idents.len());
        println!("  [vocab] shared           : {} ({:.0}%)",
            va.shared.len(), va.closure_rate * 100.0);
        println!("  [vocab] expansion (new)  : {} ({:.0}%)",
            va.expansion.len(), (1.0 - va.closure_rate) * 100.0);
        println!("  [vocab] expansion tokens : {:?}", &va.expansion[..va.expansion.len().min(10)]);
        println!("  [vocab] dropped tokens   : {:?}", &va.dropped[..va.dropped.len().min(5)]);

        // ── LCS diff ────────────────────────────────────────────────────────
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let gold_lines:  Vec<&str> = gold.lines().collect();
        let ops = lcs_diff(&buggy_lines, &gold_lines);
        let changes: Vec<usize> = ops.iter().enumerate()
            .filter(|(_, op)| !matches!(op, DiffOp::Keep(_)))
            .map(|(i, _)| i)
            .collect();

        // ── 非単調遷移分析 ──────────────────────────────────────────────────
        let buggy_vocab: HashSet<String> = va.buggy_idents.keys().cloned().collect();
        let gold_u8 = u8_hist(&gold);
        let transitions = analyze_transitions(&ops, &changes, &buggy_vocab, &gold_u8);

        let n_nonmonotone = transitions.iter().filter(|t| t.is_nonmonotone).count();
        let nm_with_exp = transitions.iter()
            .filter(|t| t.is_nonmonotone && !t.new_expansion.is_empty())
            .count();
        let nm_shared_only = n_nonmonotone - nm_with_exp;

        println!("  [trans] total steps      : {}", changes.len());
        println!("  [trans] non-monotone     : {n_nonmonotone}");
        println!("  [trans]   w/ expansion   : {nm_with_exp}  ← 語彙拡張が必要");
        println!("  [trans]   shared only    : {nm_shared_only}  ← 語彙組換・削除のみ");

        // 非単調点の詳細
        for t in transitions.iter().filter(|t| t.is_nonmonotone) {
            if !t.new_expansion.is_empty() {
                println!("    step {:>3}: d {:.1}→{:.1}  expansion={:?}",
                    t.step, t.dist_before, t.dist_after, t.new_expansion);
            } else {
                println!("    step {:>3}: d {:.1}→{:.1}  [shared-only]",
                    t.step, t.dist_before, t.dist_after);
            }
        }

        // ── プロット ────────────────────────────────────────────────────────
        if let Err(e) = plot_transition_map(name, &transitions) {
            eprintln!("  plot error: {e}");
        }

        summary_rows.push(SummaryRow {
            name: name.to_string(),
            gold_ids:      va.gold_idents.len(),
            buggy_ids:     va.buggy_idents.len(),
            expansion_cnt: va.expansion.len(),
            dropped_cnt:   va.dropped.len(),
            closure_rate:  va.closure_rate,
            n_changes:     changes.len(),
            n_nonmonotone,
            nm_with_exp,
            nm_shared_only,
            expansion_list: va.expansion.clone(),
        });

        all_va.push((name, va));
    }

    // ── 全ファイルの vocab 棒グラフ ────────────────────────────────────────
    let refs: Vec<(&str, &VocabAnalysis)> = all_va.iter().map(|(n, v)| (*n, v)).collect();
    if let Err(e) = plot_vocab_bar("all", &refs) {
        eprintln!("vocab bar error: {e}");
    }

    // ── summary.md ─────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E60 サマリー: 語彙探索分析\n\n");
    md.push_str("## 語彙ギャップ (closure rate = gold の何 % が buggy 語彙内か)\n\n");
    md.push_str("| ファイル | gold | buggy | shared | expansion | dropped | closure% |\n");
    md.push_str("|---------|------|-------|--------|-----------|---------|----------|\n");
    for r in &summary_rows {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {:.0}% |\n",
            r.name, r.gold_ids, r.buggy_ids, r.gold_ids - r.expansion_cnt,
            r.expansion_cnt, r.dropped_cnt, r.closure_rate * 100.0
        ));
    }

    md.push_str("\n## 非単調遷移点の語彙分類\n\n");
    md.push_str("| ファイル | 変更数 | 非単調数 | expansion要 | 語彙組換のみ |\n");
    md.push_str("|---------|--------|---------|------------|-------------|\n");
    for r in &summary_rows {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            r.name, r.n_changes, r.n_nonmonotone, r.nm_with_exp, r.nm_shared_only
        ));
    }

    md.push_str("\n## 新語彙（expansion）詳細\n\n");
    for r in &summary_rows {
        md.push_str(&format!("### {}\n", r.name));
        if r.expansion_list.is_empty() {
            md.push_str("（なし — buggy 語彙で gold を完全構成可能）\n\n");
        } else {
            md.push_str(&format!("`{}`\n\n", r.expansion_list.join("`, `")));
        }
    }

    md.push_str("## 解釈\n\n");
    md.push_str("- **expansion = 0** → 語彙組換・削除のみで正解到達可能（LLM-lessで原理的に可能）\n");
    md.push_str("- **expansion > 0** → 外部知識が必要（LLMまたはライブラリドキュメントが必要）\n");
    md.push_str("- **非単調遷移 w/ expansion** → その遷移では外部知識なしに局所最適を脱出できない\n");
    md.push_str("- **非単調遷移 shared-only** → 評価関数の改善または探索戦略（ランダム探索等）で脱出可能\n");

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E60 完了");
}

// ────────────────────────────────────────────────────────────────────────────
// 補助構造体
// ────────────────────────────────────────────────────────────────────────────
struct SummaryRow {
    name:          String,
    gold_ids:      usize,
    buggy_ids:     usize,
    expansion_cnt: usize,
    dropped_cnt:   usize,
    closure_rate:  f64,
    n_changes:     usize,
    n_nonmonotone: usize,
    nm_with_exp:   usize,
    nm_shared_only: usize,
    expansion_list: Vec<String>,
}

fn build_aux_rlibs() -> Vec<String> {
    let out_dir = format!("/tmp/e60_aux_{}", std::process::id());
    fs::create_dir_all(&out_dir).unwrap();

    let aux1_src  = format!("{AUX_DIR}/typeid-consistency-aux1.rs");
    let aux1_rlib = format!("{out_dir}/libtypeid_consistency_aux1.rlib");
    let aux2_src  = format!("{AUX_DIR}/typeid-consistency-aux2.rs");
    let aux2_rlib = format!("{out_dir}/libtypeid_consistency_aux2.rlib");

    let ok1 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow","-o",&aux1_rlib,&aux1_src])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);
    let ok2 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow",
               "-L",&out_dir,"--extern",&format!("typeid_consistency_aux1={aux1_rlib}"),
               "-o",&aux2_rlib,&aux2_src])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);

    if ok1 && ok2 { println!("  [aux] rlibs built"); } else { eprintln!("  [aux] build failed"); }
    vec![]  // E60 ではコンパイルチェックを行わないため空リストを返す
}
