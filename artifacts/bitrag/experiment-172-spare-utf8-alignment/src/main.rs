// E172: F-δ' Spare チャネル ↔ UTF-8 境界 一致検証
//
// 仮説 (E171 観察より): 各 byte の slot 3 (上位 bit ペア) で Sign2::Spare(11) が
// 立つ条件は「byte の最上位 2bit が 11」⇔「UTF-8 多バイト lead (110xxxxx, 1110xxxx,
// 11110xxx)」。継続バイト (10xxxxxx) は Minus(10)、ASCII (0xxxxxxx) は Zero(00) or
// Plus(01) になり Spare にはならない。本実験はその仮説を実コーパスで直接検証する。
//
// 出力 (コーパス別):
//   ・byte ラベル別 (ASCII / lead2 / lead3 / lead4 / cont) の出現数
//   ・各ラベル × slot (0..3) の Sign2 分布
//   ・slot 3 = Spare による「lead 検出」の precision/recall (千分率)
//   ・slot 0..2 の Spare 出現率 (slot 別 構造比較)

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::{bytes_to_sign2_block, words_to_bytes};
use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES, USED_MASK};
use bitrag_core::sign2::{Sign2, Sign2Block};

#[derive(Clone, Copy, Debug)]
enum ByteLabel {
    Ascii = 0,
    Lead2 = 1,
    Lead3 = 2,
    Lead4 = 3,
    Cont = 4,
}

const N_LABELS: usize = 5;
const LABEL_NAMES: [&str; N_LABELS] = ["ASCII", "lead2", "lead3", "lead4", " cont"];

fn classify(b: u8) -> ByteLabel {
    if b < 0x80 {
        ByteLabel::Ascii
    } else if b < 0xC0 {
        ByteLabel::Cont
    } else if b < 0xE0 {
        ByteLabel::Lead2
    } else if b < 0xF0 {
        ByteLabel::Lead3
    } else {
        ByteLabel::Lead4
    }
}

fn token_to_bytes(t: &Nibble4Token) -> [u8; BLOCK_BYTES] {
    let mut w = [0u64; 16];
    w.copy_from_slice(&t.0);
    words_to_bytes(&w)
}

fn s_idx(s: Sign2) -> usize {
    match s {
        Sign2::Plus => 0,
        Sign2::Zero => 1,
        Sign2::Minus => 2,
        Sign2::Spare => 3,
    }
}

fn collect_files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = fs::read_dir(dir) {
        for ent in read.flatten() {
            let p = ent.path();
            if p.is_file() {
                let take = exts.is_empty()
                    || p.extension().and_then(|e| e.to_str()).map(|e| exts.contains(&e)).unwrap_or(false);
                if take {
                    out.push(p);
                }
            }
        }
    }
    out.sort();
    out
}

fn read_text(p: &Path) -> String {
    let raw = fs::read(p).unwrap_or_default();
    match std::str::from_utf8(&raw) {
        Ok(t) => t.to_string(),
        Err(_) => String::from_utf8_lossy(&raw).into_owned(),
    }
}

fn analyse(label: &str, files: &[PathBuf]) {
    println!("─── {} ({} files) ───", label, files.len());

    // [label][slot][sign2_idx] のカウント
    let mut tab = vec![[[0u64; 4]; 4]; N_LABELS];
    let mut label_total = [0u64; N_LABELS];
    let mut byte_total: u64 = 0;
    let mut tag_byte_total: u64 = 0;
    let mut tag_slot_hist = [[0u64; 4]; 4];

    for f in files {
        let s = read_text(f);
        let toks = encode(&s);
        for tok in &toks {
            let bytes = token_to_bytes(tok);
            let blk: Sign2Block = bytes_to_sign2_block(&bytes);
            let tag = bytes[BLOCK_BYTES - 1];
            let used = (tag & USED_MASK) as usize;
            // payload byte 0..used を分析対象に (タグ byte 127 は除外)
            for byte_i in 0..used {
                let b = bytes[byte_i];
                let lab = classify(b) as usize;
                label_total[lab] += 1;
                byte_total += 1;
                let base = byte_i * 4;
                for slot in 0..4 {
                    let v = s_idx(blk.get(base + slot));
                    tab[lab][slot][v] += 1;
                }
            }
            // タグ byte 自体 (byte 127) も別建てで記録
            tag_byte_total += 1;
            for slot in 0..4 {
                let v = s_idx(blk.get(127 * 4 + slot));
                tag_slot_hist[slot][v] += 1;
            }
        }
    }

    if byte_total == 0 {
        println!("  (空)");
        return;
    }

    println!("  payload_byte_total = {}, tag_byte_total = {}", byte_total, tag_byte_total);

    // ラベル別の出現率
    println!("  ▼ byte ラベル分布:");
    for lab in 0..N_LABELS {
        let pct = (label_total[lab] * 10000) / byte_total;
        println!("    {} : {:>9}  ({}.{:02}%)", LABEL_NAMES[lab], label_total[lab], pct / 100, pct % 100);
    }

    // ラベル × slot × Sign2 分布
    println!("  ▼ ラベル × slot × Sign2 分布 (% 各セルは [+ / 0 / - / *]):");
    for lab in 0..N_LABELS {
        if label_total[lab] == 0 { continue; }
        println!("    {}:", LABEL_NAMES[lab]);
        for slot in 0..4 {
            let row = tab[lab][slot];
            let total = row.iter().sum::<u64>().max(1);
            let p = |c: u64| (c * 10000) / total;
            println!(
                "      slot {}: + {}.{:02}% / 0 {}.{:02}% / - {}.{:02}% / * {}.{:02}%",
                slot,
                p(row[0]) / 100, p(row[0]) % 100,
                p(row[1]) / 100, p(row[1]) % 100,
                p(row[2]) / 100, p(row[2]) % 100,
                p(row[3]) / 100, p(row[3]) % 100,
            );
        }
    }

    // slot 3 = Spare で「lead byte (lead2/3/4 のいずれか)」を検出する仮説の検証
    let mut tp: u64 = 0; // slot3=Spare かつ ラベル ∈ {lead2,3,4}
    let mut fp: u64 = 0; // slot3=Spare かつ ラベル ∉ {lead2,3,4}
    let mut fn_: u64 = 0; // slot3≠Spare かつ ラベル ∈ {lead2,3,4}
    let mut tn: u64 = 0; // slot3≠Spare かつ ラベル ∉ {lead2,3,4}
    let lead_set = [ByteLabel::Lead2 as usize, ByteLabel::Lead3 as usize, ByteLabel::Lead4 as usize];

    for lab in 0..N_LABELS {
        let row = tab[lab][3]; // slot 3
        let spare = row[3];
        let non_spare = row[0] + row[1] + row[2];
        let is_lead = lead_set.contains(&lab);
        if is_lead {
            tp += spare;
            fn_ += non_spare;
        } else {
            fp += spare;
            tn += non_spare;
        }
    }

    let total_eval = tp + fp + fn_ + tn;
    let acc = (tp + tn) * 10000 / total_eval.max(1);
    let prec = tp * 10000 / (tp + fp).max(1);
    let rec = tp * 10000 / (tp + fn_).max(1);
    println!("  ▼ slot 3 Spare による UTF-8 lead 検出:");
    println!("    TP={} FP={} FN={} TN={} (total={})", tp, fp, fn_, tn, total_eval);
    println!(
        "    accuracy  = {}.{:02}%   precision = {}.{:02}%   recall = {}.{:02}%",
        acc / 100, acc % 100,
        prec / 100, prec % 100,
        rec / 100, rec % 100
    );
    // 明示的な内訳: ラベル位置別の Spare 立ち本数
    println!("  ▼ slot 3 = Spare の byte ラベル別カウント (期待: lead2/3/4 のみ非ゼロ):");
    for lab in 0..N_LABELS {
        let cnt = tab[lab][3][3];
        println!("    {}: {}", LABEL_NAMES[lab], cnt);
    }
    println!("  ▼ slot 3 ≠ Spare (= ASCII or cont) の byte ラベル別カウント (期待: ASCII と cont が大半):");
    for lab in 0..N_LABELS {
        let cnt = tab[lab][3][0] + tab[lab][3][1] + tab[lab][3][2];
        println!("    {}: {}", LABEL_NAMES[lab], cnt);
    }

    // タグ byte の slot 分布も表示 (中間ブロックは tag=used で常に上位 bit 0、終端は 0x80|used)
    println!("  ▼ タグ byte (byte 127) の slot 分布 ({} blocks):", tag_byte_total);
    for slot in 0..4 {
        let row = tag_slot_hist[slot];
        let total = row.iter().sum::<u64>().max(1);
        let p = |c: u64| (c * 10000) / total;
        println!(
            "    slot {}: + {}.{:02}% / 0 {}.{:02}% / - {}.{:02}% / * {}.{:02}%",
            slot,
            p(row[0]) / 100, p(row[0]) % 100,
            p(row[1]) / 100, p(row[1]) % 100,
            p(row[2]) / 100, p(row[2]) % 100,
            p(row[3]) / 100, p(row[3]) % 100,
        );
    }
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E172-OUT-START Spare ↔ UTF-8 境界一致検証 ===");
    analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );
    println!("=== E172-OUT-END ===");
    ExitCode::from(0)
}
