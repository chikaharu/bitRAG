//! E84 — Object Bit Capsule + Rust コード生成器
//!
//! パイプライン:
//!   UTF-8 ソース文字列
//!   → n4_gram_circ (循環 4-bit gram トークナイザ)
//!   → ObjectCapsule ([u64; 16], 1024-bit)
//!   → xnor_l1 で buggy↔gold 距離
//!   → decode_to_stub → Rust stub コード → rustc 検証
//!
//! 禁止: λ / ハイパーパラメータ / 外部API / silent fallback

use bitrag_core::object_capsule::{clz4, ctz4, inv4, n4_gram_circ, ObjectCapsule};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const DATASET: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD: &str = "artifacts/bitrag/experiment-59/gold";
const E83_SUB1_TSV: &str =
    "artifacts/bitrag/experiment-83/sub1/results/sub1_verify.tsv";
const OUT: &str = "artifacts/bitrag/experiment-84/results";
const STUBS_DIR: &str = "artifacts/bitrag/experiment-84/results/stubs";
const RUSTC_DIR: &str = "artifacts/bitrag/experiment-84/results/rustc";

fn read_req(p: &str) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("required read failed: {p}: {e}"))
}

fn read_req_str(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("required read failed: {p}: {e}"))
}

fn list_rs_files(dir: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let rd = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("list_rs_files: cannot read dir {dir}: {e}"));
    for entry in rd {
        let e = entry.unwrap_or_else(|e| panic!("list_rs_files: dir entry error in {dir}: {e}"));
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
    out.sort();
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// §1a プリミティブ spot-check (E83 sub1 spec.md §2 の定義通りか)
// ─────────────────────────────────────────────────────────────────────────────

fn verify_primitives() {
    assert_eq!(clz4(0b0000), 4);
    assert_eq!(clz4(0b0001), 3);
    assert_eq!(clz4(0b0010), 2);
    assert_eq!(clz4(0b0100), 1);
    assert_eq!(clz4(0b1000), 0);
    assert_eq!(clz4(0b1111), 0);
    assert_eq!(ctz4(0b0000), 4);
    assert_eq!(ctz4(0b0001), 0);
    assert_eq!(ctz4(0b0010), 1);
    assert_eq!(ctz4(0b0100), 2);
    assert_eq!(ctz4(0b1000), 3);
    assert_eq!(ctz4(0b1111), 0);
    for x in 0u8..16 {
        assert_eq!((x ^ inv4(x)) & 0xF, 0xF, "inv4 XNOR property x={x}");
    }
    // ctz4 の全 16 値網羅 (E83 sub1 spec.md §2 定義との完全一致)
    // 期待値: LBS から MBS 方向への連続 0 数
    let ctz4_ref: [u8; 16] = [4, 0, 1, 0, 2, 0, 1, 0, 3, 0, 1, 0, 2, 0, 1, 0];
    for x in 0u8..16 {
        assert_eq!(
            ctz4(x), ctz4_ref[x as usize],
            "ctz4 full parity mismatch at x=0b{x:04b}: got {} expected {}",
            ctz4(x), ctz4_ref[x as usize]
        );
    }
    // clz4 の全 16 値網羅
    let clz4_ref: [u8; 16] = [4, 3, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    for x in 0u8..16 {
        assert_eq!(
            clz4(x), clz4_ref[x as usize],
            "clz4 full parity mismatch at x=0b{x:04b}: got {} expected {}",
            clz4(x), clz4_ref[x as usize]
        );
    }
    println!("verify_primitives: OK (clz4/ctz4 all 16 values + inv4 XNOR property)");
}

// ─────────────────────────────────────────────────────────────────────────────
// §1b E83 sub1 との bit-for-bit 照合 (全 61 ファイル × cls0..cls4)
//
// E83 sub1 は各ファイルの nibble ストリームに対し clz4(inv4(h)) を適用し、
// class 値 {0,1,2,3,4} の出現頻度を cls0..cls4 として sub1_verify.tsv に記録した。
// bitrag-core の clz4/inv4 が同じ値を返すことを全ファイルで実証する。
// ─────────────────────────────────────────────────────────────────────────────

/// E83 sub1 decode_n4_to_codepoints と同一の class カウントを再計算する。
/// - nibbles_to_bytes(bytes_to_nibbles(src)) = src なので src bytes を直接使う
/// - UTF-8 リードバイトの class を数え、継続バイトはスキップ (E83 sub1 loop と同一)
fn compute_cls_counts(bytes: &[u8]) -> [u64; 5] {
    const FOLLOW: [usize; 5] = [0, 0, 1, 2, 3];
    let mut cls = [0u64; 5];
    let mut i = 0;
    while i < bytes.len() {
        let h = (bytes[i] >> 4) & 0x0F;
        let l = bytes[i] & 0x0F;
        let c = clz4(inv4(h)) as usize;
        cls[c.min(4)] += 1;
        // E83 sub1 の error early-continue (i += 1)
        if c == 1 {
            i += 1;
            continue;
        }
        if c == 4 && clz4(l) < 1 {
            i += 1;
            continue;
        }
        let n_follow = FOLLOW[c.min(4)];
        if i + n_follow >= bytes.len() {
            break;
        }
        i += 1 + n_follow; // E83 sub1 の正常 i 進捗
    }
    cls
}

/// sub1_verify.tsv を読んで {path -> cls[0..4]} マップを返す
fn parse_sub1_tsv(tsv: &str) -> BTreeMap<String, [u64; 5]> {
    let mut out = BTreeMap::new();
    for (row_idx, line) in tsv.lines().skip(1).enumerate() {
        let parts: Vec<&str> = line.split('\t').collect();
        assert!(
            parts.len() >= 12,
            "parse_sub1_tsv: row {row_idx} has only {} columns (expected >=12): {line:?}",
            parts.len()
        );
        let path = parts[0].to_string();
        let parse_col = |col: usize| {
            parts[col].trim().parse::<u64>().unwrap_or_else(|e| {
                panic!(
                    "parse_sub1_tsv: row {row_idx} col {col} {:?} not a u64: {e}",
                    parts[col]
                )
            })
        };
        let cls: [u64; 5] = [
            parse_col(7),
            parse_col(8),
            parse_col(9),
            parse_col(10),
            parse_col(11),
        ];
        out.insert(path, cls);
    }
    out
}

fn verify_against_e83_sub1() -> (usize, usize) {
    let tsv = read_req_str(E83_SUB1_TSV);
    let ref_map = parse_sub1_tsv(&tsv);
    let total = ref_map.len();
    let mut ok = 0usize;
    for (path, ref_cls) in &ref_map {
        let bytes = fs::read(path)
            .unwrap_or_else(|e| panic!("verify_against_e83_sub1: cannot read {path}: {e}"));
        let computed = compute_cls_counts(&bytes);
        assert_eq!(
            computed, *ref_cls,
            "clz4(inv4(h)) count mismatch for {path}: computed={computed:?} ref={ref_cls:?}"
        );
        ok += 1;
    }
    assert_eq!(
        ok, total,
        "verify_against_e83_sub1: only {ok}/{total} files checked — assertion incomplete"
    );
    println!(
        "verify_against_e83_sub1: {ok}/{total} files bit-for-bit matched (cls0..cls4)"
    );
    (ok, total)
}

// ─────────────────────────────────────────────────────────────────────────────
// §2 ターゲット列挙 (動的: DATASET と GOLD の basename 積集合)
// ─────────────────────────────────────────────────────────────────────────────

fn enumerate_target_pairs() -> Vec<(String, PathBuf, PathBuf)> {
    let buggy_names: BTreeSet<String> = list_rs_files(DATASET)
        .iter()
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
        .collect();
    let gold_names: BTreeSet<String> = list_rs_files(GOLD)
        .iter()
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
        .collect();
    let common: BTreeSet<&String> = buggy_names.intersection(&gold_names).collect();
    if common.is_empty() {
        panic!("enumerate_target_pairs: no common basenames between DATASET and GOLD");
    }
    let mut out = Vec::new();
    for name in common {
        let buggy = PathBuf::from(format!("{DATASET}/{name}.rs"));
        let gold = PathBuf::from(format!("{GOLD}/{name}.rs"));
        out.push((name.clone(), buggy, gold));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// §3 rustc ヘルパ
// ─────────────────────────────────────────────────────────────────────────────

struct RustcResult {
    ok: bool,
}

fn rustc_compile(src_path: &str, log_path: &str, label: &str) -> RustcResult {
    let tmp = format!("/tmp/e84_{}.rmeta", label.replace(['-', '/'], "_"));
    let _ = fs::remove_file(&tmp);
    let out = Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--emit=metadata",
            "-A",
            "warnings",
            "-o",
            &tmp,
            src_path,
        ])
        .output()
        .unwrap_or_else(|e| panic!("rustc spawn failed for {src_path}: {e}"));
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let log = format!("# exit={}\n# stderr\n{}\n", out.status, stderr);
    fs::write(log_path, &log).unwrap();
    RustcResult { ok: out.status.success() }
}

// ─────────────────────────────────────────────────────────────────────────────
// §4 gram range 検証 (全ファイル)
// ─────────────────────────────────────────────────────────────────────────────

fn verify_gram_range_all_files() -> usize {
    let dirs = [DATASET, GOLD];
    let mut total = 0usize;
    for dir in dirs {
        for p in list_rs_files(dir) {
            let bytes = fs::read(&p)
                .unwrap_or_else(|e| panic!("read {}: {}", p.display(), e));
            let grams = n4_gram_circ(&bytes);
            assert_eq!(
                grams.len(),
                bytes.len() * 8,
                "gram length mismatch for {}",
                p.display()
            );
            for &g in &grams {
                assert!(g < 16, "gram out of range: {} in {}", g, p.display());
            }
            total += 1;
        }
    }
    total
}

// ─────────────────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(STUBS_DIR).unwrap();
    fs::create_dir_all(RUSTC_DIR).unwrap();

    // §1a spot-check
    verify_primitives();

    // §1b E83 sub1 bit-for-bit 照合
    let (sub1_ok, sub1_total) = verify_against_e83_sub1();

    // gram range
    let n_gram_ok = verify_gram_range_all_files();
    println!("gram range check: {n_gram_ok} files OK");

    // §2 ターゲット列挙 (動的)
    let pairs = enumerate_target_pairs();
    println!("target pairs: {}", pairs.len());

    let mut tsv = String::from(
        "target\tbuggy_pc\tgold_pc\txnor_l1\txnor_match\t\
         buggy_stub_ok\tgold_stub_ok\tbuggy_hex_prefix\tgold_hex_prefix\n",
    );
    let mut summary_md = String::from("# E84 — Object Bit Capsule 検証結果\n\n");
    summary_md.push_str("## §1 プリミティブ検証\n\n");
    summary_md.push_str("- clz4/ctz4/inv4 spot-check (E83 sub1 spec.md §2): OK\n");
    summary_md.push_str(&format!(
        "- E83 sub1 bit-for-bit 照合 (cls0..cls4): {sub1_ok}/{sub1_total} ファイル一致\n"
    ));
    summary_md.push_str(&format!(
        "- n4_gram_circ 全グラム ∈ 0..15: {n_gram_ok} ファイル OK\n\n"
    ));
    summary_md.push_str("## §2 buggy / gold カプセル比較\n\n");
    summary_md.push_str(
        "| target | buggy_pc | gold_pc | xnor_l1 | xnor_match | buggy_stub_ok | gold_stub_ok |\n",
    );
    summary_md.push_str("|---|---|---|---|---|---|---|\n");

    for (t, buggy_path, gold_path) in &pairs {
        let buggy_bytes = read_req(buggy_path.to_str().unwrap());
        let gold_bytes = read_req(gold_path.to_str().unwrap());

        let buggy_cap = ObjectCapsule::encode(&buggy_bytes);
        let gold_cap = ObjectCapsule::encode(&gold_bytes);
        let l1 = buggy_cap.xnor_l1(&gold_cap);
        let match_ = buggy_cap.xnor_popcount(&gold_cap);
        let buggy_pc = buggy_cap.popcount();
        let gold_pc = gold_cap.popcount();

        let buggy_stub = buggy_cap.decode_to_stub();
        let gold_stub = gold_cap.decode_to_stub();
        let buggy_stub_path = format!("{STUBS_DIR}/{t}_buggy_stub.rs");
        let gold_stub_path = format!("{STUBS_DIR}/{t}_gold_stub.rs");
        fs::write(&buggy_stub_path, &buggy_stub).unwrap();
        fs::write(&gold_stub_path, &gold_stub).unwrap();

        let br = rustc_compile(
            &buggy_stub_path,
            &format!("{RUSTC_DIR}/{t}_buggy_stub.log"),
            &format!("{t}_buggy_stub"),
        );
        let gr = rustc_compile(
            &gold_stub_path,
            &format!("{RUSTC_DIR}/{t}_gold_stub.log"),
            &format!("{t}_gold_stub"),
        );

        let buggy_hex = &buggy_cap.to_hex()[..16];
        let gold_hex = &gold_cap.to_hex()[..16];

        tsv.push_str(&format!(
            "{t}\t{buggy_pc}\t{gold_pc}\t{l1}\t{match_}\t{}\t{}\t{buggy_hex}\t{gold_hex}\n",
            br.ok, gr.ok
        ));
        summary_md.push_str(&format!(
            "| {t} | {buggy_pc} | {gold_pc} | {l1} | {match_} | {} | {} |\n",
            br.ok, gr.ok
        ));
        println!(
            "{t}: L1={l1} match={match_} buggy_stub_ok={} gold_stub_ok={}",
            br.ok, gr.ok
        );
    }

    // §3 全ファイル popcount 分布
    summary_md.push_str("\n## §3 全データセット — capsule popcount 分布\n\n");
    summary_md.push_str("| file | bytes | capsule_pc |\n|---|---|---|\n");
    let mut all_pc: Vec<u32> = Vec::new();
    for dir in [DATASET, GOLD] {
        for p in list_rs_files(dir) {
            let bytes = fs::read(&p).unwrap();
            let cap = ObjectCapsule::encode(&bytes);
            let pc = cap.popcount();
            all_pc.push(pc);
            summary_md.push_str(&format!(
                "| {} | {} | {} |\n",
                p.file_name().unwrap().to_string_lossy(),
                bytes.len(),
                pc
            ));
        }
    }
    if !all_pc.is_empty() {
        let mean = all_pc.iter().map(|&x| x as f64).sum::<f64>() / all_pc.len() as f64;
        let min = all_pc.iter().min().unwrap();
        let max = all_pc.iter().max().unwrap();
        summary_md.push_str(&format!(
            "\n集計: n={} min={min} max={max} mean={mean:.1}\n",
            all_pc.len()
        ));
    }

    // §4 stub 例
    summary_md.push_str("\n## §4 生成 stub 例 (buggy capsule)\n\n");
    for (t, _, _) in &pairs {
        let sp = format!("{STUBS_DIR}/{t}_buggy_stub.rs");
        if let Ok(s) = fs::read_to_string(&sp) {
            summary_md.push_str(&format!("### {t}\n\n```rust\n{s}```\n\n"));
        }
    }

    fs::write(format!("{OUT}/capsule_table.tsv"), &tsv).unwrap();
    fs::write(format!("{OUT}/capsule_summary.md"), &summary_md).unwrap();
    println!("E84 done. artifacts: {OUT}/capsule_table.tsv, capsule_summary.md");
}
