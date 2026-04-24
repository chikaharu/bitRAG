// E207: rustc compile gate + graft hill climb 修復ループ
//
// 公理 A0: 整数演算のみ (受理基準は rustc エラー数の整数差分)
// パイプライン位置: A (E184 patchwork) → B (E185 decoder) → **C (E207 ここ)** → D (E208 novelty)
//
// 入力: Rust 文字列 (E185 decode 出力 / corpus mutation / inline)
// 出力: 修復後 Rust 文字列 + rustc errors=0 (またはタイムアウト)

mod rustc_gate;
mod graft_pool;
mod repair_delete;
mod repair_graft;

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("self-test");

    println!("=== E207 START rustc-graft-repair ===");
    println!("[config] mode = {mode}");
    println!("[rustc] {}", rustc_gate::rustc_version());

    match mode {
        "self-test" => run_self_test(),
        "from-corpus" => {
            let n: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8);
            let max_iter: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(50);
            run_from_corpus(n, max_iter);
        }
        "from-corpus-dump" => {
            let out_dir = args.get(2).map(|s| s.as_str()).unwrap_or("./dump");
            let n: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(8);
            let max_iter: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(40);
            run_from_corpus_dump(out_dir, n, max_iter);
        }
        "from-decode" => {
            let path = args.get(2).map(|s| s.as_str()).unwrap_or(
                "../experiment-185-bitset-decoder/results/decode.txt"
            );
            let max_iter: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(100);
            run_from_decode(path, max_iter);
        }
        "inline" => {
            let src = args.get(2).map(|s| s.as_str()).unwrap_or("fn main() {}");
            let max_iter: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(50);
            run_inline(src, max_iter);
        }
        "from-file" => {
            let path = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let max_iter: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(100);
            run_from_file(path, max_iter);
        }
        "from-files" => {
            let max_iter: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100);
            let paths: Vec<&str> = args.iter().skip(3).map(|s| s.as_str()).collect();
            run_from_files(&paths, max_iter);
        }
        _ => {
            eprintln!("usage: e207-rustc-graft <mode> [args...]");
            eprintln!("  modes: self-test | from-corpus N MAX_ITER | from-decode PATH MAX_ITER | inline SRC MAX_ITER");
            std::process::exit(2);
        }
    }
    println!("=== E207 END ===");
}

fn run_self_test() {
    println!("\n── self-test: rustc gate + delete repair + graft repair ──");

    // 1) rustc gate: OK サンプル
    let ok_src = "fn main() { println!(\"hi\"); }";
    let r = rustc_gate::rustc_check(ok_src);
    println!("[gate] OK sample: errors={}, codes={:?}", r.n_errors, r.error_codes());
    assert_eq!(r.n_errors, 0, "OK sample must have 0 errors");

    // 2) rustc gate: NG サンプル (typo)
    let ng_src = "fn main() { prntln!(\"hi\"); }";
    let r = rustc_gate::rustc_check(ng_src);
    println!("[gate] NG sample: errors={}, codes={:?}", r.n_errors, r.error_codes());
    assert!(r.n_errors > 0, "NG sample must have >0 errors");

    // 3) graft pool: corpus から抽出
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());

    // 4) 削除 hill climb: 1 余分行を削れば通る sample
    let dirty = "use std::io;\nlet x = 1;\nfn main() { println!(\"hi\"); }";
    let (repaired, n_iter, hist) = repair_delete::repair(dirty, 50);
    let final_check = rustc_gate::rustc_check(&repaired);
    println!("[delete] iter={}, init→final errors: {} → {}, hist={:?}",
        n_iter, hist.first().copied().unwrap_or(0), final_check.n_errors, hist);
    println!("[delete] repaired:\n{}", repaired);

    // 5) graft hill climb: typo を含む sample (コーパス置換で復活させる難易度高 → 試行)
    let typo = "fn main() {\n    prntln!(\"hi\");\n}";
    let (repaired, n_iter, hist) = repair_graft::repair(typo, &pool, 30);
    let final_check = rustc_gate::rustc_check(&repaired);
    println!("[graft] iter={}, init→final errors: {} → {}, hist={:?}",
        n_iter, hist.first().copied().unwrap_or(0), final_check.n_errors, hist);
}

fn run_from_corpus(n: usize, max_iter: u32) {
    println!("\n── from-corpus: {} sample × delete + graft ──", n);
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());

    let samples = sample_corpus_snippets(n);
    println!("[corpus] sampled {} snippets", samples.len());

    let mut pass_init = 0u32;
    let mut pass_delete = 0u32;
    let mut pass_graft = 0u32;
    let mut step_sum = 0u32;
    let mut step_cnt = 0u32;

    println!("\n  idx | init_err | del_err | del_iter | graft_err | graft_iter | status");
    println!("  ----+----------+---------+----------+-----------+------------+--------");
    for (i, src) in samples.iter().enumerate() {
        let init = rustc_gate::rustc_check(src);
        if init.n_errors == 0 { pass_init += 1; }

        let (s1, it1, _) = repair_delete::repair(src, max_iter);
        let r1 = rustc_gate::rustc_check(&s1);
        if r1.n_errors == 0 { pass_delete += 1; }

        let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
        let r2 = rustc_gate::rustc_check(&s2);
        if r2.n_errors == 0 {
            pass_graft += 1;
            step_sum += it1 + it2;
            step_cnt += 1;
        }

        let status = if r2.n_errors == 0 { "PASS" } else { "FAIL" };
        println!("  {:>3} | {:>8} | {:>7} | {:>8} | {:>9} | {:>10} | {}",
            i, init.n_errors, r1.n_errors, it1, r2.n_errors, it2, status);
    }

    println!("\n  --- summary ---");
    println!("  initial pass: {}/{} = {}%", pass_init, n, pass_init * 100 / n.max(1) as u32);
    println!("  +delete pass: {}/{} = {}%", pass_delete, n, pass_delete * 100 / n.max(1) as u32);
    println!("  +graft  pass: {}/{} = {}%", pass_graft, n, pass_graft * 100 / n.max(1) as u32);
    if step_cnt > 0 {
        println!("  avg total iter (PASS only): {}", step_sum / step_cnt);
    }
}

fn run_from_corpus_dump(out_dir: &str, n: usize, max_iter: u32) {
    println!("\n── from-corpus-dump: {} sample → {} ──", n, out_dir);
    let _ = fs::create_dir_all(out_dir);
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());
    let samples = sample_corpus_snippets(n);
    println!("[corpus] sampled {} snippets", samples.len());

    let mut idx_lines: Vec<String> = Vec::new();
    idx_lines.push("idx\tinit_err\tpost_err\tdel_iter\tgraft_iter\tlen_orig\tlen_post\tstatus".to_string());

    for (i, src) in samples.iter().enumerate() {
        let init = rustc_gate::rustc_check(src);
        let (s1, it1, _) = repair_delete::repair(src, max_iter);
        let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
        let r2 = rustc_gate::rustc_check(&s2);
        let status = if r2.n_errors == 0 { "PASS" } else { "FAIL" };
        let path = format!("{}/repaired_{:03}.rs", out_dir, i);
        let _ = fs::write(&path, &s2);
        let orig_path = format!("{}/orig_{:03}.rs", out_dir, i);
        let _ = fs::write(&orig_path, src);
        idx_lines.push(format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            i, init.n_errors, r2.n_errors, it1, it2, src.len(), s2.len(), status));
        println!("  [{:>3}] init={} post={} status={} → {}", i, init.n_errors, r2.n_errors, status, path);
    }
    let index_path = format!("{}/index.txt", out_dir);
    let _ = fs::write(&index_path, idx_lines.join("\n"));
    println!("\n[dump] index written to {}", index_path);
}

fn run_from_decode(path: &str, max_iter: u32) {
    println!("\n── from-decode: {} ──", path);
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());

    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => { eprintln!("read decode.txt: {e}"); return; }
    };
    let snippets = extract_decode_previews(&text);
    println!("[decode] extracted {} previews", snippets.len());

    let mut pass = 0u32;
    let n = snippets.len() as u32;
    println!("\n  idx | init_err | repaired_err | iter | preview");
    println!("  ----+----------+--------------+------+--------");
    for (i, s) in snippets.iter().enumerate() {
        let init = rustc_gate::rustc_check(s);
        let (s1, it1, _) = repair_delete::repair(s, max_iter);
        let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
        let r2 = rustc_gate::rustc_check(&s2);
        if r2.n_errors == 0 { pass += 1; }
        let prev: String = s.chars().take(40).collect();
        println!("  {:>3} | {:>8} | {:>12} | {:>4} | {}",
            i, init.n_errors, r2.n_errors, it1 + it2, prev);
    }
    println!("\n  --- summary --- pass: {}/{}", pass, n);
}

fn run_from_file(path: &str, max_iter: u32) {
    println!("\n── from-file: {} ──", path);
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => { eprintln!("read {}: {}", path, e); return; }
    };
    let src = String::from_utf8_lossy(&bytes).into_owned();
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());
    let init = rustc_gate::rustc_check(&src);
    println!("[init] errors = {} bytes = {}", init.n_errors, src.len());
    let (s1, it1, _) = repair_delete::repair(&src, max_iter);
    let r1 = rustc_gate::rustc_check(&s1);
    println!("[delete] iter={} errors={} → {} bytes={}",
        it1, init.n_errors, r1.n_errors, s1.len());
    let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
    let r2 = rustc_gate::rustc_check(&s2);
    println!("[graft]  iter={} errors={} → {} bytes={}",
        it2, r1.n_errors, r2.n_errors, s2.len());
    let status = if r2.n_errors == 0 { "PASS" } else { "FAIL" };
    println!("[final] {} errors={} total_iter={}", status, r2.n_errors, it1 + it2);
    let preview: String = s2.chars().take(200).collect();
    println!("[output preview] {}", preview);
}

fn run_from_files(paths: &[&str], max_iter: u32) {
    println!("\n── from-files: {} files, max_iter={} ──", paths.len(), max_iter);
    let pool = graft_pool::build_pools_from_corpus();
    println!("[pool] use={}, fn={}, type={}", pool.uses.len(), pool.fns.len(), pool.types.len());

    let mut pass = 0u32;
    println!("\n  idx | label                              | bytes | init | del  | graft| iter | status");
    println!("  ----+------------------------------------+-------+------+------+------+------+--------");
    for (i, path) in paths.iter().enumerate() {
        let bytes = match fs::read(path) { Ok(b) => b, Err(_) => continue };
        let src = String::from_utf8_lossy(&bytes).into_owned();
        let label: String = Path::new(path).file_name()
            .map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        let init = rustc_gate::rustc_check(&src);
        let (s1, it1, _) = repair_delete::repair(&src, max_iter);
        let r1 = rustc_gate::rustc_check(&s1);
        let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
        let r2 = rustc_gate::rustc_check(&s2);
        if r2.n_errors == 0 { pass += 1; }
        let status = if r2.n_errors == 0 { "PASS" } else { "FAIL" };
        let label_short: String = label.chars().take(34).collect();
        println!("  {:>3} | {:<34} | {:>5} | {:>4} | {:>4} | {:>4} | {:>4} | {}",
            i, label_short, src.len(), init.n_errors, r1.n_errors, r2.n_errors, it1 + it2, status);
    }
    println!("\n  --- summary --- pass: {}/{}", pass, paths.len());
}

fn run_inline(src: &str, max_iter: u32) {
    println!("\n── inline ──");
    let pool = graft_pool::build_pools_from_corpus();
    let init = rustc_gate::rustc_check(src);
    println!("[init] errors = {}", init.n_errors);
    let (s1, it1, _) = repair_delete::repair(src, max_iter);
    let (s2, it2, _) = repair_graft::repair(&s1, &pool, max_iter);
    let r2 = rustc_gate::rustc_check(&s2);
    println!("[final] errors = {} after {} iter (delete={}, graft={})",
        r2.n_errors, it1 + it2, it1, it2);
    println!("[output]\n{}", s2);
}

// ── helpers ──

fn sample_corpus_snippets(n: usize) -> Vec<String> {
    // corpus から関数定義 1 個を 1 sample として n 個取得 (各々独立コンパイル可能になるよう簡易化)
    let pool = graft_pool::build_pools_from_corpus();
    let mut out: Vec<String> = Vec::new();
    for f in pool.fns.iter().take(n) {
        out.push(f.clone());
    }
    out
}

fn extract_decode_previews(text: &str) -> Vec<String> {
    // E185 decode.txt から `preview: "..."` 行を抽出 (Rust corpus 部分のみ)
    let mut out: Vec<String> = Vec::new();
    let mut in_rust = false;
    for line in text.lines() {
        if line.contains("BITRAG_CORPUS = rust") { in_rust = true; continue; }
        if line.contains("BITRAG_CORPUS = ") && !line.contains("rust") { in_rust = false; }
        if in_rust {
            if let Some(rest) = line.trim_start().strip_prefix("preview: \"") {
                if let Some(end) = rest.rfind('"') {
                    let s = unescape(&rest[..end]);
                    if !s.is_empty() { out.push(s); }
                }
            }
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => { out.push('\\'); out.push(other); }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn _unused(_: &Path) {}
