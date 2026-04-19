// E142: Token Rank Function — トークン列の順位を一級市民化
//
// 設計: 各 token (hash u16) に対し 3 種類の順位関数を定義
//   R_tf_j(h)   : 法律 j 内 TF 順位 (1 = 最頻出)
//   R_idf(h)    : グローバル IDF² 順位 (1 = 最高重み, 希少)
//   R_pos_j(h)  : 法律 j 内 初出位置順位 (1 = 文書冒頭)
//
// 演算:
//   top-K rank filter : rank ≤ K の token のみ通す (= 専門語抽出)
//   rank-weighted hit : Σ (K - rank + 1) for h ∈ Q ∩ L (上位ほど重い)
//   Spearman 距離     : Σ (R_q(h) - R_l(h))² (整数, 同順位構造の近さ)
//
// 目標: E140/E141 で残った『ラーメン偽陽性』を rank filter で消す

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;
const TOP_K_PROFILE: u32 = 1000;  // 上位 1000 rank で profile 評価

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

// TF テーブル: hash -> count
fn build_tf(chars: &[char]) -> HashMap<u16, u32> {
    let mut tf = HashMap::new();
    if chars.len() < N { return tf; }
    for i in 0..=chars.len() - N {
        *tf.entry(nhm_u16(&chars[i..i + N])).or_insert(0) += 1;
    }
    tf
}

// 初出位置テーブル: hash -> first_pos
fn build_firstpos(chars: &[char]) -> HashMap<u16, u32> {
    let mut fp = HashMap::new();
    if chars.len() < N { return fp; }
    for i in 0..=chars.len() - N {
        let h = nhm_u16(&chars[i..i + N]);
        fp.entry(h).or_insert(i as u32);
    }
    fp
}

// 順位テーブル: 値の降順 (TF) または 昇順 (位置) でソートして rank 1..N を割り当て
// desc=true: 大きい値ほど rank 小 (TF order)
// desc=false: 小さい値ほど rank 小 (position order)
fn build_rank<F: Fn(u32, u32) -> std::cmp::Ordering>(
    tbl: &HashMap<u16, u32>, cmp: F
) -> HashMap<u16, u32> {
    let mut sorted: Vec<(u16, u32)> = tbl.iter().map(|(&k, &v)| (k, v)).collect();
    sorted.sort_by(|a, b| cmp(a.1, b.1));
    let mut rank = HashMap::new();
    for (i, (h, _)) in sorted.iter().enumerate() {
        rank.insert(*h, (i + 1) as u32);
    }
    rank
}

// 順位プロファイル統計
fn rank_stats(qs: &HashSet<u16>, rank_tbl: &HashMap<u16, u32>) -> (u32, u32, u32, u32, u32) {
    // returns (n_in_table, top100_hits, top1000_hits, mean_rank, median_rank)
    let mut ranks: Vec<u32> = qs.iter().filter_map(|h| rank_tbl.get(h).copied()).collect();
    if ranks.is_empty() { return (0, 0, 0, 0, 0); }
    ranks.sort();
    let n = ranks.len() as u32;
    let top100 = ranks.iter().filter(|r| **r <= 100).count() as u32;
    let top1k  = ranks.iter().filter(|r| **r <= 1000).count() as u32;
    let mean   = ranks.iter().sum::<u32>() / n;
    let median = ranks[(n / 2) as usize];
    (n, top100, top1k, mean, median)
}

// rank-weighted hit: Σ max(0, K - rank + 1) for h ∈ Q ∩ L
fn rank_weighted_hit(qs: &HashSet<u16>, rank_tbl: &HashMap<u16, u32>, k: u32) -> u32 {
    qs.iter().filter_map(|h| rank_tbl.get(h)).filter(|r| **r <= k).map(|r| k - *r + 1).sum()
}

// Spearman 距離: Σ (R_q(h) - R_l(h))² (h ∈ Q ∩ both tables)
fn spearman_dist(qs: &HashSet<u16>, rank_q: &HashMap<u16, u32>, rank_l: &HashMap<u16, u32>) -> u64 {
    let mut sum = 0u64;
    for h in qs {
        if let (Some(&rq), Some(&rl)) = (rank_q.get(h), rank_l.get(h)) {
            let d = rq as i64 - rl as i64;
            sum += (d * d) as u64;
        }
    }
    sum
}

fn main() {
    println!("=== E142-OUT-START Token Rank Function ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    // Build TF and FirstPos tables for each law
    let mut tfs: Vec<HashMap<u16, u32>> = Vec::new();
    let mut fps: Vec<HashMap<u16, u32>> = Vec::new();
    let mut sets: Vec<HashSet<u16>> = Vec::new();

    for (id, _) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let chars: Vec<char> = text.chars().collect();
        let tf = build_tf(&chars);
        let fp = build_firstpos(&chars);
        let s: HashSet<u16> = tf.keys().copied().collect();
        tfs.push(tf);
        fps.push(fp);
        sets.push(s);
    }

    // Build rank tables
    let r_tf:  Vec<HashMap<u16, u32>> = tfs.iter().map(|tf|
        build_rank(tf, |a, b| b.cmp(&a))    // TF desc → rank 1 = 最頻出
    ).collect();
    let r_pos: Vec<HashMap<u16, u32>> = fps.iter().map(|fp|
        build_rank(fp, |a, b| a.cmp(&b))    // pos asc → rank 1 = 最早出現
    ).collect();

    // Global IDF rank: df 計算 → IDF^2 = (N-df)^2 → 降順 rank
    let mut df: HashMap<u16, u32> = HashMap::new();
    for s in &sets { for h in s { *df.entry(*h).or_insert(0) += 1; } }
    let idf2: HashMap<u16, u32> = df.iter().map(|(&h, &d)| {
        let w = NUM_LAWS as u32 - d;
        (h, w * w)
    }).collect();
    let r_idf = build_rank(&idf2, |a, b| b.cmp(&a));   // IDF² desc

    println!("─── 順位テーブルのサイズ ───");
    println!("  Global IDF² rank table : {} hashes", r_idf.len());
    for (i, (_, l)) in laws.iter().enumerate() {
        println!("  {} TF rank table       : {:>5} hashes,  pos rank: {:>5}", l, r_tf[i].len(), r_pos[i].len());
    }
    println!();

    // ─── Global IDF² rank の上位/下位 hash 例示 ───
    println!("─── Global IDF² rank: 上位 (専門, 重要) と 下位 (汎用) ───");
    let mut by_rank: Vec<(u16, u32)> = r_idf.iter().map(|(&k, &v)| (k, v)).collect();
    by_rank.sort_by_key(|x| x.1);
    println!("  TOP rank=1 hash 0x{:04x} (idf²={}, df={})", by_rank[0].0, idf2[&by_rank[0].0], df[&by_rank[0].0]);
    println!("  TOP rank=10                idf²={}", idf2[&by_rank[9].0]);
    println!("  TOP rank=100               idf²={}", idf2[&by_rank[99].0]);
    println!("  TOP rank=1000              idf²={}", idf2[&by_rank[999].0]);
    println!("  TOP rank=10000             idf²={}", idf2[&by_rank[9999].0]);
    println!("  BOT rank=last  idf²={} (汎用)", by_rank.last().unwrap().1);
    println!();

    // ─── クエリの rank profile ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(刑)", "被告人を罰金五十万円に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(民)", "訴訟費用は被告の負担とする"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("怪しい",   "被告人を懲役カレーに処する"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    fn build_qset(text: &str) -> HashSet<u16> {
        let chars: Vec<char> = text.chars().collect();
        let mut s = HashSet::new();
        if chars.len() < N { return s; }
        for i in 0..=chars.len() - N { s.insert(nhm_u16(&chars[i..i + N])); }
        s
    }

    println!("─── クエリの Global IDF² rank profile ───");
    println!("    n      = クエリ token 数 (in IDF table)");
    println!("    top100 = IDF rank ≤ 100 の token 数 (専門語量)");
    println!("    top1k  = IDF rank ≤ 1000 の token 数");
    println!("    mean   = 平均 rank (低 = 専門寄り, 高 = 汎用寄り)");
    println!("    median = 中央 rank");
    println!();
    println!("{:<10} | {:<35} |   n | t100 | t1k  |  mean  | median | judge", "label", "query");
    println!("{}", "─".repeat(120));
    for (label, text) in &queries {
        let qs = build_qset(text);
        let (n, t100, t1k, mean, median) = rank_stats(&qs, &r_idf);
        // 判定: top1k ≥ 50% AND mean ≤ 25000 → VALID専門
        //       top1k ≥ 30% → MAYBE
        //       mean > 35000 → INVALID 汎用
        let t1k_pct = if n > 0 { t1k * 100 / n } else { 0 };
        let judge = if t1k_pct >= 50 && mean <= 25000 {
            "VALID★ (上位順位 token 多)"
        } else if t1k_pct >= 30 {
            "MAYBE (混合)"
        } else if mean > 35000 {
            "INVALID (低順位 token 偏在)"
        } else {
            "WEAK"
        };
        println!("{:<10} | {:<35} | {:>3} | {:>4} | {:>4} | {:>6} | {:>6} | {}",
                 label, text, n, t100, t1k, mean, median, judge);
    }
    println!();

    // ─── 法律別 TF rank profile (どの法律で『重要』か) ───
    println!("─── クエリの法律別 TF rank-weighted hit (K=500) ───");
    println!("    Σ (K - rank_law(h) + 1) for h ∈ Q ∩ L,  rank ≤ K");
    println!("    上位順位 token を共有する法律ほど高 score");
    print!("{:<10} | {:<35} |", "label", "query");
    for (_, l) in &laws { print!(" {:>7}", l); }
    println!(" | best");
    println!("{}", "─".repeat(140));
    for (label, text) in &queries {
        let qs = build_qset(text);
        let mut scores: Vec<(u32, &str)> = Vec::new();
        for (i, (_, l)) in laws.iter().enumerate() {
            let s = rank_weighted_hit(&qs, &r_tf[i], 500);
            scores.push((s, *l));
        }
        let best = scores.iter().max_by_key(|x| x.0).unwrap();
        print!("{:<10} | {:<35} |", label, text);
        for (s, _) in &scores { print!(" {:>7}", s); }
        println!(" | {} ({})", best.1, best.0);
    }
    println!();

    // ─── Spearman 順位距離: クエリ rank vs 法律 rank ───
    println!("─── Spearman 整数距離: Σ(R_q(h) - R_law(h))² ───");
    println!("    クエリ自身の TF rank と法律の TF rank の構造的近さ");
    println!("    値が小さい = 順位構造が一致 (主題が同じ)");
    print!("{:<10} | {:<35} |", "label", "query");
    for (_, l) in &laws { print!(" {:>9}", l); }
    println!(" | nearest");
    println!("{}", "─".repeat(150));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let q_tf = build_tf(&chars);
        let q_rank = build_rank(&q_tf, |a, b| b.cmp(&a));
        let qs: HashSet<u16> = q_tf.keys().copied().collect();
        if qs.is_empty() { continue; }
        let mut dists: Vec<(u64, &str)> = Vec::new();
        for (i, (_, l)) in laws.iter().enumerate() {
            let d = spearman_dist(&qs, &q_rank, &r_tf[i]);
            dists.push((d, *l));
        }
        let nearest = dists.iter().min_by_key(|x| x.0).unwrap();
        print!("{:<10} | {:<35} |", label, text);
        for (d, _) in &dists { print!(" {:>9}", d); }
        println!(" | {} ({})", nearest.1, nearest.0);
    }
    println!();

    // ─── 順位フィルタ実演: top-K filter で『ラーメン』の偽陽性退化を確認 ───
    println!("─── top-K rank filter の効果: 偽陽性 token の除去 ───");
    let ramen_qs = build_qset("今日のラーメンは美味しい");
    let mut ramen_ranks: Vec<u32> = ramen_qs.iter().filter_map(|h| r_idf.get(h).copied()).collect();
    ramen_ranks.sort();
    println!("  ラーメン全 token の IDF² rank 分布: {:?}", ramen_ranks);
    println!("  → 上位 1000 rank に入る token: {} 個", ramen_ranks.iter().filter(|r| **r <= 1000).count());
    println!("  → 平均 rank: {} (高 = 汎用 token 多)",
             if !ramen_ranks.is_empty() { ramen_ranks.iter().sum::<u32>() / ramen_ranks.len() as u32 } else { 0 });

    let chouek_qs = build_qset("被告人を懲役三年に処する");
    let mut chouek_ranks: Vec<u32> = chouek_qs.iter().filter_map(|h| r_idf.get(h).copied()).collect();
    chouek_ranks.sort();
    println!("  懲役三年 全 token の IDF² rank 分布: {:?}", chouek_ranks);
    println!("  → 上位 1000 rank に入る token: {} 個", chouek_ranks.iter().filter(|r| **r <= 1000).count());
    println!("  → 平均 rank: {}",
             if !chouek_ranks.is_empty() { chouek_ranks.iter().sum::<u32>() / chouek_ranks.len() as u32 } else { 0 });

    println!("\n=== E142-OUT-END ===");
}
