//! E83 sub1: n4 トークン (4-bit nibble 列) → UTF-8 デコーダ
//! 純粋に XNOR / shift / popcount / cyclic-modular のみ + 5 要素の定数表。
//! `std::str::from_utf8` を参照実装として一致率を測定する (検証目的のみ)。

use std::fs;
use std::path::PathBuf;

const FOLLOW: [u8; 5] = [0, 0, 1, 2, 3];

const DATASET_DIRS: &[&str] = &[
    "artifacts/bitrag/experiment-38/rust_ui_dataset",
    "artifacts/bitrag/experiment-59/gold",
];
const OUT: &str = "artifacts/bitrag/experiment-83/sub1/results";

// ─────────────────────────────────────────────────────────────
// §2 基本演算 (4-bit 純ビット演算)
// ─────────────────────────────────────────────────────────────

#[inline]
fn inv4(x: u8) -> u8 {
    // XNOR(x, 0) は NOT(x XOR 0) = NOT(x); 4-bit に絞るため & 0xF
    (x ^ 0x0F) & 0x0F
}

/// MBS から LBS 方向への連続 0 数 (4-bit)
#[inline]
fn clz4(x: u8) -> u8 {
    let x = x & 0x0F;
    let m = (x | (x >> 1) | (x >> 2) | (x >> 3)) & 0x0F;
    4 - m.count_ones() as u8
}

/// LBS から MBS 方向への連続 0 数 (4-bit)
#[inline]
fn ctz4(x: u8) -> u8 {
    let x = x & 0x0F;
    let m = (x | (x << 1) | (x << 2) | (x << 3)) & 0x0F;
    4 - m.count_ones() as u8
}

#[inline]
fn class_of(h_nibble: u8) -> u8 {
    clz4(inv4(h_nibble))
}

// ─────────────────────────────────────────────────────────────
// §6 デコーダ
// ─────────────────────────────────────────────────────────────

fn bytes_to_nibbles(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push((b >> 4) & 0x0F);
        out.push(b & 0x0F);
    }
    out
}

fn nibbles_to_bytes(nibbles: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
    let mut i = 0;
    while i + 1 < nibbles.len() {
        out.push(((nibbles[i] & 0x0F) << 4) | (nibbles[i + 1] & 0x0F));
        i += 2;
    }
    if i < nibbles.len() {
        out.push((nibbles[i] & 0x0F) << 4);
    }
    out
}

const REPLACEMENT: u32 = 0xFFFD;

#[derive(Default, Debug, Clone)]
struct DecodeStats {
    bytes_in: usize,
    nibbles_in: usize,
    codepoints_out: usize,
    replacements: usize,
    classes: [u64; 5],
}

fn decode_n4_to_codepoints(nibbles: &[u8]) -> (Vec<u32>, DecodeStats) {
    let bytes = nibbles_to_bytes(nibbles);
    let mut stats = DecodeStats {
        bytes_in: bytes.len(),
        nibbles_in: nibbles.len(),
        ..Default::default()
    };
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let h = (bytes[i] >> 4) & 0x0F;
        let l = bytes[i] & 0x0F;
        let c = class_of(h) as usize;
        stats.classes[c.min(4)] += 1;

        if c == 1 {
            // 単独継続バイト = エラー
            out.push(REPLACEMENT);
            stats.replacements += 1;
            i += 1;
            continue;
        }
        if c == 4 && clz4(l) < 1 {
            // 0xF8..0xFF (5+ バイトリード) は不正
            out.push(REPLACEMENT);
            stats.replacements += 1;
            i += 1;
            continue;
        }
        let n_follow = FOLLOW[c.min(4)] as usize;
        if i + n_follow >= bytes.len() {
            out.push(REPLACEMENT);
            stats.replacements += 1;
            break;
        }

        // 継続バイトの正当性
        let mut bad = false;
        for k in 1..=n_follow {
            let ch = (bytes[i + k] >> 4) & 0x0F;
            if class_of(ch) != 1 {
                bad = true;
                break;
            }
        }
        if bad {
            out.push(REPLACEMENT);
            stats.replacements += 1;
            i += 1;
            continue;
        }

        // コードポイント合成
        let cp: u32 = match c {
            0 => bytes[i] as u32,
            2 => {
                let b1 = (bytes[i] & 0x1F) as u32;
                let b2 = (bytes[i + 1] & 0x3F) as u32;
                (b1 << 6) | b2
            }
            3 => {
                let b1 = (bytes[i] & 0x0F) as u32;
                let b2 = (bytes[i + 1] & 0x3F) as u32;
                let b3 = (bytes[i + 2] & 0x3F) as u32;
                (b1 << 12) | (b2 << 6) | b3
            }
            4 => {
                let b1 = (bytes[i] & 0x07) as u32;
                let b2 = (bytes[i + 1] & 0x3F) as u32;
                let b3 = (bytes[i + 2] & 0x3F) as u32;
                let b4 = (bytes[i + 3] & 0x3F) as u32;
                (b1 << 18) | (b2 << 12) | (b3 << 6) | b4
            }
            _ => REPLACEMENT,
        };
        out.push(cp);
        stats.codepoints_out += 1;
        i += 1 + n_follow;
    }
    (out, stats)
}

// ─────────────────────────────────────────────────────────────
// §8 検証
// ─────────────────────────────────────────────────────────────

fn ref_codepoints(bytes: &[u8]) -> Vec<u32> {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.chars().map(|c| c as u32).collect(),
        Err(_) => Vec::new(),
    }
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

// ─────────────────────────────────────────────────────────────
// 単体テスト (起動時に実行)
// ─────────────────────────────────────────────────────────────

fn run_self_tests() {
    // clz4
    assert_eq!(clz4(0b0000), 4);
    assert_eq!(clz4(0b0001), 3);
    assert_eq!(clz4(0b0010), 2);
    assert_eq!(clz4(0b0100), 1);
    assert_eq!(clz4(0b1000), 0);
    assert_eq!(clz4(0b1111), 0);
    // ctz4
    assert_eq!(ctz4(0b0000), 4);
    assert_eq!(ctz4(0b0001), 0);
    assert_eq!(ctz4(0b0010), 1);
    assert_eq!(ctz4(0b0100), 2);
    assert_eq!(ctz4(0b1000), 3);
    assert_eq!(ctz4(0b1111), 0);
    // class
    assert_eq!(class_of(0x0), 0); // 0000 → ASCII
    assert_eq!(class_of(0x7), 0); // 0111 → ASCII
    assert_eq!(class_of(0x8), 1); // 1000 → 継続
    assert_eq!(class_of(0xB), 1); // 1011 → 継続
    assert_eq!(class_of(0xC), 2); // 1100 → 2byte
    assert_eq!(class_of(0xD), 2);
    assert_eq!(class_of(0xE), 3); // 1110 → 3byte
    assert_eq!(class_of(0xF), 4); // 1111 → 4byte
    // ASCII single
    let ns = bytes_to_nibbles(b"hi");
    let (cps, _) = decode_n4_to_codepoints(&ns);
    assert_eq!(cps, vec![0x68, 0x69]);
    // 多バイト混在
    let s = "A日本語z";
    let ns = bytes_to_nibbles(s.as_bytes());
    let (cps, _) = decode_n4_to_codepoints(&ns);
    let expect: Vec<u32> = s.chars().map(|c| c as u32).collect();
    assert_eq!(cps, expect);
    println!("self-tests: OK");
}

fn main() {
    fs::create_dir_all(OUT).unwrap();
    run_self_tests();

    let mut tsv = String::from("file\tbytes\tnibbles\tref_cp\tdec_cp\treplacements\tmatch\tcls0\tcls1\tcls2\tcls3\tcls4\n");
    let mut total_files = 0usize;
    let mut match_files = 0usize;
    let mut total_bytes = 0u64;
    let mut total_cp = 0u64;

    for dir in DATASET_DIRS {
        let files = list_rs_files(dir);
        for p in files {
            let bytes = fs::read(&p).unwrap_or_else(|e| panic!("read {p:?}: {e}"));
            total_bytes += bytes.len() as u64;
            let nibbles = bytes_to_nibbles(&bytes);
            let (decoded, stats) = decode_n4_to_codepoints(&nibbles);
            let reference = ref_codepoints(&bytes);
            let m = decoded == reference;
            if m {
                match_files += 1;
            }
            total_files += 1;
            total_cp += decoded.len() as u64;
            tsv.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                p.display(),
                stats.bytes_in,
                stats.nibbles_in,
                reference.len(),
                decoded.len(),
                stats.replacements,
                m,
                stats.classes[0],
                stats.classes[1],
                stats.classes[2],
                stats.classes[3],
                stats.classes[4],
            ));
        }
    }

    fs::write(format!("{OUT}/sub1_verify.tsv"), &tsv).unwrap();

    // round-trip スモーク: nibble→byte→nibble の不動点
    let probe = b"\xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E ABC \xF0\x9F\x8E\x89";
    let n1 = bytes_to_nibbles(probe);
    let b2 = nibbles_to_bytes(&n1);
    assert_eq!(probe, b2.as_slice());
    let (decoded, _) = decode_n4_to_codepoints(&n1);
    let reference = ref_codepoints(probe);
    assert_eq!(decoded, reference);

    // ── サマリ ──
    let mut md = String::new();
    md.push_str("# E83 sub1 — n4 → UTF-8 デコーダ検証結果\n\n");
    md.push_str("仕様: spec.md\n\n");
    md.push_str(&format!("- 検証ファイル数: {total_files}\n"));
    md.push_str(&format!("- 完全一致ファイル数: {match_files}\n"));
    md.push_str(&format!("- 総入力バイト数: {total_bytes}\n"));
    md.push_str(&format!("- 総デコードコードポイント数: {total_cp}\n"));
    md.push_str(&format!(
        "- 一致率: {:.2}%\n",
        if total_files == 0 {
            0.0
        } else {
            100.0 * (match_files as f64) / (total_files as f64)
        }
    ));
    md.push_str("\n## ファイル別結果\n\n");
    md.push_str("`sub1_verify.tsv` を参照 (file, bytes, nibbles, ref_cp, dec_cp, replacements, match, cls0..cls4)\n");

    fs::write(format!("{OUT}/sub1_summary.md"), md).unwrap();
    println!(
        "sub1 done: {match_files}/{total_files} files matched, {total_bytes} bytes, {total_cp} codepoints"
    );
}
