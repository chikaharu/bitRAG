// E143: Token Pathway — n4 token 間の遷移エッジを一級市民化
//
// 構造:
//   doc を n4 token 列 [t_0, t_1, ..., t_m] に変換
//   pathway = HashMap<(u16, u16), u32>  edge multiset
//   各エッジ (t_i, t_{i+1}) は文字 8 個分の context = n8 相当
//
// 演算:
//   query pathway hit  : |Q_edges ∩ L_edges| / |Q_edges|
//   path DF           : 何法律の pathway に存在するエッジか (0..6)
//   weighted pathway   : (NUM_LAWS - path_df) で whitening (E140 の edge 版)
//
// 目標: E142 で残った『カレー』『請求棄却→刑訴誤判定』など、
//       単一 token では捉えられない文脈を edge で識別

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

fn token_seq(chars: &[char]) -> Vec<u16> {
    let mut v = Vec::new();
    if chars.len() < N { return v; }
    for i in 0..=chars.len() - N {
        v.push(nhm_u16(&chars[i..i + N]));
    }
    v
}

fn build_pathway(chars: &[char]) -> HashMap<(u16, u16), u32> {
    let toks = token_seq(chars);
    let mut p = HashMap::new();
    if toks.len() < 2 { return p; }
    for w in toks.windows(2) {
        *p.entry((w[0], w[1])).or_insert(0) += 1;
    }
    p
}

// クエリ pathway を doc pathway と照合
// returns (edge_hits, total_edges, max_consecutive)
fn query_match(q_chars: &[char], law_pw: &HashMap<(u16, u16), u32>) -> (u32, u32, u32) {
    let toks = token_seq(q_chars);
    if toks.len() < 2 { return (0, 0, 0); }
    let mut hits = 0;
    let mut total = 0;
    let mut cur_run = 0;
    let mut max_run = 0;
    for w in toks.windows(2) {
        total += 1;
        if law_pw.contains_key(&(w[0], w[1])) {
            hits += 1;
            cur_run += 1;
            if cur_run > max_run { max_run = cur_run; }
        } else {
            cur_run = 0;
        }
    }
    (hits, total, max_run)
}

// edge DF テーブル: (a, b) -> 何法律の pathway に出るか
fn build_edge_df(pws: &[HashMap<(u16, u16), u32>]) -> HashMap<(u16, u16), u32> {
    let mut df: HashMap<(u16, u16), u32> = HashMap::new();
    for pw in pws {
        for &edge in pw.keys() {
            *df.entry(edge).or_insert(0) += 1;
        }
    }
    df
}

// IDF^2 重み付き pathway hit (edge whitening)
fn weighted_match(q_chars: &[char], law_pw: &HashMap<(u16, u16), u32>, edge_df: &HashMap<(u16, u16), u32>) -> u32 {
    let toks = token_seq(q_chars);
    if toks.len() < 2 { return 0; }
    let mut score = 0u32;
    for w in toks.windows(2) {
        let edge = (w[0], w[1]);
        if law_pw.contains_key(&edge) {
            let df = edge_df.get(&edge).copied().unwrap_or(0);
            let w_e = NUM_LAWS as u32 - df;  // edge IDF
            score += w_e;
        }
    }
    score
}

fn main() {
    println!("=== E143-OUT-START Token Pathway (n4 bigram = n8 context) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    let mut pws: Vec<HashMap<(u16, u16), u32>> = Vec::new();
    let mut chars_of: Vec<Vec<char>> = Vec::new();
    for (id, _) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let chars: Vec<char> = text.chars().collect();
        pws.push(build_pathway(&chars));
        chars_of.push(chars);
    }

    // ─── pathway サイズ (edge 数) ───
    println!("─── 各法律の pathway 規模 ───");
    println!("{:<8} | {:>8} | {:>10} | {:>8}", "法律", "n4 toks", "uniq edges", "edge/tok");
    println!("{}", "─".repeat(50));
    for (i, (_, l)) in laws.iter().enumerate() {
        let toks = chars_of[i].len() - N + 1;
        let uniq = pws[i].len();
        println!("{:<8} | {:>8} | {:>10} | {:>6.3}", l, toks, uniq, uniq as f64 / toks as f64);
    }
    println!();

    // ─── edge DF テーブル (何法律に出るエッジか) ───
    let edge_df = build_edge_df(&pws);
    let mut df_dist = [0u32; (NUM_LAWS + 1) as usize];
    for &d in edge_df.values() { df_dist[d as usize] += 1; }
    println!("─── edge DF 分布 (何法律の pathway に出るエッジか) ───");
    println!("{:<5} | {:<5} | {:>10} | 種別", "df", "w", "edges");
    println!("{}", "─".repeat(60));
    for df in 1..=NUM_LAWS {
        let w = NUM_LAWS - df;
        let kind = match df {
            1 => "★単一法律専門エッジ (最高重み)",
            6 => "汎用エッジ (重み 0)",
            _ => "横断エッジ",
        };
        println!("{:<5} | {:<5} | {:>10} | {}", df, w, df_dist[df], kind);
    }
    let total_unique_edges: u32 = df_dist.iter().sum();
    println!("  total unique edges = {}", total_unique_edges);
    println!();

    // ─── E140 hash 値域との比較 ───
    println!("─── E140 vs E143 値域比較 ───");
    println!("  E140 (n4 hash):   17428 + 16711 + ... + 948 = 56582 unique tokens");
    println!("  E143 (n4 edges):  {:>5} unique edges = {:.1}× 値域拡大", total_unique_edges, total_unique_edges as f64 / 56582.0);
    println!("  → 文脈拡張 (n4→n8相当) で hash 衝突空間が拡大");
    println!();

    // ─── クエリの pathway 照合 ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(刑)", "被告人を罰金五十万円に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(民)", "訴訟費用は被告の負担とする"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("怪しい",   "被告人を懲役カレーに処する"),
        ("怪しい",   "被告は原告に謝罪のチョコを贈呈せよ"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリ pathway 素 hit (edges in Q ∩ L) ───");
    print!("{:<10} | {:<35} | edges |", "label", "query");
    for (_, l) in &laws { print!(" {:>6}", l); }
    println!(" | best (max_run)");
    println!("{}", "─".repeat(140));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let q_edges = if chars.len() >= N + 1 { chars.len() - N } else { 0 };
        let mut hits_per_law: Vec<(u32, u32, &str)> = Vec::new();
        for (i, (_, l)) in laws.iter().enumerate() {
            let (h, _, mr) = query_match(&chars, &pws[i]);
            hits_per_law.push((h, mr, *l));
        }
        let best = hits_per_law.iter().max_by_key(|x| x.0).unwrap();
        print!("{:<10} | {:<35} | {:>5} |", label, text, q_edges);
        for (h, _, _) in &hits_per_law { print!(" {:>6}", h); }
        println!(" | {} ({}, run={})", best.2, best.0, best.1);
    }
    println!();

    // ─── IDF² 重み付き pathway hit (edge whitening) ───
    println!("─── IDF²-weighted pathway hit: Σ (NUM_LAWS - edge_df(e)) for e ∈ Q∩L ───");
    print!("{:<10} | {:<35} |", "label", "query");
    for (_, l) in &laws { print!(" {:>6}", l); }
    println!(" | best | judge");
    println!("{}", "─".repeat(150));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let q_edges = if chars.len() >= N + 1 { chars.len() - N } else { 0 } as u32;
        let mut scores: Vec<(u32, &str)> = Vec::new();
        for (i, (_, l)) in laws.iter().enumerate() {
            scores.push((weighted_match(&chars, &pws[i], &edge_df), *l));
        }
        let best = scores.iter().max_by_key(|x| x.0).unwrap();
        let total_hits: u32 = scores.iter().map(|x| x.0).sum();
        let judge = if best.0 == 0 {
            "INVALID★ (法律 pathway に存在しない)"
        } else if best.0 >= 15 && q_edges > 0 && best.0 * 100 / q_edges.max(1) >= 100 {
            "VALID★ (専門 pathway 高密度)"
        } else if best.0 >= 5 {
            "MAYBE"
        } else {
            "WEAK"
        };
        print!("{:<10} | {:<35} |", label, text);
        for (s, _) in &scores { print!(" {:>6}", s); }
        println!(" | {} ({}) | {}", best.1, best.0, judge);
    }
    println!();

    // ─── 詳細: 各クエリの edge ごとの DF 分布 ───
    println!("─── クエリ edge ごとの DF 分布 (どの edge が何法律に出るか) ───");
    let detail_q: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("怪しい",   "被告人を懲役カレーに処する"),
    ];
    for (label, text) in &detail_q {
        let chars: Vec<char> = text.chars().collect();
        let toks = token_seq(&chars);
        if toks.len() < 2 { continue; }
        println!("  [{}] {}", label, text);
        let mut df_summary = [0u32; (NUM_LAWS + 2) as usize];  // 0 = corpus 外
        for w in toks.windows(2) {
            let edge = (w[0], w[1]);
            let df = edge_df.get(&edge).copied().unwrap_or(0);
            df_summary[df as usize] += 1;
        }
        print!("    edges by DF:");
        for df in 0..=NUM_LAWS {
            let kind = match df {
                0 => "外",
                1 => "専門",
                6 => "汎用",
                _ => "横断",
            };
            print!("  df={}({})={}", df, kind, df_summary[df]);
        }
        println!();
    }

    println!("\n=== E143-OUT-END ===");
}
