// rustc compile gate
// 任意の Rust 文字列を tempfile に書き出し、`rustc --emit=metadata` で構文/型検査を行う
// stderr から error 行を整数カウント + エラーコードを抽出

use std::fs;
use std::io::Write;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct RustcResult {
    pub n_errors: u32,
    pub errs: Vec<RustcErr>,
    pub stderr_raw: String,
}

#[derive(Debug, Clone)]
pub struct RustcErr {
    pub line: u32,
    pub col: u32,
    pub code: Option<String>,
    pub msg_head: String,
}

impl RustcResult {
    pub fn error_codes(&self) -> Vec<String> {
        let mut codes: Vec<String> = self.errs.iter()
            .filter_map(|e| e.code.clone())
            .collect();
        codes.sort();
        codes.dedup();
        codes
    }
}

pub fn rustc_version() -> String {
    Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "rustc not found".to_string())
}

pub fn rustc_check(src: &str) -> RustcResult {
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmpdir = std::env::temp_dir();
    let in_path = tmpdir.join(format!("e207_{pid}_{seq}.rs"));
    let out_path = tmpdir.join(format!("e207_{pid}_{seq}.rmeta"));

    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);

    {
        let mut f = match fs::File::create(&in_path) {
            Ok(f) => f,
            Err(e) => return RustcResult { n_errors: 999, errs: vec![], stderr_raw: format!("tmp create: {e}") },
        };
        if let Err(e) = f.write_all(src.as_bytes()) {
            return RustcResult { n_errors: 999, errs: vec![], stderr_raw: format!("tmp write: {e}") };
        }
    }

    let out = Command::new("rustc")
        .arg("--edition").arg("2021")
        .arg("--emit").arg("metadata")
        .arg("--crate-type").arg("lib")
        .arg("--error-format").arg("short")
        .arg("-A").arg("warnings")
        .arg("-o").arg(&out_path)
        .arg(&in_path)
        .output();

    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);

    let out = match out {
        Ok(o) => o,
        Err(e) => return RustcResult { n_errors: 999, errs: vec![], stderr_raw: format!("spawn rustc: {e}") },
    };
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    parse_short_errors(&stderr, &in_path.to_string_lossy())
}

fn parse_short_errors(stderr: &str, in_path: &str) -> RustcResult {
    // short format: "<file>:<line>:<col>: error[E0XXX]: <msg>"  もしくは error: <msg>
    let mut errs: Vec<RustcErr> = Vec::new();
    for line in stderr.lines() {
        let trimmed = line.trim_start();
        let after_path = if trimmed.starts_with(in_path) {
            &trimmed[in_path.len()..]
        } else {
            continue;
        };
        // ":<line>:<col>: error..."
        let after = after_path.trim_start_matches(':');
        let mut it = after.splitn(3, ':');
        let line_n: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let col_n: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let rest = it.next().unwrap_or("").trim_start();
        if !rest.starts_with("error") { continue; }
        let after_err = rest.trim_start_matches("error");
        // error[E0XXX]: msg
        let (code, msg) = if let Some(rest) = after_err.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let c = rest[..end].to_string();
                let m = rest[end+1..].trim_start_matches(':').trim().to_string();
                (Some(c), m)
            } else { (None, after_err.to_string()) }
        } else {
            (None, after_err.trim_start_matches(':').trim().to_string())
        };
        let msg_head: String = msg.chars().take(80).collect();
        errs.push(RustcErr { line: line_n, col: col_n, code, msg_head });
    }
    let n = errs.len() as u32;
    RustcResult { n_errors: n, errs, stderr_raw: stderr.to_string() }
}
