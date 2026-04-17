//! E87 — rustc tests/ui/ ベンチマークデータセット収集
//!
//! パイプライン:
//!   /tmp/rust-src/tests/ui/**/*.rs
//!   → フィルタ (size/lines/auxiliary/feature/label)
//!   → 決定論的サンプリング (各クラス最大 200 件)
//!   → rustc 実動検証 (actual_ok)
//!   → dataset-rustc-ui/{pass,fail}/ にコピー
//!   → manifest.tsv 生成
//!
//! 禁止: silent fallback / ハイパーパラメータ / 外部API

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const UI_DIR: &str = "/tmp/rust-src/tests/ui";
const OUT_PASS: &str = "artifacts/bitrag/dataset-rustc-ui/pass";
const OUT_FAIL: &str = "artifacts/bitrag/dataset-rustc-ui/fail";
const MANIFEST: &str = "artifacts/bitrag/dataset-rustc-ui/manifest.tsv";
const MAX_BYTES: u64 = 10_240; // 10 KB
const MAX_LINES: usize = 300;
const MAX_PER_CLASS: usize = 200;

// E38 との重複を除外するためのファイル名集合
const E38_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";

// ─────────────────────────────────────────────────────────────────────────────
// §1 ファイルスキャン
// ─────────────────────────────────────────────────────────────────────────────

fn scan_rs_files(dir: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    scan_recursive(Path::new(dir), &mut out);
    out.sort();
    out
}

fn scan_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let rd = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("scan_recursive: cannot read {}: {e}", dir.display()));
    for entry in rd {
        let e = entry.unwrap_or_else(|e| panic!("dir entry error: {e}"));
        let p = e.path();
        if p.is_dir() {
            scan_recursive(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// §2 フィルタ
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
enum Label {
    Pass,
    Fail,
}

struct FileInfo {
    path: PathBuf,
    label: Label,
    bytes: u64,
    line_count: usize,
    has_feature: bool,
    annotations: String,
}

fn classify(path: &Path) -> Option<FileInfo> {
    // 親ディレクトリが "auxiliary" なら補助ファイル → スキップ
    if path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        == Some("auxiliary")
    {
        return None;
    }

    let meta = fs::metadata(path)
        .unwrap_or_else(|e| panic!("metadata {}: {e}", path.display()));
    let bytes = meta.len();
    if bytes > MAX_BYTES || bytes == 0 {
        return None;
    }

    let content = fs::read_to_string(path)
        .unwrap_or_else(|_| return String::new()); // UTF-8 decode fail → skip
    if content.is_empty() {
        return None;
    }

    let line_count = content.lines().count();
    if line_count > MAX_LINES {
        return None;
    }

    // #![feature(...)] → nightly-only の可能性 → スキップ
    let has_feature = content.contains("#![feature(");
    if has_feature {
        return None;
    }

    // 補助ファイル・外部クレート依存があるものはスキップ (rustc 単体で完結しない)
    if content.contains("//@ aux-build:")
        || content.contains("// aux-build:")
        || content.contains("//@ build-aux-docs")
        || content.contains("//@ aux-crate")
        || content.contains("// aux-crate")
        || content.contains("extern crate ")
    {
        return None;
    }

    // ignore / only- 系ディレクティブ (環境依存) はスキップ
    if content.contains("//@ ignore-")
        || content.contains("// ignore-")
        || content.contains("//@ only-")
    {
        return None;
    }

    // ラベル判定
    let is_pass = content.contains("//@ run-pass")
        || content.contains("//@ check-pass")
        || content.contains("// run-pass")
        || content.contains("// check-pass");

    // fail: //~ ERROR があり pass アノテーションがない
    let has_error_anno = content.contains("//~ ERROR") || content.contains("//~^ ERROR") || content.contains("//~| ERROR");
    let is_fail = has_error_anno && !is_pass;

    let label = if is_pass {
        Label::Pass
    } else if is_fail {
        Label::Fail
    } else {
        return None; // どちらでもない
    };

    // アノテーション収集
    let mut annos: Vec<&str> = Vec::new();
    if is_pass { annos.push("pass"); }
    if has_error_anno { annos.push("error-anno"); }
    let annotations = annos.join(",");

    Some(FileInfo {
        path: path.to_path_buf(),
        label,
        bytes,
        line_count,
        has_feature,
        annotations,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// §3 決定論的サンプリング (ファイルパスの 32-bit ハッシュでソート、先頭 N 件)
// ─────────────────────────────────────────────────────────────────────────────

fn hash32(s: &str) -> u32 {
    // FNV-1a 32-bit
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn deterministic_sample(files: Vec<FileInfo>, max_n: usize) -> Vec<FileInfo> {
    let mut ranked: Vec<(u32, FileInfo)> = files
        .into_iter()
        .map(|f| {
            let h = hash32(f.path.to_str().unwrap_or(""));
            (h, f)
        })
        .collect();
    ranked.sort_by_key(|(h, _)| *h);
    ranked.truncate(max_n);
    ranked.into_iter().map(|(_, f)| f).collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// §4 rustc 実動検証
// ─────────────────────────────────────────────────────────────────────────────

fn rustc_check(src_path: &Path) -> bool {
    let tmp = format!(
        "/tmp/e87_{}.meta",
        hash32(src_path.to_str().unwrap_or("x"))
    );
    let _ = fs::remove_file(&tmp);

    let content = fs::read_to_string(src_path)
        .unwrap_or_else(|e| panic!("rustc_check read {}: {e}", src_path.display()));

    // UI テスト専用アノテーション行を除去して tmpfile に書く
    let cleaned: String = content
        .lines()
        .filter(|l| {
            !l.trim_start().starts_with("//~")
                && !l.trim_start().starts_with("//@ ")
                && !l.trim_start().starts_with("// run-pass")
                && !l.trim_start().starts_with("// check-pass")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let tmp_src = format!("/tmp/e87_{}.rs", hash32(src_path.to_str().unwrap_or("x")));
    fs::write(&tmp_src, &cleaned)
        .unwrap_or_else(|e| panic!("write tmp {tmp_src}: {e}"));

    // fn main() があるなら bin、なければ lib
    let crate_type = if cleaned.contains("fn main()") { "bin" } else { "lib" };

    let out = Command::new("rustc")
        .args([
            "--edition", "2021",
            "--crate-type", crate_type,
            "-A", "warnings",
            "--emit=metadata",
            "-o", &tmp,
            &tmp_src,
        ])
        .output()
        .unwrap_or_else(|e| panic!("rustc spawn: {e}"));

    let _ = fs::remove_file(&tmp);
    let _ = fs::remove_file(&tmp_src);

    out.status.success()
}

// ─────────────────────────────────────────────────────────────────────────────
// §5 E38 重複チェック
// ─────────────────────────────────────────────────────────────────────────────

fn e38_basenames() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(E38_DIR) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    out.insert(stem.to_string());
                }
            }
        }
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_PASS)
        .unwrap_or_else(|e| panic!("mkdir {OUT_PASS}: {e}"));
    fs::create_dir_all(OUT_FAIL)
        .unwrap_or_else(|e| panic!("mkdir {OUT_FAIL}: {e}"));

    println!("E87: スキャン中 {UI_DIR} ...");
    let all_rs = scan_rs_files(UI_DIR);
    println!("総 .rs ファイル数: {}", all_rs.len());

    let e38 = e38_basenames();
    println!("E38 除外リスト: {} ファイル", e38.len());

    // §2 分類
    let mut pass_files: Vec<FileInfo> = Vec::new();
    let mut fail_files: Vec<FileInfo> = Vec::new();
    let mut skipped = 0usize;

    for path in &all_rs {
        // E38 重複除外 (basename 一致)
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if e38.contains(&stem) {
            skipped += 1;
            continue;
        }
        match classify(path) {
            Some(info) if info.label == Label::Pass => pass_files.push(info),
            Some(info) => fail_files.push(info),
            None => {}
        }
    }

    println!(
        "分類: pass={} fail={} E38重複スキップ={skipped}",
        pass_files.len(),
        fail_files.len()
    );

    // §3 サンプリング
    let pass_sample = deterministic_sample(pass_files, MAX_PER_CLASS);
    let fail_sample = deterministic_sample(fail_files, MAX_PER_CLASS);
    println!(
        "サンプリング後: pass={} fail={}",
        pass_sample.len(),
        fail_sample.len()
    );

    // §4 rustc 検証 + コピー + manifest 行生成
    let mut manifest = String::from(
        "path\tlabel\tactual_ok\tbytes\tline_count\thas_feature\tannotations\n",
    );

    let mut pass_ok = 0usize;
    let mut pass_ng = 0usize;
    let mut fail_ok = 0usize;
    let mut fail_ng = 0usize;
    let mut used_names: BTreeSet<String> = BTreeSet::new();

    for (files, label_str, out_dir) in [
        (&pass_sample, "pass", OUT_PASS),
        (&fail_sample, "fail", OUT_FAIL),
    ] {
        for info in files {
            let actual_ok = rustc_check(&info.path);
            let fname_base = info
                .path
                .file_name()
                .unwrap_or_else(|| panic!("no filename: {}", info.path.display()))
                .to_str()
                .unwrap_or_else(|| panic!("non-UTF8 filename"))
                .to_string();
            // 衝突回避: 同名ファイルには _N サフィックスを付ける
            let fname = if used_names.contains(&fname_base) {
                let stem = fname_base.trim_end_matches(".rs");
                let mut n = 2u32;
                loop {
                    let candidate = format!("{stem}_{n}.rs");
                    if !used_names.contains(&candidate) {
                        break candidate;
                    }
                    n += 1;
                }
            } else {
                fname_base.clone()
            };
            used_names.insert(fname.clone());
            let dst = format!("{out_dir}/{fname}");

            fs::copy(&info.path, &dst)
                .unwrap_or_else(|e| panic!("copy {} → {dst}: {e}", info.path.display()));

            manifest.push_str(&format!(
                "{dst}\t{label_str}\t{actual_ok}\t{}\t{}\t{}\t{}\n",
                info.bytes,
                info.line_count,
                info.has_feature,
                info.annotations
            ));

            match (label_str, actual_ok) {
                ("pass", true) => pass_ok += 1,
                ("pass", false) => pass_ng += 1,
                ("fail", true) => fail_ok += 1,
                _ => fail_ng += 1,
            }

            let mark = if actual_ok { "✓" } else { "✗" };
            println!("{mark} [{label_str}] {fname} ({} bytes)", info.bytes);
        }
    }

    fs::write(MANIFEST, &manifest)
        .unwrap_or_else(|e| panic!("write manifest: {e}"));

    println!("\n═══ E87 完了 ═══");
    println!("pass: actual_ok={pass_ok} actual_fail={pass_ng} (ラベル精度={:.1}%)", 100.0 * pass_ok as f64 / (pass_ok + pass_ng).max(1) as f64);
    println!("fail: actual_ok={fail_ok} actual_fail={fail_ng} (ラベル精度={:.1}%)", 100.0 * fail_ng as f64 / (fail_ok + fail_ng).max(1) as f64);
    println!("manifest → {MANIFEST}");
}
