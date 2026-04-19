// E140: IDF^2 対角単位行列化 (整数 IDF whitening)
//
// 数学的構造:
//   D = diag(idf_1^2, idf_2^2, ..., idf_K^2)   ← 各 hash の重み平方
//   D を単位行列に正規化 ⇔ 全 hash 軸を等方化 (whitening)
//   √(IDF^2) = |IDF| = w_i  ← 整数 IDF (NUM_LAWS - df_i)
//
// w_i = N - df_i (整数, 0..N)
//   df=N (全法律, 汎用語)   → w=0  ← 無視
//   df=1 (専門語, 1 法律のみ) → w=N-1 ← 最大重視
//   df=0 (法律外)           → w=N  ← 法律外検出に使う
//
// E139 の 'ラーメンは刑訴判定' 退化を救う直接処方箋

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const NUM_LAWS: u32 = 6;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

fn build_set(text: &str) -> HashSet<u16> {
    let chars: Vec<char> = text.chars().collect();
    let mut s = HashSet::new();
    if chars.len() < N { return s; }
    for i in 0..=chars.len() - N {
        s.insert(nhm_u16(&chars[i..i + N]));
    }
    s
}

fn query_hashes(text: &str) -> HashSet<u16> {
    build_set(text)
}

// 各 hash について「何法律に出るか」(0..NUM_LAWS+1)
// 法律外も含む拡張 DF (corpus 全体に出るか + 出ない場合 0)
fn build_df(sets: &[HashSet<u16>]) -> HashMap<u16, u32> {
    let mut df: HashMap<u16, u32> = HashMap::new();
    for s in sets {
        for h in s {
            *df.entry(*h).or_insert(0) += 1;
        }
    }
    df
}

// 整数 IDF: w = NUM_LAWS - df    (df=0 のとき w=NUM_LAWS とする)
fn idf_w(df_map: &HashMap<u16, u32>, h: u16) -> u32 {
    let df = df_map.get(&h).copied().unwrap_or(0);
    NUM_LAWS - df
}

// 重み付き intersect: sum_{h in Q ∩ L} w_h
fn weighted_inter(q: &HashSet<u16>, law: &HashSet<u16>, df_map: &HashMap<u16, u32>) -> u32 {
    q.iter().filter(|h| law.contains(*h)).map(|h| idf_w(df_map, *h)).sum()
}

// クエリ全体の総重み (分母)
fn weighted_total(q: &HashSet<u16>, df_map: &HashMap<u16, u32>) -> u32 {
    q.iter().map(|h| idf_w(df_map, *h)).sum()
}

// クエリのうち corpus 外 (df=0, w=NUM_LAWS) の重み合計 = NOR 重み
fn weighted_outside(q: &HashSet<u16>, df_map: &HashMap<u16, u32>) -> u32 {
    q.iter().filter(|h| !df_map.contains_key(*h)).map(|h| idf_w(df_map, *h)).sum()
}

fn main() {
    println!("=== E140-OUT-START IDF^2 対角単位行列化 (整数 IDF whitening) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    let mut sets: Vec<(&str, &str, HashSet<u16>)> = Vec::new();
    for (id, label) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        sets.push((*id, *label, build_set(&text)));
    }
    let only_sets: Vec<HashSet<u16>> = sets.iter().map(|(_, _, s)| s.clone()).collect();
    let df_map = build_df(&only_sets);

    // ─── DF 分布 (各 hash が何法律に出るか) ───
    let mut df_dist = [0u32; (NUM_LAWS + 1) as usize];
    for d in df_map.values() {
        df_dist[*d as usize] += 1;
    }
    println!("─── DF 分布 (各 hash が何法律に出るか) ───");
    println!("{:<6} | {:<6} | {:>10} | 種別", "df", "w=N-df", "hash 数");
    println!("{}", "─".repeat(60));
    for df in 0..=NUM_LAWS as usize {
        let w = NUM_LAWS as i32 - df as i32;
        let kind = match df {
            0 => "法律外 (corpus に無い hash)",
            1 => "専門語 (1 法律のみ) ★最高重み",
            2 => "準専門語",
            d if d == NUM_LAWS as usize => "汎用定型語 ★重み 0 (無視)",
            _ => "横断語彙",
        };
        let count = if df == 0 {
            65536 - df_map.len() as u32
        } else {
            df_dist[df]
        };
        println!("{:<6} | {:<6} | {:>10} | {}", df, w, count, kind);
    }
    println!();

    // ─── 重み付き AND マトリックス (整数 IDF^2 内積) ───
    println!("─── 重み付き AND popcount マトリックス (Σ w_h for h ∈ A∩B) ───");
    print!("{:<8}", "");
    for (_, l, _) in &sets { print!(" | {:>7}", l); }
    println!();
    println!("{}", "─".repeat(75));
    for (i, (_, l1, s1)) in sets.iter().enumerate() {
        print!("{:<8}", l1);
        for (j, (_, _, s2)) in sets.iter().enumerate() {
            let wand: u32 = s1.iter()
                .filter(|h| s2.contains(*h))
                .map(|h| idf_w(&df_map, *h))
                .sum();
            print!(" | {:>7}", wand);
            let _ = (i, j);
        }
        println!();
    }
    println!();

    // ─── 主文判定: 単純 set% vs IDF-weighted score ───
    let shubun: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(刑)", "被告人を罰金五十万円に処する"),
        ("妥当(刑)", "被告人は無罪"),
        ("妥当(民)", "被告は原告に対し金一千万円を支払え"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(民)", "訴訟費用は被告の負担とする"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("怪しい",   "被告人を懲役カレーに処する"),
        ("怪しい",   "被告は原告に謝罪のチョコを贈呈せよ"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── 主文ごとの IDF 重み付き法律 score (Σ w_h for h ∈ Q∩L) ───");
    print!("{:<10} | {:<35} | qpop | Wtot | Wout |", "label", "main_text");
    for (_, l, _) in &sets { print!(" {:>4}", l); }
    println!(" | best (val)");
    println!("{}", "─".repeat(140));

    for (label, text) in &shubun {
        let qs = query_hashes(text);
        let qpop = qs.len() as u32;
        if qpop == 0 {
            println!("{:<10} | {:<35} | -   | -    | -    | -- | INVALID(短)", label, text);
            continue;
        }
        let wtot = weighted_total(&qs, &df_map);
        let wout = weighted_outside(&qs, &df_map);
        let mut scores: Vec<(u32, &str)> = Vec::new();
        for (_, l, s) in &sets {
            let sc = weighted_inter(&qs, s, &df_map);
            scores.push((sc, *l));
        }
        let (best_val, best_law) = scores.iter().max_by_key(|x| x.0).copied().unwrap();
        print!("{:<10} | {:<35} | {:>4} | {:>4} | {:>4} |", label, text, qpop, wtot, wout);
        for (sc, _) in &scores { print!(" {:>4}", sc); }
        println!(" | {} ({})", best_law, best_val);
    }
    println!();

    // ─── 判定指標: IDF-weighted in% / out% ───
    println!("─── IDF 重み付き含有率 / 異物率 / 専門度 ───");
    println!("{:<10} | {:<35} | in%(w) | out%(w) | spec_w | judge", "label", "main_text");
    println!("{}", "─".repeat(110));
    for (label, text) in &shubun {
        let qs = query_hashes(text);
        let qpop = qs.len() as u32;
        if qpop == 0 { continue; }
        let wtot = weighted_total(&qs, &df_map);
        let wout = weighted_outside(&qs, &df_map);
        let win = wtot - wout;
        // in% = win / wtot, out% = wout / wtot
        let in_pct = if wtot > 0 { (win * 100) / wtot } else { 0 };
        let out_pct = if wtot > 0 { (wout * 100) / wtot } else { 0 };
        // 専門度: hash あたりの平均重み (高 = 専門, 低 = 汎用)
        let spec_w = if qpop > 0 { (wtot * 10) / qpop } else { 0 }; // x10 fixed point
        let judge = if in_pct >= 80 && out_pct <= 20 && spec_w >= 30 {
            "VALID★ (法律的かつ専門的)"
        } else if in_pct >= 80 && spec_w < 20 {
            "汎用 (法律語彙だが識別力低)"
        } else if out_pct >= 50 {
            "INVALID (異物多)"
        } else if in_pct >= 60 {
            "MAYBE"
        } else {
            "INVALID"
        };
        println!(
            "{:<10} | {:<35} | {:>4}%  | {:>5}%  | {:>4}.{:>1} | {}",
            label, text, in_pct, out_pct, spec_w / 10, spec_w % 10, judge
        );
    }
    println!();

    // ─── E135 と E140 の対比 ───
    println!("─── 比較: 素の AND popcount (E135) vs IDF-weighted AND (E140) ───");
    println!("  例: 民法↔刑訴");
    let mp = &sets.iter().find(|(_, l, _)| *l == "民法").unwrap().2;
    let ks = &sets.iter().find(|(_, l, _)| *l == "刑訴").unwrap().2;
    let raw = mp.iter().filter(|h| ks.contains(*h)).count();
    let weighted: u32 = mp.iter().filter(|h| ks.contains(*h)).map(|h| idf_w(&df_map, *h)).sum();
    let avg_w = weighted as f64 / raw as f64;
    println!("  素 AND popcount     = {} hashes", raw);
    println!("  IDF-weighted AND    = {} (平均重み {:.2})", weighted, avg_w);
    println!("  → 高重みなら専門共有、低重みなら汎用語による hit");

    println!("\n=== E140-OUT-END ===");
}
