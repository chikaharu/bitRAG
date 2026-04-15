// E49: ビット幅比較実験（64〜1024bit）
//
// 概要:
//   E48 で発覚した 32bit「飽和問題」を受け、ビット幅を 64・128・256・512・1024bit に
//   拡張し、各幅でのコンテキスト飽和率・候補ランキング・コンパイル成功率を比較する。
//
// 使い方:
//   cargo run -- [--bits N] [--compare] [--top-k N] [--json] 'fn main() { let x: ___ = 42; }'
//   cargo run -- --compare 'fn main() { let x: ___ = 42; }'
//
// ビット演算:
//   - コンテキストビット C = W-bit BitSet from n-gram hashes  (W = bits 幅)
//   - 候補トークンビット T = W-bit BitSet from n-gram hashes
//   - XNOR スコア = popcount(XNOR(C, T)) / W
//   - 飽和率      = popcount(C) / W
//   - 失敗後: T' = NOT(T), XNOR スコア' = 1 - 元スコア

use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{self, Command};

// ── 候補トークン語彙 ───────────────────────────────────────────────────────

const CANDIDATES: &[&str] = &[
    // プリミティブ型
    "i8", "i16", "i32", "i64", "i128", "isize",
    "u8", "u16", "u32", "u64", "u128", "usize",
    "f32", "f64", "bool", "char",
    // 標準ライブラリ型
    "String", "str", "Vec<i32>", "Vec<u8>", "Vec<String>",
    "Option<i32>", "Option<String>", "Result<i32, String>",
    "Box<i32>", "Arc<i32>",
    // リテラル
    "0", "1", "42", "0u8", "true", "false",
    // 式・識別子
    "Some(0)", "None", "Ok(0)", "Err(\"e\")",
    // 共通識別子
    "x", "y", "n", "s", "v", "val", "result", "data",
    // 演算子・句読点
    "+=", "->", "=>", "::", "..",
    // キーワード
    "mut", "ref", "move", "pub", "async", "unsafe",
    "impl", "dyn", "Box", "Vec", "HashMap",
];

// ── ハッシュ関数 ──────────────────────────────────────────────────────────

fn hash_djb2(s: &str) -> u64 {
    let mut h: u64 = 5381;
    for b in s.bytes() {
        h = h.wrapping_shl(5).wrapping_add(h).wrapping_add(b as u64);
    }
    h
}

fn hash_fnv(s: &str) -> u64 {
    let mut h: u64 = 14695981039346656037u64;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn hash_poly31(s: &str) -> u64 {
    let mut h: u64 = 0;
    for b in s.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u64);
    }
    h
}

fn hash_poly37(s: &str) -> u64 {
    let mut h: u64 = 0;
    for b in s.bytes() {
        h = h.wrapping_mul(37).wrapping_add(b as u64);
    }
    h
}

// ── 可変幅 BitSet ─────────────────────────────────────────────────────────

/// w ビットの BitSet を Vec<u64> で表現する
/// words.len() == w.div_ceil(64)
#[derive(Clone)]
struct BitSet {
    words: Vec<u64>,
    width: usize,
}

impl BitSet {
    fn new(width: usize) -> Self {
        let n_words = width.div_ceil(64);
        BitSet { words: vec![0u64; n_words], width }
    }

    fn set_bit(&mut self, pos: usize) {
        if pos < self.width {
            self.words[pos / 64] |= 1u64 << (pos % 64);
        }
    }

    fn popcount(&self) -> u32 {
        self.words.iter().map(|w| w.count_ones()).sum()
    }

    fn saturation(&self) -> f64 {
        self.popcount() as f64 / self.width as f64
    }

    /// XNOR スコア = popcount(XNOR(a, b)) / width
    fn xnor_score(&self, other: &BitSet) -> f64 {
        assert_eq!(self.width, other.width);
        let matching: u32 = self.words.iter().zip(other.words.iter())
            .map(|(a, b)| (!(a ^ b)).count_ones())
            .sum();
        // 末尾の余りビット分は補正（末尾 word の有効ビット数のみ）
        let extra_bits = (self.words.len() * 64).saturating_sub(self.width);
        let _denom = self.width + extra_bits; // = words.len() * 64
        // 末尾のゴミビットは常に XNOR=1 になるので引く
        let phantom_ones = extra_bits as u32;
        (matching - phantom_ones) as f64 / self.width as f64
    }

    fn not(&self) -> BitSet {
        let words: Vec<u64> = self.words.iter().map(|&w| !w).collect();
        BitSet { words, width: self.width }
    }
}

/// 文字列を W-bit BitSet に変換（n-gram ハッシュ、4 本のハッシュ関数）
fn to_bits_n(s: &str, width: usize) -> BitSet {
    let mut bs = BitSet::new(width);
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    for size in 1..=3usize {
        for i in 0..n.saturating_sub(size - 1) {
            let gram: String = chars[i..i + size.min(n - i)].iter().collect();
            bs.set_bit((hash_djb2(&gram) % width as u64) as usize);
            bs.set_bit((hash_fnv(&gram) % width as u64) as usize);
            bs.set_bit((hash_poly31(&gram) % width as u64) as usize);
            bs.set_bit((hash_poly37(&gram) % width as u64) as usize);
        }
    }
    bs
}

// ── rustc コンパイルチェック ────────────────────────────────────────────────

struct CompileResult {
    compiled: bool,
    stderr:   String,
}

fn try_compile(code: &str) -> CompileResult {
    let tmp_dir = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let pid = process::id();
    let uid = format!("{pid}_{nanos}");
    let src_path: PathBuf = tmp_dir.join(format!("e49_{uid}.rs"));
    let out_path: PathBuf = tmp_dir.join(format!("e49_{uid}"));

    fs::write(&src_path, code).expect("tmpファイル書き込み失敗");

    let output = Command::new("rustc")
        .args(["--edition", "2021",
               src_path.to_str().unwrap(),
               "-o", out_path.to_str().unwrap(),
               "--error-format", "short"])
        .output();

    let _ = fs::remove_file(&src_path);
    let _ = fs::remove_file(&out_path);

    match output {
        Ok(o) => CompileResult {
            compiled: o.status.success(),
            stderr:   String::from_utf8_lossy(&o.stderr).trim().to_string(),
        },
        Err(e) => CompileResult {
            compiled: false,
            stderr:   format!("rustc 起動失敗: {e}"),
        },
    }
}

// ── 単一幅での実験結果 ────────────────────────────────────────────────────

struct WidthResult {
    width:         usize,
    ctx_sat:       f64,
    ctx_popcount:  u32,
    compile_ok:    usize,
    compile_total: usize,
    top5:          Vec<(String, f64, bool)>,
}

fn run_for_width(template: &str, width: usize, top_k: usize, do_compile: bool) -> WidthResult {
    let context_code = template.replace("___", "");
    let ctx_bits = to_bits_n(&context_code, width);
    let ctx_sat = ctx_bits.saturation();
    let ctx_popcount = ctx_bits.popcount();

    let mut scored: Vec<(&str, BitSet, f64)> = CANDIDATES.iter()
        .map(|&tok| {
            let b = to_bits_n(tok, width);
            let score = ctx_bits.xnor_score(&b);
            (tok, b, score)
        })
        .collect();
    scored.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    let candidates_to_check = scored.into_iter().take(top_k).collect::<Vec<_>>();

    let mut compile_ok = 0usize;
    let mut top5: Vec<(String, f64, bool)> = Vec::new();

    for (token, _bits, score) in &candidates_to_check {
        let compiled = if do_compile {
            let code = template.replace("___", token);
            let cr = try_compile(&code);
            if cr.compiled { compile_ok += 1; }
            cr.compiled
        } else {
            false
        };
        top5.push((token.to_string(), *score, compiled));
    }

    WidthResult {
        width,
        ctx_sat,
        ctx_popcount,
        compile_ok,
        compile_total: candidates_to_check.len(),
        top5,
    }
}

// ── 出力ヘルパー ──────────────────────────────────────────────────────────

fn print_single(template: &str, width: usize, top_k: usize, json_mode: bool) {
    let context_code = template.replace("___", "");
    let ctx_bits = to_bits_n(&context_code, width);
    let ctx_sat  = ctx_bits.saturation();

    let mut scored: Vec<(&str, BitSet, f64)> = CANDIDATES.iter()
        .map(|&tok| {
            let b = to_bits_n(tok, width);
            let s = ctx_bits.xnor_score(&b);
            (tok, b, s)
        })
        .collect();
    scored.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    let top_candidates: Vec<(&str, BitSet, f64)> = scored.into_iter().take(top_k).collect();

    struct Record {
        token:       String,
        orig_score:  f64,
        compiled:    bool,
        score_after: f64,
        stderr_first: String,
    }

    let mut records: Vec<Record> = Vec::with_capacity(top_k);
    for (token, bits, orig_score) in &top_candidates {
        let code = template.replace("___", token);
        let cr = try_compile(&code);
        let score_after = if cr.compiled {
            *orig_score
        } else {
            ctx_bits.xnor_score(&bits.not())
        };
        let stderr_first = if !cr.compiled {
            cr.stderr.lines().next().unwrap_or("").trim()
                .chars().take(80).collect()
        } else {
            String::new()
        };
        records.push(Record {
            token: token.to_string(),
            orig_score: *orig_score,
            compiled: cr.compiled,
            score_after,
            stderr_first,
        });
    }

    if json_mode {
        for r in &records {
            println!(
                r#"{{"width":{width},"token":{tok},"original_score":{score:.4},"compiled":{compiled},"xnor_score_after":{after:.4}}}"#,
                tok = json_str(&r.token),
                score = r.orig_score,
                compiled = r.compiled,
                after = r.score_after,
            );
        }
        return;
    }

    let failed_count = records.iter().filter(|r| !r.compiled).count();

    println!("═══════════════════════════════════════════════════════════════════");
    println!("E49: ビット幅比較実験 — {width}bit モード");
    println!("═══════════════════════════════════════════════════════════════════");
    println!("テンプレート : {}", template.trim());
    println!("ビット幅     : {width}bit ({} ワード)", width.div_ceil(64));
    println!("コンテキスト飽和率: {:.1}%  ({}/{width} bits セット)", ctx_sat * 100.0, ctx_bits.popcount());
    println!();
    println!("候補テーブル（上位 {top_k} トークン）:");
    println!("{:-<69}", "");
    println!("{:<18} {:>8}  {:<10}  {:>8}", "トークン", "元スコア", "コンパイル", "反転後スコア");
    println!("{:-<69}", "");
    for r in &records {
        let status_mark = if r.compiled { "✓ OK" } else { "✗ FAIL" };
        println!("{:<18} {:>8.4}  {:<10}  {:>8.4}",
                 r.token, r.orig_score, status_mark, r.score_after);
        if !r.compiled && !r.stderr_first.is_empty() {
            println!("  → {}", r.stderr_first);
        }
    }
    println!("{:-<69}", "");
    println!("  成功: {}件  失敗: {}件 / {top_k}件", top_k - failed_count, failed_count);
    println!();
    println!("XNOR スコア分析:");
    println!("  失敗後スコア' = 1 - 元スコア（XOR 全反転による方向逆転）");
    println!("  飽和率 {:.1}% → {}bit で識別力を評価してください", ctx_sat * 100.0, width);
}

fn print_compare(template: &str, top_k: usize) {
    const WIDTHS: &[usize] = &[64, 128, 256, 512, 1024];

    println!("═══════════════════════════════════════════════════════════════════════════════════");
    println!("E49: ビット幅比較実験  --compare モード");
    println!("═══════════════════════════════════════════════════════════════════════════════════");
    println!("テンプレート: {}", template.trim());
    println!();

    let mut results: Vec<WidthResult> = Vec::new();
    for &w in WIDTHS {
        let r = run_for_width(template, w, top_k, true);
        results.push(r);
    }

    // ── 飽和率テーブル ────────────────────────────────────────────────────
    println!("┌─────────────────────────────────────────────────────────────────────────────────┐");
    println!("│  飽和率テーブル（popcount(C) / width）                                         │");
    println!("├──────────┬──────────────┬────────────┬────────────┬───────────────────────────┤");
    println!("│ ビット幅  │ 飽和ビット数 │ 飽和率     │ コンパイル │ 棒グラフ                  │");
    println!("├──────────┼──────────────┼────────────┼────────────┼───────────────────────────┤");
    for r in &results {
        let bar_len = (r.ctx_sat * 25.0).round() as usize;
        let bar = "█".repeat(bar_len) + &"░".repeat(25 - bar_len);
        println!("│ {:>6}bit │ {:>10} bits│ {:>8.1}%  │ {:>3}/{:<5}  │ {} │",
                 r.width, r.ctx_popcount, r.ctx_sat * 100.0,
                 r.compile_ok, r.compile_total, bar);
    }
    println!("└──────────┴──────────────┴────────────┴────────────┴───────────────────────────┘");
    println!();

    // ── 上位5候補テーブル（ビット幅ごと）────────────────────────────────
    println!("┌──────────────────────────────────────────────────────────────────────────────────┐");
    println!("│  各ビット幅での上位5候補（XNOR スコア順）                                       │");
    println!("├────────────┬──────────────────────────────────────────────────────────────────────┤");
    println!("│ ビット幅   │ 順位 1      2      3      4      5                                  │");
    println!("├────────────┼──────────────────────────────────────────────────────────────────────┤");
    for r in &results {
        let top5_str: String = r.top5.iter().take(5).enumerate()
            .map(|(_i, (tok, score, ok))| {
                let mark = if *ok { "✓" } else { "✗" };
                format!("{}{}({:.3})", mark, tok, score)
            })
            .collect::<Vec<_>>()
            .join("  ");
        println!("│ {:>8}bit │ {:<68} │", r.width, top5_str);
    }
    println!("└────────────┴──────────────────────────────────────────────────────────────────────┘");
    println!();

    // ── スコア分布テーブル ────────────────────────────────────────────────
    println!("┌──────────────────────────────────────────────────────────────────────────────────┐");
    println!("│  ビット幅別スコア分布（上位{}候補）                                              │", top_k);
    println!("├────────────┬───────────┬───────────┬───────────┬──────────────────────────────── │");
    println!("│ ビット幅   │ max score │ min score │ avg score │ 所見                             │");
    println!("├────────────┼───────────┼───────────┼───────────┼──────────────────────────────── │");
    for r in &results {
        let scores: Vec<f64> = r.top5.iter().map(|(_, s, _)| *s).collect();
        let max_s = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let min_s = scores.iter().cloned().fold(f64::INFINITY, f64::min);
        let avg_s = scores.iter().sum::<f64>() / scores.len() as f64;
        let spread = max_s - min_s;
        let note = if r.ctx_sat > 0.90 {
            "⚠ 飽和: スコア退化"
        } else if spread < 0.02 {
            "△ 識別力低（集中）"
        } else if spread > 0.10 {
            "✓ 識別力高（分散）"
        } else {
            "◎ 適度な識別力"
        };
        println!("│ {:>8}bit │ {:>9.4} │ {:>9.4} │ {:>9.4} │ {:<32} │",
                 r.width, max_s, min_s, avg_s, note);
    }
    println!("└────────────┴───────────┴───────────┴───────────┴──────────────────────────────── │");
    println!();

    // ── まとめ ──────────────────────────────────────────────────────────
    println!("─── 結論 ────────────────────────────────────────────────────────────────────────");
    let best = results.iter()
        .filter(|r| r.ctx_sat <= 0.75)
        .min_by(|a, b| {
            let spread_a = {
                let sc: Vec<f64> = a.top5.iter().map(|(_, s, _)| *s).collect();
                sc.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - sc.iter().cloned().fold(f64::INFINITY, f64::min)
            };
            let spread_b = {
                let sc: Vec<f64> = b.top5.iter().map(|(_, s, _)| *s).collect();
                sc.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - sc.iter().cloned().fold(f64::INFINITY, f64::min)
            };
            spread_b.partial_cmp(&spread_a).unwrap()
        });
    for r in &results {
        let saturation_status = if r.ctx_sat > 0.90 {
            "【飽和】ランキングが退化"
        } else if r.ctx_sat > 0.75 {
            "【高飽和】識別力低下"
        } else if r.ctx_sat > 0.50 {
            "【中飽和】実用範囲"
        } else {
            "【低飽和】識別力良好"
        };
        println!("  {:>6}bit: 飽和率 {:>5.1}%  成功 {:>2}/{}  → {}", 
                 r.width, r.ctx_sat * 100.0, r.compile_ok, r.compile_total, saturation_status);
    }
    if let Some(best_r) = best {
        println!();
        println!("  推奨ビット幅: {}bit（飽和率 {:.1}% — 飽和せず識別力あり）",
                 best_r.width, best_r.ctx_sat * 100.0);
    }
    println!("─────────────────────────────────────────────────────────────────────────────────");
}

// ── JSON ヘルパー ────────────────────────────────────────────────────────

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"'  => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c    => out.push(c),
        }
    }
    out.push('"');
    out
}

// ── CLI パース ────────────────────────────────────────────────────────────

struct Args {
    template: String,
    bits:     usize,
    compare:  bool,
    top_k:    usize,
    json:     bool,
}

fn parse_args() -> Args {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut bits    = 128usize;
    let mut compare = false;
    let mut top_k   = 10usize;
    let mut json    = false;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--bits" | "-b" if i + 1 < raw.len() => {
                bits = raw[i + 1].parse().unwrap_or(128);
                i += 2;
            }
            "--compare" | "-c" => { compare = true; i += 1; }
            "--top-k" | "-k" if i + 1 < raw.len() => {
                top_k = raw[i + 1].parse().unwrap_or(10).max(1).min(50);
                i += 2;
            }
            "--json" => { json = true; i += 1; }
            _ => { rest.push(raw[i].clone()); i += 1; }
        }
    }
    let template = if rest.is_empty() {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf).expect("stdin 読み込み失敗");
        buf.trim().to_string()
    } else {
        rest.join(" ")
    };
    Args { template, bits, compare, top_k, json }
}

// ── エントリーポイント ─────────────────────────────────────────────────────

fn main() {
    let args = parse_args();

    if !args.template.contains("___") {
        eprintln!("エラー: コードに '___' プレースホルダーが含まれていません。");
        eprintln!("使い方: bitrag_e49 [--bits 64|128|256|512|1024] [--compare] [--top-k N] [--json] 'fn main() {{ let _: ___ = 42; }}'");
        process::exit(1);
    }
    let placeholder_count = args.template.matches("___").count();
    if placeholder_count > 1 {
        eprintln!("エラー: '___' プレースホルダーは 1 個のみサポートします（{}個検出）。", placeholder_count);
        process::exit(1);
    }

    let valid_widths = [64usize, 128, 256, 512, 1024];
    if !args.compare && !valid_widths.contains(&args.bits) {
        eprintln!("エラー: --bits は 64, 128, 256, 512, 1024 のいずれかを指定してください（指定値: {}）。", args.bits);
        process::exit(1);
    }

    if args.compare {
        print_compare(&args.template, args.top_k);
    } else {
        print_single(&args.template, args.bits, args.top_k, args.json);
    }
}
