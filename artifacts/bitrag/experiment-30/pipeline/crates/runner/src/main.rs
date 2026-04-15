//! bitrag-runner — パイプライン実行エンジン
//!
//! libloading で bitrag-modes.so を動的ロードし、モード関数を呼び出す。
//! UNIX パイプのように各段を JSON で接続できる。
//!
//! 使い方:
//!   # 単発モード呼び出し
//!   bitrag compress --mode e --lib ./libbitrag_modes.so \
//!     --corpus corpus.txt --query "比喩談としてこれほど" \
//!     --max-docs 4 --cov 0.9
//!
//!   # 全モード比較 (テーブル表示)
//!   bitrag compare --lib ./libbitrag_modes.so \
//!     --corpus corpus.txt --query "..."
//!
//!   # stdin → stdout パイプ
//!   echo '{"query":"...","corpus_path":"..."}' \
//!     | bitrag pipe --lib ./libbitrag_modes.so --mode e

use libloading::{Library, Symbol};
use std::ffi::{CString, CStr};
use std::os::raw::c_char;

// C ABI 関数シグネチャ
type CompressFn = unsafe extern "C" fn(*const c_char, *mut c_char, usize) -> i32;
type ListModesFn = extern "C" fn(*mut c_char, usize) -> i32;

const OUT_BUF_SIZE: usize = 1 << 20; // 1 MiB — LLM コンテキストにも十分

struct Modes {
    _lib: Library, // ライフタイム管理: ドロップで .so をアンロード
    compress_b: CompressFn,
    compress_c: CompressFn,
    compress_d: CompressFn,
    compress_e: CompressFn,
    compress_f: CompressFn,
}

impl Modes {
    /// .so を動的ロードしてシンボルを取得
    ///
    /// ポイント: Library のライフタイム中のみシンボルが有効。
    ///   `_lib` フィールドで所有権を保持することで
    ///   関数ポインタの有効期間を保証する。
    unsafe fn load(lib_path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let lib = Library::new(lib_path)?;

        // SAFETY: 関数シグネチャはライブラリ側の #[no_mangle] extern "C" と一致
        let compress_b: Symbol<CompressFn> = lib.get(b"compress_mode_b\0")?;
        let compress_c: Symbol<CompressFn> = lib.get(b"compress_mode_c\0")?;
        let compress_d: Symbol<CompressFn> = lib.get(b"compress_mode_d\0")?;
        let compress_e: Symbol<CompressFn> = lib.get(b"compress_mode_e\0")?;
        let compress_f: Symbol<CompressFn> = lib.get(b"compress_mode_f\0")?;

        // Symbol から生ポインタを取り出し Modes に保存
        // (_lib も一緒に move することで .so が生きている間だけ呼べる)
        Ok(Modes {
            compress_b: *compress_b,
            compress_c: *compress_c,
            compress_d: *compress_d,
            compress_e: *compress_e,
            compress_f: *compress_f,
            _lib: lib,
        })
    }

    fn call(&self, mode: &str, input_json: &str) -> Result<String, String> {
        let c_input = CString::new(input_json).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; OUT_BUF_SIZE];

        let fn_ptr: CompressFn = match mode {
            "b" => self.compress_b,
            "c" => self.compress_c,
            "d" => self.compress_d,
            "e" => self.compress_e,
            "f" => self.compress_f,
            _   => return Err(format!("unknown mode: {mode}")),
        };

        let rc = unsafe {
            fn_ptr(c_input.as_ptr(), buf.as_mut_ptr() as *mut c_char, OUT_BUF_SIZE)
        };

        let s = unsafe {
            CStr::from_ptr(buf.as_ptr() as *const c_char)
                .to_str().unwrap_or("").to_string()
        };

        if rc == 0 { Ok(s) } else { Err(s) }
    }
}

// ─── CLI ───────────────────────────────────────────────────────────

fn usage() {
    eprintln!("bitrag <subcommand> [options]");
    eprintln!();
    eprintln!("  compress  --mode <b|c|d|e|f>");
    eprintln!("            --lib  <path/to/libbitrag_modes.so>");
    eprintln!("            --corpus <corpus.txt>");
    eprintln!("            --query  <クエリ文字列>");
    eprintln!("            [--max-docs 4] [--cov 0.9]");
    eprintln!();
    eprintln!("  compare   --lib ... --corpus ... --query ...");
    eprintln!("            全モード (B/C/D/E/F) を並べて比較");
    eprintln!();
    eprintln!("  pipe      --lib ... --mode <b|c|d|e|f>");
    eprintln!("            stdin から JSON を読み stdout へ出力");
    eprintln!("            入力 JSON: {{\"corpus_path\":\"...\",\"query\":\"...\",");
    eprintln!("                        \"max_docs\":4,\"cov_thr\":0.9}}");
}

fn parse_args(args: &[String]) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with("--") {
            let key = args[i][2..].to_string();
            let val = args.get(i + 1).cloned().unwrap_or_default();
            map.insert(key, val);
            i += 2;
        } else { i += 1; }
    }
    map
}

fn main() {
    let all_args: Vec<String> = std::env::args().collect();
    if all_args.len() < 2 { usage(); return; }

    let subcmd = &all_args[1];
    let args = parse_args(&all_args[2..]);

    let lib_path = args.get("lib").map(String::as_str)
        .unwrap_or("./libbitrag_modes.so");

    // ── .so を動的ロード ────────────────────────────────────────
    let modes = match unsafe { Modes::load(lib_path) } {
        Ok(m) => m,
        Err(e) => {
            eprintln!("dynamic load error: {e}");
            eprintln!("  lib_path = {lib_path}");
            std::process::exit(1);
        }
    };

    eprintln!("[bitrag-runner] loaded: {lib_path}");

    match subcmd.as_str() {

        // ── compress: 指定モードを1回実行 ──────────────────────
        "compress" => {
            let mode    = args.get("mode").map(String::as_str).unwrap_or("b");
            let corpus  = args.get("corpus").cloned().unwrap_or_default();
            let query   = args.get("query").cloned().unwrap_or_default();
            let max_docs = args.get("max-docs").and_then(|v| v.parse().ok()).unwrap_or(4usize);
            let cov_thr  = args.get("cov").and_then(|v| v.parse().ok()).unwrap_or(0.9f64);
            let pseudo   = args.contains_key("pseudo");

            let input = serde_json::json!({
                "corpus_path": corpus,
                "query":       query,
                "max_docs":    max_docs,
                "cov_thr":     cov_thr,
                "pseudo":      pseudo,
            }).to_string();

            match modes.call(mode, &input) {
                Ok(out)  => println!("{out}"),
                Err(err) => { eprintln!("error: {err}"); std::process::exit(1); }
            }
        }

        // ── compare: 全モードを並べて差分を表示 ────────────────
        "compare" => {
            let corpus  = args.get("corpus").cloned().unwrap_or_default();
            let query   = args.get("query").cloned().unwrap_or_default();
            let max_docs = args.get("max-docs").and_then(|v| v.parse().ok()).unwrap_or(4usize);
            let cov_thr  = args.get("cov").and_then(|v| v.parse().ok()).unwrap_or(0.9f64);
            let pseudo   = args.contains_key("pseudo");

            let input = serde_json::json!({
                "corpus_path": corpus,
                "query":       query,
                "max_docs":    max_docs,
                "cov_thr":     cov_thr,
                "pseudo":      pseudo,
            }).to_string();

            let labels = [
                ("b", "B:plain"),
                ("c", "C:branch"),
                ("d", "D:cont"),
                ("e", "E:fiction"),
                ("f", "F:torus"),
            ];

            println!("クエリ: {query}");
            println!("{:-<70}", "");
            println!("{:<12} {:>6}  {:>6}  passages", "Mode", "chars", "info%");
            println!("{:-<70}", "");

            for (mode, label) in &labels {
                match modes.call(mode, &input) {
                    Ok(out) => {
                        let v: serde_json::Value = serde_json::from_str(&out).unwrap_or_default();
                        let chars = v["chars"].as_u64().unwrap_or(0);
                        let info  = v["info"].as_f64().unwrap_or(0.0) * 100.0;
                        let n_fic = v["n_fic"].as_u64().unwrap_or(0);
                        let passages = v["passages"].as_str().unwrap_or("").to_string();
                        let fic_str = if *mode == "e" { format!(" nFic={n_fic}") } else { String::new() };
                        println!("{:<12} {:>6}  {:>5.1}%{}", label, chars, info, fic_str);
                        for line in passages.lines() { println!("  {line}"); }
                        println!();
                    }
                    Err(e) => println!("{label}: ERROR — {e}"),
                }
            }
        }

        // ── pipe: stdin → JSON → compress → stdout ──────────────
        "pipe" => {
            let mode = args.get("mode").map(String::as_str).unwrap_or("b");

            use std::io::BufRead;
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let line = line.expect("stdin read error");
                if line.trim().is_empty() { continue; }
                match modes.call(mode, &line) {
                    Ok(out)  => println!("{out}"),
                    Err(err) => eprintln!("error: {err}"),
                }
            }
        }

        _ => { usage(); }
    }
}
