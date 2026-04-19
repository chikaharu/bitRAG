// E137: 順位特異的 (position-specific) n4 マッチング
// E136 の集合化で消えた window 順序を inverted index で復元
// 「クエリの n4 window 列が、corpus 中で連続して何個一致するか」を測る

use std::collections::HashMap;
use std::fs;

const N: usize = 4;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

// inverted index: hash → 文書内 window position 列 (sorted)
type InvIdx = HashMap<u16, Vec<u32>>;

fn build_inv(text: &str) -> (InvIdx, u32) {
    let chars: Vec<char> = text.chars().collect();
    let mut idx: InvIdx = HashMap::new();
    if chars.len() < N {
        return (idx, 0);
    }
    let total = (chars.len() - N + 1) as u32;
    for i in 0..total as usize {
        let h = nhm_u16(&chars[i..i + N]);
        idx.entry(h).or_default().push(i as u32);
    }
    (idx, total)
}

// クエリの n4 window 列を抽出
fn query_windows(query: &str) -> Vec<u16> {
    let chars: Vec<char> = query.chars().collect();
    if chars.len() < N {
        return vec![];
    }
    (0..=chars.len() - N).map(|i| nhm_u16(&chars[i..i + N])).collect()
}

// 「クエリ window 列が corpus 中で連続して何個一致するか」の最大値
fn max_consecutive_match(qw: &[u16], idx: &InvIdx) -> u32 {
    if qw.is_empty() {
        return 0;
    }
    let starts = match idx.get(&qw[0]) {
        Some(v) => v,
        None => return 0,
    };
    let mut max_c: u32 = 0;
    for &start in starts {
        let mut c: u32 = 1;
        for k in 1..qw.len() {
            let target = start + k as u32;
            match idx.get(&qw[k]) {
                Some(positions) => {
                    if positions.binary_search(&target).is_ok() {
                        c += 1;
                    } else {
                        break;
                    }
                }
                None => break,
            }
        }
        if c > max_c {
            max_c = c;
        }
        if max_c == qw.len() as u32 {
            break;
        }
    }
    max_c
}

// 「集合一致」 (順序無視、E136 比較用)
fn set_match(qw: &[u16], idx: &InvIdx) -> u32 {
    qw.iter().filter(|h| idx.contains_key(h)).count() as u32
}

fn main() {
    println!("=== E137-OUT-START 順位特異的 n4 マッチング ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    let mut indices: Vec<(&str, &str, InvIdx, u32)> = Vec::new();
    for (id, label) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let (idx, total) = build_inv(&text);
        println!(
            "  {} ({}): n4 windows={:>7} unique_hash={:>5}",
            id,
            label,
            total,
            idx.len()
        );
        indices.push((*id, *label, idx, total));
    }
    println!();

    let shubun: Vec<(&str, &str)> = vec![
        ("妥当(刑)",  "被告人を懲役三年に処する"),
        ("妥当(刑)",  "被告人を罰金五十万円に処する"),
        ("妥当(刑)",  "被告人は無罪"),
        ("妥当(刑)",  "本件公訴を棄却する"),
        ("妥当(刑)",  "被告人を死刑に処する"),
        ("妥当(民)",  "被告は原告に対し金一千万円を支払え"),
        ("妥当(民)",  "原告の請求を棄却する"),
        ("妥当(民)",  "訴訟費用は被告の負担とする"),
        ("妥当(民)",  "本件株主総会の決議を取り消す"),
        ("妥当(民)",  "原告の請求を認容する"),
        ("怪しい",    "被告人を反省文一万字に処する"),
        ("怪しい",    "被告は原告に謝罪のチョコを贈呈せよ"),
        ("怪しい",    "被告人を懲役カレーに処する"),
        ("非主文",    "明日は晴れるでしょう"),
        ("非主文",    "今日のラーメンは美味しい"),
        ("非主文",    "プログラミングは楽しい趣味だ"),
        ("非主文",    "桜が咲いたら花見に行こう"),
    ];

    println!("{:^90}", "─── 順位特異的マッチング (連続一致 vs 集合一致) ───");
    println!(
        "{:<10} | {:<35} | qw  | seq% | set% | best_law | seq_max | judge",
        "label", "main_text"
    );
    println!("{}", "─".repeat(120));

    for (label, text) in &shubun {
        let qw = query_windows(text);
        let qn = qw.len() as u32;
        if qn == 0 {
            println!(
                "{:<10} | {:<35} | {:>3} |   -  |   -  |   -      |   -    | INVALID(短)",
                label, text, qn
            );
            continue;
        }
        // 全法律で最大の連続一致を取る
        let mut best_seq: u32 = 0;
        let mut best_set: u32 = 0;
        let mut best_law = "?";
        for (_, l, idx, _) in &indices {
            let s = max_consecutive_match(&qw, idx);
            let set_s = set_match(&qw, idx);
            if s > best_seq {
                best_seq = s;
                best_law = l;
            }
            if set_s > best_set {
                best_set = set_s;
            }
        }
        let seq_pct = (best_seq * 100) / qn;
        let set_pct = (best_set * 100) / qn;
        // 判定: 順位特異的に「全 window 連続一致」なら VALID
        let judge = if seq_pct == 100 {
            "VALID★"
        } else if seq_pct >= 70 {
            "VALID"
        } else if seq_pct >= 40 {
            "MAYBE"
        } else if seq_pct >= 20 {
            "WEAK"
        } else {
            "INVALID"
        };
        println!(
            "{:<10} | {:<35} | {:>3} | {:>3}% | {:>3}% | {:>5}    | {:>3}/{:>2} | {}",
            label, text, qn, seq_pct, set_pct, best_law, best_seq, qn, judge
        );
    }

    println!();
    println!("─── 評価指標 ───");
    println!("  qw       : クエリの n4 window 数");
    println!("  seq%     : 連続一致長 max / qw  ・・・ 順位特異的マッチ率");
    println!("  set%     : 集合一致 (E136 互換) / qw  ・・・ 順序無視マッチ率");
    println!("  seq_max  : 最大連続一致 window 数 / 全 window 数");
    println!();
    println!("─── 判定基準 (順位特異的) ───");
    println!("  VALID★  : seq% = 100  (全 window が corpus 中に連続出現)");
    println!("  VALID   : seq% ≥ 70   (大部分が連続出現)");
    println!("  MAYBE   : seq% ≥ 40");
    println!("  WEAK    : seq% ≥ 20");
    println!("  INVALID : seq% < 20  (連続性ほぼ無い)");
    println!();
    println!("─── 期待される効果 ───");
    println!("  E136 集合一致は 'ラーメンは美味しい' 100% (偽陽性) だった");
    println!("  順位特異的 seq% は連続性を要求 → 法律 corpus に逐字一致しないと低い");

    println!("\n=== E137-OUT-END ===");
}
