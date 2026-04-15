// E48: コンパイル誘導型虚構トークン探索（XOR 反パターン埋め込み）
//
// 概要:
//   Rust コード中の `___` プレースホルダーを候補トークンで埋め、
//   rustc --edition 2021 でコンパイルチェックする。
//   コンパイル失敗した候補のビットセットを XOR 全反転（NOT）し、
//   「反パターン」として XNOR 類似度空間に埋め込む。
//
// 使い方:
//   echo 'fn main() { let x: ___ = 42; }' | cargo run
//   または
//   cargo run -- 'fn main() { let _: ___ = 42; }'
//
// ビット演算:
//   - コンテキストビット C = 32bit hash fingerprint(コード - プレースホルダー)
//   - 候補トークンビット T = 32bit hash fingerprint(トークン)
//   - XNOR スコア = popcount(XNOR(C, T)) / 32
//   - 失敗後: T' = NOT(T), XNOR スコア' = 1 - XNOR(C, T)  (方向が反転)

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

// ── 32bit ハッシュフィンガープリント ──────────────────────────────────────

fn hash32(s: &str) -> u32 {
    let mut h: u32 = 5381;
    for b in s.bytes() {
        h = h.wrapping_shl(5).wrapping_add(h).wrapping_add(b as u32);
    }
    h
}

fn hash32b(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    h
}

/// 文字列を 32bit ビットセットに変換（2 本のハッシュ関数 × char n-gram, UTF-8 安全）
fn to_bits(s: &str) -> u32 {
    let mut bits: u32 = 0;
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    for size in 1..=3usize {
        for i in 0..n.saturating_sub(size - 1) {
            let gram: String = chars[i..i + size.min(n - i)].iter().collect();
            bits |= 1u32 << (hash32(&gram) % 32);
            bits |= 1u32 << (hash32b(&gram) % 32);
        }
    }
    bits
}

/// XNOR 類似度: popcount(XNOR(a, b)) / 32
fn xnor_score(a: u32, b: u32) -> f64 {
    (!(a ^ b)).count_ones() as f64 / 32.0
}

fn bits_str(bits: u32) -> String {
    format!("{:032b}", bits)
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
    let src_path: PathBuf = tmp_dir.join(format!("e48_{uid}.rs"));
    let out_path: PathBuf = tmp_dir.join(format!("e48_{uid}"));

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

// ── エントリーポイント ─────────────────────────────────────────────────────

/// JSON 文字列エスケープ（serde 非依存の最小実装）
fn serde_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"'  => out.push_str(r#"\""#),
            '\\' => out.push_str(r"\\"),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c    => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Args {
    template: String,
    top_k:    usize,
    json:     bool,
}

/// CLI 引数パース:
///   [--top-k N] [--json] <code_template>
///   コードテンプレートを引数で渡さない場合は stdin から読む。
fn parse_args() -> Args {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut top_k = 10usize;
    let mut json = false;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if (raw[i] == "--top-k" || raw[i] == "-k") && i + 1 < raw.len() {
            top_k = raw[i + 1].parse().unwrap_or(10).max(1).min(50);
            i += 2;
        } else if raw[i] == "--json" {
            json = true;
            i += 1;
        } else {
            rest.push(raw[i].clone());
            i += 1;
        }
    }
    let template = if rest.is_empty() {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf).expect("stdin 読み込み失敗");
        buf.trim().to_string()
    } else {
        rest.join(" ")
    };
    Args { template, top_k, json }
}

fn main() {
    let args = parse_args();
    let (template, top_k, json_mode) = (args.template, args.top_k, args.json);

    if !template.contains("___") {
        eprintln!("エラー: コードに '___' プレースホルダーが含まれていません。");
        eprintln!("使い方: bitrag_e48 [--top-k N] [--json] 'fn main() {{ let _: ___ = 42; }}'");
        process::exit(1);
    }
    // 複数プレースホルダーの明示的なエラー（単一制約）
    let placeholder_count = template.matches("___").count();
    if placeholder_count > 1 {
        eprintln!("エラー: '___' プレースホルダーは 1 個のみサポートします（{}個検出）。", placeholder_count);
        process::exit(1);
    }

    let context_code = template.replace("___", "");
    let ctx_bits = to_bits(&context_code);

    let mut scored: Vec<(&str, u32, f64)> = CANDIDATES.iter()
        .map(|&tok| { let b = to_bits(tok); (tok, b, xnor_score(ctx_bits, b)) })
        .collect();
    scored.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    let top_candidates: Vec<(&str, u32, f64)> = scored.into_iter().take(top_k).collect();

    // ── コンパイルチェックと結果収集 ──────────────────────────────────────
    struct Record<'a> {
        token:        &'a str,
        orig_score:   f64,
        compiled:     bool,
        bits_before:  u32,
        bits_after:   u32,
        score_after:  f64,
        stderr_first: String,
    }

    let mut records: Vec<Record> = Vec::with_capacity(top_k);
    for (token, bits_before, orig_score) in &top_candidates {
        let code = template.replace("___", token);
        let cr = try_compile(&code);
        let (bits_after, score_after) = if cr.compiled {
            (*bits_before, xnor_score(ctx_bits, *bits_before))
        } else {
            let inv = !bits_before;
            (inv, xnor_score(ctx_bits, inv))
        };
        let stderr_first = if !cr.compiled {
            cr.stderr.lines().next().unwrap_or("").trim()
                .chars().take(80).collect()
        } else {
            String::new()
        };
        records.push(Record { token, orig_score: *orig_score, compiled: cr.compiled,
                               bits_before: *bits_before, bits_after, score_after, stderr_first });
    }

    // ── 出力 ──────────────────────────────────────────────────────────────
    if json_mode {
        for r in &records {
            println!(
                r#"{{"token":{},"original_score":{:.4},"compiled":{},"bits_before":"{}","bits_after":"{}","xnor_score_after":{:.4}}}"#,
                serde_json_str(r.token), r.orig_score, r.compiled,
                bits_str(r.bits_before), bits_str(r.bits_after), r.score_after
            );
        }
    } else {
        let failed_count = records.iter().filter(|r| !r.compiled).count();
        let fail_flags: Vec<bool> = records.iter().map(|r| !r.compiled).collect();

        println!("═══════════════════════════════════════════════════════════════════");
        println!("E48: コンパイル誘導型虚構トークン探索（XOR 反パターン埋め込み）");
        println!("═══════════════════════════════════════════════════════════════════");
        println!("テンプレート: {}", template.trim());
        println!("コンテキストビット C: {}", bits_str(ctx_bits));
        println!();
        println!("候補テーブル（上位 {top_k} トークン）:");
        println!("{:-<69}", "");
        println!("{:<14} {:>8}  {:<10}  {:>8}  {}",
                 "トークン", "元スコア", "コンパイル", "反転後", "ビット変化");
        println!("{:-<69}", "");

        for r in &records {
            let status_mark = if r.compiled { "✓ OK" } else { "✗ FAIL" };
            let bit_change  = if r.compiled { "（変化なし）" } else { "← XOR 反転" };
            println!("{:<14} {:>8.4}  {:<10}  {:>8.4}  {}",
                     r.token, r.orig_score, status_mark, r.score_after, bit_change);
            if !r.compiled && !r.stderr_first.is_empty() {
                println!("  → {}", r.stderr_first);
            }
            let diff = r.bits_before ^ r.bits_after;
            if diff != 0 {
                println!("  前: {} (hw={})", bits_str(r.bits_before), r.bits_before.count_ones());
                println!("  後: {} (hw={})", bits_str(r.bits_after), r.bits_after.count_ones());
                println!("  XOR:{} ({} bit 反転)", bits_str(diff), diff.count_ones());
            }
        }

        println!("{:-<69}", "");
        println!();
        println!("探索空間縮小グラフ（イテレーションごとの有効候補数）:");
        println!("{:-<45}", "");
        let bar = |v: usize| "█".repeat(v * 30 / top_k);
        let mut valid = top_k;
        println!("  開始  : {:>2}/{} |{}", valid, top_k, bar(valid));
        for (i, &failed_here) in fail_flags.iter().enumerate() {
            if failed_here { valid = valid.saturating_sub(1); }
            println!("  iter {:2}: {:>2}/{} |{}", i + 1, valid, top_k, bar(valid));
        }
        println!("{:-<45}", "");
        println!("  成功: {}件  失敗（反パターン化）: {}件", top_k - failed_count, failed_count);
        println!();
        println!("XNOR スコア分析:");
        println!("  失敗後スコア' = 1 - 元スコア（XOR 全反転による方向の逆転）");
        println!("  → M² 乗算伝播で探索空間が XNOR 空間上で自然に絞り込まれる");
    }
}
