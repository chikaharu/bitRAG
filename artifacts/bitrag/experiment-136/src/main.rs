use std::collections::HashSet;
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

type HSet = HashSet<u16>;

fn build_set(text: &str) -> HSet {
    let chars: Vec<char> = text.chars().collect();
    let mut s = HSet::new();
    if chars.len() < N {
        return s;
    }
    for i in 0..=chars.len() - N {
        s.insert(nhm_u16(&chars[i..i + N]));
    }
    s
}

fn iset(a: &HSet, b: &HSet) -> usize {
    a.iter().filter(|h| b.contains(h)).count()
}

// 主文末尾の決定的フレーズだけを採用 (n4 含有を確実にするため 5-7 char)
const SHUBUN_KEYS: &[&str] = &[
    // 刑事主文
    "に処する", "を併科する", "は無罪",
    "を棄却する", "を破棄する", "を差し戻す",
    "の公訴を棄却", "を執行する",
    // 民事主文
    "支払え", "の負担とする", "を取り消す", "を確認する",
    "の請求を棄却", "の請求を認容", "を却下する",
    "とすることができる", "効力を有しない",
];

fn main() {
    println!("=== E136-OUT-START 主文妥当性チェッカー (HashSet 集合演算版) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    // 各法律の n4 hash 集合
    let mut sets: Vec<(&str, &str, HSet)> = Vec::new();
    let mut union_set: HSet = HSet::new();
    for (id, label) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let s = build_set(&text);
        for h in &s {
            union_set.insert(*h);
        }
        println!("  {} ({}): unique n4 hash = {:>5}", id, label, s.len());
        sets.push((*id, *label, s));
    }

    // 主文キーフレーズ集合
    let mut key_set: HSet = HSet::new();
    for k in SHUBUN_KEYS {
        for h in build_set(k) {
            key_set.insert(h);
        }
    }
    // 主文キー ∩ 六法 (実際に法律本文中に現れる主文片だけ採用)
    let key_in_corpus: HSet = key_set.iter().filter(|h| union_set.contains(h)).cloned().collect();

    println!();
    println!("辞書構築:");
    println!("  六法 union (法律語彙圏)         = {:>5} hashes", union_set.len());
    println!("  主文キー全体                    = {:>5} hashes", key_set.len());
    println!("  主文キー ∩ 六法 (有効主文片)    = {:>5} hashes", key_in_corpus.len());
    println!();

    let shubun: Vec<(&str, &str)> = vec![
        ("妥当(刑)",  "被告人を懲役三年に処する"),
        ("妥当(刑)",  "被告人を罰金五十万円に処する"),
        ("妥当(刑)",  "被告人は無罪"),
        ("妥当(刑)",  "本件公訴を棄却する"),
        ("妥当(民)",  "被告は原告に対し金一千万円を支払え"),
        ("妥当(民)",  "原告の請求を棄却する"),
        ("妥当(民)",  "訴訟費用は被告の負担とする"),
        ("妥当(民)",  "本件株主総会の決議を取り消す"),
        ("妥当(民)",  "被告は原告に対し金壱百万円を支払え"),
        ("怪しい",    "被告人を反省文一万字に処する"),
        ("怪しい",    "被告は原告に謝罪のチョコを贈呈せよ"),
        ("怪しい",    "被告人を懲役カレーに処する"),
        ("非主文",    "明日は晴れるでしょう"),
        ("非主文",    "今日のラーメンは美味しい"),
        ("非主文",    "プログラミングは楽しい趣味だ"),
        ("非主文",    "桜が咲いたら花見に行こう"),
    ];

    println!("{:^80}", "─── 主文妥当性判定 ───");
    println!(
        "{:<10} | {:<35} | qpop | 法律% | 異物% | 主文% | 近接 | 判定",
        "label", "main_text"
    );
    println!("{}", "─".repeat(110));

    for (label, text) in &shubun {
        let qs = build_set(text);
        let qpop = qs.len();
        if qpop == 0 {
            println!(
                "{:<10} | {:<35} | {:>4} |   -  |   -  |   -  |  -  | INVALID(短)",
                label, text, qpop
            );
            continue;
        }
        let in_corpus = iset(&qs, &union_set);
        let out_corpus = qpop - in_corpus;
        let key_hit = iset(&qs, &key_in_corpus);
        let in_pct = (in_corpus * 100) / qpop;
        let out_pct = (out_corpus * 100) / qpop;
        let key_pct = (key_hit * 100) / qpop;

        // 最近接法律 (各法律集合との交差)
        let mut best_score: usize = 0;
        let mut best_label = "?";
        for (_, l, s) in &sets {
            let sc = iset(&qs, s);
            if sc > best_score {
                best_score = sc;
                best_label = l;
            }
        }

        let judge = if in_pct >= 90 && out_pct <= 10 && key_hit >= 1 {
            "VALID"
        } else if in_pct >= 70 && key_hit >= 1 {
            "MAYBE"
        } else if in_pct >= 70 {
            "WEAK"
        } else {
            "INVALID"
        };

        println!(
            "{:<10} | {:<35} | {:>4} | {:>3}% | {:>3}% | {:>3}% | {:>4} | {}",
            label, text, qpop, in_pct, out_pct, key_pct, best_label, judge
        );
    }

    println!();
    println!("─── 評価指標 (HashSet 集合演算 = bloom 衝突なし) ───");
    println!("  qpop   : 主文の n4 hash 集合サイズ (異なり数)");
    println!("  法律%  : |Q ∩ 六法| / |Q|  ・・・ 法律語彙圏内含有率");
    println!("  異物%  : |Q \\ 六法| / |Q|  ・・・ 六法に無い片の率 (NOR 検索)");
    println!("  主文%  : |Q ∩ 主文キー| / |Q| ・・・ 判決構文片の含有率");
    println!("  近接   : 各法律集合との交差 max → 最尤ドメイン");
    println!();
    println!("─── 判定基準 ───");
    println!("  VALID   : 法律%≥90 ∧ 異物%≤10 ∧ 主文 hit ≥1");
    println!("  MAYBE   : 法律%≥70 ∧ 主文 hit ≥1");
    println!("  WEAK    : 法律%≥70 (主文片無し)");
    println!("  INVALID : それ未満");

    println!("\n=== E136-OUT-END ===");
}
