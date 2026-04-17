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
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DATASET: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD: &str = "artifacts/bitrag/experiment-59/gold";
const E83_SUB1_DIRS: &[&str] = &[
    "artifacts/bitrag/experiment-38/rust_ui_dataset",
    "artifacts/bitrag/experiment-59/gold",
];
const OUT: &str = "artifacts/bitrag/experiment-84/results";
const STUBS_DIR: &str = "artifacts/bitrag/experiment-84/results/stubs";
const RUSTC_DIR: &str = "artifacts/bitrag/experiment-84/results/rustc";

const E83_TARGETS: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

fn read_req(p: &str) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("required read failed: {p}: {e}"))
}

fn list_rs_files(dir: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// §1 E83 sub1 との bit-for-bit 一致検証
// ─────────────────────────────────────────────────────────────────────────────

/// E83 sub1 の clz4/ctz4/inv4 仕様 (spec.md §2) と同一かを検証
fn verify_primitives() {
    // clz4
    assert_eq!(clz4(0b0000), 4, "clz4(0)");
    assert_eq!(clz4(0b0001), 3, "clz4(1)");
    assert_eq!(clz4(0b0010), 2, "clz4(2)");
    assert_eq!(clz4(0b0100), 1, "clz4(4)");
    assert_eq!(clz4(0b1000), 0, "clz4(8)");
    assert_eq!(clz4(0b1111), 0, "clz4(F)");
    // ctz4
    assert_eq!(ctz4(0b0000), 4, "ctz4(0)");
    assert_eq!(ctz4(0b0001), 0, "ctz4(1)");
    assert_eq!(ctz4(0b0010), 1, "ctz4(2)");
    assert_eq!(ctz4(0b0100), 2, "ctz4(4)");
    assert_eq!(ctz4(0b1000), 3, "ctz4(8)");
    assert_eq!(ctz4(0b1111), 0, "ctz4(F)");
    // inv4 = XNOR(x,0)
    for x in 0u8..16 {
        assert_eq!((x ^ inv4(x)) & 0xF, 0xF, "inv4 XNOR property x={x}");
    }
    // n4_gram_circ: 1 バイト 0xAB → length=8, gram[0]=1010, gram[1]=0101
    let g = n4_gram_circ(&[0xABu8]);
    assert_eq!(g.len(), 8);
    assert_eq!(g[0], 0b1010, "gram[0]");
    assert_eq!(g[1], 0b0101, "gram[1]");
    println!("verify_primitives: OK (clz4/ctz4/inv4 bit-for-bit match E83 sub1 spec.md §2)");
}

/// E83 sub1 の 61 ファイルに n4_gram_circ を走らせ、全グラム値が 0..15 に収まることを確認
fn verify_gram_range_all_files() -> usize {
    let mut total = 0usize;
    for dir in E83_SUB1_DIRS {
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
// §2 rustc ヘルパ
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
// §3 メイン実験: E38 buggy / E59 gold をカプセル化し stub → rustc
// ─────────────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(STUBS_DIR).unwrap();
    fs::create_dir_all(RUSTC_DIR).unwrap();

    // §1 プリミティブ検証 (fail-loud)
    verify_primitives();
    let n_verified = verify_gram_range_all_files();
    println!("gram range check: {n_verified} files OK (all grams ∈ 0..15)");

    // §2 E38 / E59 ペアを ObjectCapsule にエンコード
    let mut tsv = String::from(
        "target\tbuggy_pc\tgold_pc\txnor_l1\txnor_match\t\
         buggy_stub_ok\tgold_stub_ok\tbuggy_hex_prefix\tgold_hex_prefix\n",
    );
    let mut summary_md = String::from("# E84 — Object Bit Capsule 検証結果\n\n");
    summary_md.push_str("## §1 プリミティブ検証\n\n");
    summary_md.push_str("- clz4/ctz4/inv4 が E83 sub1 spec.md §2 と bit-for-bit 一致: OK\n");
    summary_md.push_str(&format!("- n4_gram_circ 全グラム ∈ 0..15: {n_verified} ファイル OK\n\n"));
    summary_md.push_str("## §2 buggy / gold カプセル比較\n\n");
    summary_md.push_str(
        "| target | buggy_pc | gold_pc | xnor_l1 | xnor_match | buggy_stub_ok | gold_stub_ok |\n",
    );
    summary_md.push_str("|---|---|---|---|---|---|---|\n");

    for &t in E83_TARGETS {
        let buggy_bytes = read_req(&format!("{DATASET}/{t}.rs"));
        let gold_path_str = format!("{GOLD}/{t}.rs");
        let gold_path = Path::new(&gold_path_str);
        if !gold_path.exists() {
            println!("gold not found for {t}, skipping");
            continue;
        }
        let gold_bytes = read_req(&gold_path_str);

        let buggy_cap = ObjectCapsule::encode(&buggy_bytes);
        let gold_cap = ObjectCapsule::encode(&gold_bytes);
        let l1 = buggy_cap.xnor_l1(&gold_cap);
        let match_ = buggy_cap.xnor_popcount(&gold_cap);
        let buggy_pc = buggy_cap.popcount();
        let gold_pc = gold_cap.popcount();

        // stub 生成 + rustc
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
            "{t}: buggy_pc={buggy_pc} gold_pc={gold_pc} L1={l1} match={match_} \
             buggy_stub_ok={} gold_stub_ok={}",
            br.ok, gr.ok
        );
    }

    // §3 全データセットをカプセル化してポップカウント分布を観測
    summary_md.push_str("\n## §3 全データセット — カプセル popcount 分布\n\n");
    summary_md.push_str("| file | bytes | grams | capsule_pc |\n");
    summary_md.push_str("|---|---|---|---|\n");
    let mut all_pc: Vec<u32> = Vec::new();
    for dir in E83_SUB1_DIRS {
        for p in list_rs_files(dir) {
            let bytes = fs::read(&p).unwrap();
            let cap = ObjectCapsule::encode(&bytes);
            let pc = cap.popcount();
            all_pc.push(pc);
            let grams = bytes.len() * 8;
            summary_md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                p.file_name().unwrap().to_string_lossy(),
                bytes.len(),
                grams,
                pc
            ));
        }
    }
    if !all_pc.is_empty() {
        let mean: f64 = all_pc.iter().map(|&x| x as f64).sum::<f64>() / all_pc.len() as f64;
        let min = all_pc.iter().min().unwrap();
        let max = all_pc.iter().max().unwrap();
        summary_md.push_str(&format!(
            "\n集計: n={} min={min} max={max} mean={mean:.1}\n",
            all_pc.len()
        ));
    }

    // §4 stub 一覧
    summary_md.push_str("\n## §4 生成 stub 例\n\n");
    for &t in E83_TARGETS {
        let stub_path = format!("{STUBS_DIR}/{t}_buggy_stub.rs");
        if let Ok(s) = fs::read_to_string(&stub_path) {
            summary_md.push_str(&format!("### {t} (buggy capsule stub)\n\n```rust\n{s}```\n\n"));
        }
    }

    fs::write(format!("{OUT}/capsule_table.tsv"), &tsv).unwrap();
    fs::write(format!("{OUT}/capsule_summary.md"), &summary_md).unwrap();

    println!("E84 done. results in {OUT}/");
}
