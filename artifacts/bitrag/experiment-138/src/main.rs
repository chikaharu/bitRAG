// E138: bitRAG 圧縮スペクトル
// 六法 corpus を 6 通りの表現で圧縮し、サイズと表現力を対比する
//   1. 元 UTF-8                  (可逆, 100%)
//   2. LZ77 (n4 hash table)      (可逆, ~)
//   3. inverted index            (検索可, 元より大きい場合あり)
//   4. HashSet<u16>              (重複削除のみ, 損失)
//   5. bloom 65536 bit = 8 KB    (損失, 確率的 set membership)
//   6. bloom 256  bit = 32 byte  (重損失, AND/OR 演算のみ)

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const MIN_MATCH: usize = 4;
const MAX_MATCH: usize = 256;
const HASH_LIMIT: usize = 32; // 最新 32 候補のみで最長一致探索

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

// LZ77-like 自己参照圧縮 (greedy 最長一致)
// 戻り値: (literal_chars, ref_count, ref_chars_total, encoded_bytes)
fn compress_lz(chars: &[char]) -> (usize, usize, usize, usize) {
    let mut table: HashMap<u16, Vec<u32>> = HashMap::with_capacity(65536);
    let mut i = 0usize;
    let mut literals = 0usize;
    let mut refs = 0usize;
    let mut ref_chars = 0usize;
    let n = chars.len();

    while i < n {
        if i + N > n {
            literals += n - i;
            break;
        }
        let h = nhm_u16(&chars[i..i + N]);
        let mut best_len = 0usize;
        if let Some(positions) = table.get(&h) {
            let start_idx = positions.len().saturating_sub(HASH_LIMIT);
            for &p in &positions[start_idx..] {
                let pos = p as usize;
                if pos >= i { continue; }
                let max_len = (n - i).min(MAX_MATCH).min(i - pos);
                let mut k = 0;
                while k < max_len && chars[pos + k] == chars[i + k] {
                    k += 1;
                }
                if k > best_len && k >= MIN_MATCH {
                    best_len = k;
                }
            }
        }
        table.entry(h).or_default().push(i as u32);

        if best_len >= MIN_MATCH {
            refs += 1;
            ref_chars += best_len;
            // 一致範囲内の中間 hash も登録 (探索精度向上)
            for j in 1..best_len {
                if i + j + N <= n {
                    let hh = nhm_u16(&chars[i + j..i + j + N]);
                    table.entry(hh).or_default().push((i + j) as u32);
                }
            }
            i += best_len;
        } else {
            literals += 1;
            i += 1;
        }
    }

    // エンコード byte 計算:
    //   リテラル: 1 char (UTF-8 平均 3 byte for 日本語)
    //   参照: tag(1) + offset varint(3) + length(1) = 5 byte
    let encoded = literals * 3 + refs * 5;
    (literals, refs, ref_chars, encoded)
}

// 他法律を辞書として圧縮 (cross-corpus)
fn compress_lz_with_dict(chars: &[char], dict: &[char]) -> (usize, usize, usize, usize) {
    let mut table: HashMap<u16, Vec<u32>> = HashMap::with_capacity(65536);
    // 辞書事前登録
    if dict.len() >= N {
        for j in 0..=dict.len() - N {
            let hh = nhm_u16(&dict[j..j + N]);
            table.entry(hh).or_default().push(j as u32);
        }
    }
    let dict_len = dict.len() as u32;
    let combined_len = dict.len() + chars.len();

    let mut i = 0usize;
    let mut literals = 0usize;
    let mut refs = 0usize;
    let mut ref_chars = 0usize;
    let n = chars.len();

    while i < n {
        if i + N > n {
            literals += n - i;
            break;
        }
        let h = nhm_u16(&chars[i..i + N]);
        let mut best_len = 0usize;
        if let Some(positions) = table.get(&h) {
            let start_idx = positions.len().saturating_sub(HASH_LIMIT);
            for &p in &positions[start_idx..] {
                let pos = p as usize;
                let abs_i = dict.len() + i;
                if pos >= abs_i { continue; }
                let max_len = (n - i).min(MAX_MATCH).min(combined_len - pos);
                let mut k = 0;
                let get_char = |idx: usize| -> char {
                    if idx < dict.len() { dict[idx] } else { chars[idx - dict.len()] }
                };
                while k < max_len && get_char(pos + k) == chars[i + k] {
                    k += 1;
                }
                if k > best_len && k >= MIN_MATCH {
                    best_len = k;
                }
            }
        }
        table.entry(h).or_default().push((dict_len + i as u32) as u32);

        if best_len >= MIN_MATCH {
            refs += 1;
            ref_chars += best_len;
            for j in 1..best_len {
                if i + j + N <= n {
                    let hh = nhm_u16(&chars[i + j..i + j + N]);
                    table.entry(hh).or_default().push((dict_len + (i + j) as u32) as u32);
                }
            }
            i += best_len;
        } else {
            literals += 1;
            i += 1;
        }
    }
    let encoded = literals * 3 + refs * 5;
    (literals, refs, ref_chars, encoded)
}

fn main() {
    println!("=== E138-OUT-START bitRAG 圧縮スペクトル ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    let mut all_data: Vec<(&str, &str, Vec<char>, usize)> = Vec::new();
    for (id, label) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let chars: Vec<char> = text.chars().collect();
        let utf8_bytes = text.as_bytes().len();
        all_data.push((*id, *label, chars, utf8_bytes));
    }

    println!("─── 各表現のサイズ (byte) ───");
    println!(
        "{:<10} | {:>7} | {:>9} | {:>8} | {:>9} | {:>8} | {:>10} | {:>9} | {:>8}",
        "law", "chars", "UTF-8", "LZ77", "LZ77 比", "InvIdx", "HashSet<u16>", "Bloom8K", "Bloom32"
    );
    println!("{}", "─".repeat(120));

    let mut summaries: Vec<(String, usize, usize, usize, usize, usize, usize, usize, f64)> = Vec::new();

    for (id, label, chars, utf8) in &all_data {
        // LZ77 自圧縮
        let (lit, refs, ref_chars, lz_bytes) = compress_lz(chars);
        let lz_ratio = (lz_bytes as f64) / (*utf8 as f64);

        // inverted index size: hash * (8 byte HashMap entry + N positions * 4 byte avg)
        // 簡易概算: unique_hash * 8 + total_windows * 4
        let mut unique: HashSet<u16> = HashSet::new();
        let total_windows = if chars.len() >= N { chars.len() - N + 1 } else { 0 };
        for i in 0..total_windows {
            unique.insert(nhm_u16(&chars[i..i + N]));
        }
        let inv_idx_bytes = unique.len() * 8 + total_windows * 4;

        // HashSet<u16> only
        let hashset_bytes = unique.len() * 2;

        // Bloom sizes (固定)
        let bloom_8k = 8192;
        let bloom_32 = 32;

        println!(
            "{:<10} | {:>7} | {:>9} | {:>8} | {:>9} | {:>8} | {:>10} | {:>9} | {:>8}",
            format!("{} ({})", id, label),
            chars.len(),
            utf8,
            lz_bytes,
            format!("{:.2}%", lz_ratio * 100.0),
            inv_idx_bytes,
            hashset_bytes,
            bloom_8k,
            bloom_32
        );

        summaries.push((
            label.to_string(),
            *utf8,
            lz_bytes,
            inv_idx_bytes,
            hashset_bytes,
            bloom_8k,
            bloom_32,
            lit,
            ref_chars as f64 / chars.len() as f64,
        ));
        let _ = (refs, lit);
    }

    // 合計
    let total_utf8: usize = all_data.iter().map(|(_, _, _, b)| *b).sum();
    let total_lz: usize = summaries.iter().map(|s| s.2).sum();
    let total_inv: usize = summaries.iter().map(|s| s.3).sum();
    let total_hs: usize = summaries.iter().map(|s| s.4).sum();
    println!("{}", "─".repeat(120));
    println!(
        "{:<10} | {:>7} | {:>9} | {:>8} | {:>9} | {:>8} | {:>10} | {:>9} | {:>8}",
        "合計",
        "-",
        total_utf8,
        total_lz,
        format!("{:.2}%", (total_lz as f64) / (total_utf8 as f64) * 100.0),
        total_inv,
        total_hs,
        8192 * 6,
        32 * 6
    );

    println!();
    println!("─── 圧縮率と表現力のトレードオフ ───");
    println!(
        "  {:<22} | {:>10} | 表現力",
        "表現", "全六法 byte"
    );
    println!("{}", "─".repeat(80));
    println!("  {:<22} | {:>10} | 完全可逆 (元データ)", "1. UTF-8", total_utf8);
    println!("  {:<22} | {:>10} | 完全可逆 (圧縮)", "2. LZ77 (n4 自圧縮)", total_lz);
    println!("  {:<22} | {:>10} | 検索可能 (順序保存)", "3. Inverted Index", total_inv);
    println!("  {:<22} | {:>10} | 集合演算のみ (順序消失)", "4. HashSet<u16>", total_hs);
    println!("  {:<22} | {:>10} | AND/OR/NOR (確率的)", "5. Bloom 65536 bit", 8192 * 6);
    println!("  {:<22} | {:>10} | AND/OR/NOR (高損失)", "6. Bloom 256 bit", 32 * 6);

    println!();
    println!("─── クロス辞書圧縮: 民法を辞書に他法律を圧縮 ───");
    println!("  (法律間の共通圧縮性 = E135 AND popcount の圧縮論的再定式化)");
    let minpo_chars = &all_data.iter().find(|d| d.0 == "minpo").unwrap().2;
    println!(
        "{:<10} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9}",
        "law", "self LZ77", "with 民法", "改善 byte", "改善 %", "→ 親近性"
    );
    println!("{}", "─".repeat(80));
    for (id, label, chars, utf8) in &all_data {
        if *id == "minpo" { continue; }
        let (_, _, _, self_lz) = compress_lz(chars);
        let (_, _, _, dict_lz) = compress_lz_with_dict(chars, minpo_chars);
        let improve = self_lz as i64 - dict_lz as i64;
        let improve_pct = (improve as f64) / (self_lz as f64) * 100.0;
        let _ = utf8;
        println!(
            "{:<10} | {:>9} | {:>9} | {:>+9} | {:>8.2}% | {}",
            format!("{} ({})", id, label),
            self_lz,
            dict_lz,
            improve,
            improve_pct,
            if improve_pct > 5.0 { "強" } else if improve_pct > 0.0 { "弱" } else { "無" }
        );
    }

    println!();
    println!("─── bitRAG 表現の情報密度 (bit per char) ───");
    for (label, utf8, lz, inv, hs, bl8k, bl32, _, _) in &summaries {
        let chars = (utf8 / 3) as f64; // UTF-8 日本語 ~3 byte/char
        println!(
            "  {:<8}: LZ77 {:.2} | InvIdx {:.2} | HashSet {:.2} | Bloom8K {:.2} | Bloom32 {:.4}  (bit/char)",
            label,
            (*lz as f64) * 8.0 / chars,
            (*inv as f64) * 8.0 / chars,
            (*hs as f64) * 8.0 / chars,
            (*bl8k as f64) * 8.0 / chars,
            (*bl32 as f64) * 8.0 / chars
        );
    }

    println!("\n=== E138-OUT-END ===");
}
