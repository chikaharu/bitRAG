// E200 dataset.rs — SWE-bench Lite loader + unified diff patch parser
// 公理 A0: f32/f64 禁止。

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::corpus::Sample;

/// instances.jsonl の 1 行
#[derive(Debug)]
struct Instance {
    instance_id: String,
    patch: String,
}

/// 自前の最小 JSON 文字列値抽出 (依存ゼロのため)。
/// 行は必ず単一オブジェクトで、各値は string と仮定。エスケープは \" \\ \n \t \r \uXXXX のみ。
fn parse_jsonl_line(line: &str) -> Option<Instance> {
    let id = extract_string_field(line, "instance_id")?;
    let patch = extract_string_field(line, "patch")?;
    Some(Instance { instance_id: id, patch })
}

fn extract_string_field(s: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let start = s.find(&needle)? + needle.len();
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = start;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\\' {
            if i + 1 >= bytes.len() {
                return None;
            }
            let e = bytes[i + 1];
            match e {
                b'"' => { out.push('"'); i += 2; }
                b'\\' => { out.push('\\'); i += 2; }
                b'n' => { out.push('\n'); i += 2; }
                b'r' => { out.push('\r'); i += 2; }
                b't' => { out.push('\t'); i += 2; }
                b'/' => { out.push('/'); i += 2; }
                b'b' => { out.push('\u{0008}'); i += 2; }
                b'f' => { out.push('\u{000C}'); i += 2; }
                b'u' => {
                    if i + 6 > bytes.len() { return None; }
                    let hex = std::str::from_utf8(&bytes[i+2..i+6]).ok()?;
                    let cp = u32::from_str_radix(hex, 16).ok()?;
                    if let Some(c) = char::from_u32(cp) {
                        out.push(c);
                    }
                    i += 6;
                }
                _ => { out.push(e as char); i += 2; }
            }
        } else if c == b'"' {
            return Some(out);
        } else {
            out.push(c as char);
            i += 1;
        }
    }
    None
}

/// unified diff の patch から「全 - 行を連結したもの = buggy」「全 + 行を連結したもの = fixed」を作る。
/// (ファイル全体ではなく hunks のみ。これは bitRAG 検索の観点では十分。)
pub fn split_patch(patch: &str) -> (Vec<u8>, Vec<u8>) {
    let mut buggy = String::new();
    let mut fixed = String::new();
    let mut in_hunk = false;
    for line in patch.split('\n') {
        // hunk header
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        // file headers / index lines
        if line.starts_with("diff ") || line.starts_with("index ")
            || line.starts_with("--- ") || line.starts_with("+++ ")
            || line.starts_with("new file mode") || line.starts_with("deleted file mode")
            || line.starts_with("rename ") || line.starts_with("similarity ")
            || line.starts_with("dissimilarity ") || line.starts_with("Binary ")
        {
            in_hunk = false;
            continue;
        }
        if !in_hunk { continue; }
        if let Some(rest) = line.strip_prefix('-') {
            buggy.push_str(rest);
            buggy.push('\n');
        } else if let Some(rest) = line.strip_prefix('+') {
            fixed.push_str(rest);
            fixed.push('\n');
        } else if let Some(rest) = line.strip_prefix(' ') {
            // context: 両方に入れる (周辺コードの類似性確保)
            buggy.push_str(rest);
            buggy.push('\n');
            fixed.push_str(rest);
            fixed.push('\n');
        }
    }
    (buggy.into_bytes(), fixed.into_bytes())
}

pub fn load_swe_bench_lite<P: AsRef<Path>>(path: P) -> std::io::Result<Vec<Sample>> {
    let f = File::open(path)?;
    let r = BufReader::new(f);
    let mut out = Vec::new();
    for line in r.lines() {
        let line = line?;
        if line.trim().is_empty() { continue; }
        let inst = match parse_jsonl_line(&line) {
            Some(x) => x,
            None => continue,
        };
        let (buggy, fixed) = split_patch(&inst.patch);
        if buggy.is_empty() || fixed.is_empty() { continue; }
        out.push(Sample {
            id: inst.instance_id,
            buggy,
            fixed,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_simple_patch() {
        let p = "diff --git a/x.py b/x.py\n--- a/x.py\n+++ b/x.py\n@@ -1,3 +1,3 @@\n ctx\n-old\n+new\n ctx2\n";
        let (b, f) = split_patch(p);
        assert_eq!(std::str::from_utf8(&b).unwrap(), "ctx\nold\nctx2\n");
        assert_eq!(std::str::from_utf8(&f).unwrap(), "ctx\nnew\nctx2\n");
    }

    #[test]
    fn parse_minimal_jsonl() {
        let line = r#"{"instance_id":"abc","repo":"x/y","base_commit":"deadbeef","patch":"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n"}"#;
        let inst = parse_jsonl_line(line).unwrap();
        assert_eq!(inst.instance_id, "abc");
        assert!(inst.patch.contains("-a"));
    }
}
