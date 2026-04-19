// E144: Token Pathway as PDF — pathway を生成確率密度として扱う
//
// 構造:
//   各法律 L で empirical PDF: P_L(e) = c_L(e) / N_L
//   クエリ Q の尤度 (log scale): log P(Q|L) = Σ log P_L(e) - 不在は penalty
//
// 整数化 (float/log 排除):
//   1) edge を TF 順位で表現: R_L(e) = c_L(e) の降順 rank
//      → log P_L(e) ≈ -log(rank) の単調代理 = -bit_length(rank)
//   2) bit_length(rank) = 整数 log2 ≈ rank 拡大の桁数 = u32::leading_zeros 補
//   3) score(Q|L) = Σ bit_length(R_L(e))    低 = 高尤度
//   4) 不在 edge: penalty = bit_length(|L_edges| + 1)
//   5) 法律サイズ正規化: score / |Q_edges| (= 1 edge 当たり平均 bit)
//
// 結果: 最尤法律 = argmin score(Q|L)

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

fn token_seq(chars: &[char]) -> Vec<u16> {
    let mut v = Vec::new();
    if chars.len() < N { return v; }
    for i in 0..=chars.len() - N { v.push(nhm_u16(&chars[i..i + N])); }
    v
}

fn build_edge_count(chars: &[char]) -> HashMap<(u16, u16), u32> {
    let toks = token_seq(chars);
    let mut p = HashMap::new();
    if toks.len() < 2 { return p; }
    for w in toks.windows(2) {
        *p.entry((w[0], w[1])).or_insert(0) += 1;
    }
    p
}

// edge → TF 降順 rank (1 = 最頻出)
fn build_edge_rank(counts: &HashMap<(u16, u16), u32>) -> HashMap<(u16, u16), u32> {
    let mut sorted: Vec<((u16, u16), u32)> = counts.iter().map(|(&k, &v)| (k, v)).collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    let mut r = HashMap::new();
    for (i, (e, _)) in sorted.iter().enumerate() {
        r.insert(*e, (i + 1) as u32);
    }
    r
}

// 整数 log2 = bit_length
#[inline]
fn ilog2(x: u32) -> u32 {
    if x == 0 { 0 } else { 32 - x.leading_zeros() }
}

// 不在 edge のペナルティ = bit_length(|L_edges| + 1)
fn penalty(law_size: usize) -> u32 {
    ilog2((law_size + 1) as u32)
}

// 整数 log-likelihood surrogate: Σ ilog2(R_L(e)) (低=高尤度), 不在は penalty
fn nll_score(q_chars: &[char], rank_tbl: &HashMap<(u16, u16), u32>, law_size: usize) -> (u32, u32, u32, u32) {
    // returns (total_nll, n_edges, hits, penalty_count)
    let toks = token_seq(q_chars);
    if toks.len() < 2 { return (0, 0, 0, 0); }
    let pen = penalty(law_size);
    let mut total = 0u32;
    let mut hits = 0u32;
    let mut pens = 0u32;
    let mut n = 0u32;
    for w in toks.windows(2) {
        n += 1;
        if let Some(&r) = rank_tbl.get(&(w[0], w[1])) {
            total += ilog2(r);
            hits += 1;
        } else {
            total += pen;
            pens += 1;
        }
    }
    (total, n, hits, pens)
}

// 平均 NLL per edge (1000 倍 fixed-point で整数比較)
fn avg_nll_x1000(total: u32, n: u32) -> u32 {
    if n == 0 { 0 } else { (total * 1000) / n }
}

fn main() {
    println!("=== E144-OUT-START Token Pathway as PDF (整数尤度) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    let mut counts: Vec<HashMap<(u16, u16), u32>> = Vec::new();
    let mut ranks: Vec<HashMap<(u16, u16), u32>> = Vec::new();
    let mut sizes: Vec<usize> = Vec::new();
    let mut total_edges: Vec<u32> = Vec::new();

    for (id, _) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let chars: Vec<char> = text.chars().collect();
        let c = build_edge_count(&chars);
        let r = build_edge_rank(&c);
        sizes.push(c.len());
        total_edges.push(c.values().sum());
        counts.push(c);
        ranks.push(r);
    }

    // ─── 各法律の PDF 構造 ───
    println!("─── 各法律 pathway PDF の構造 ───");
    println!("{:<8} | {:>10} | {:>10} | {:>8} | {:>8}", "法律", "uniq edges", "total tokens", "penalty", "max_rank");
    println!("{}", "─".repeat(70));
    for (i, (_, l)) in laws.iter().enumerate() {
        let pen = penalty(sizes[i]);
        println!("{:<8} | {:>10} | {:>12} | {:>8} | {:>8}", l, sizes[i], total_edges[i], pen, sizes[i]);
    }
    println!();

    // ─── 各法律の PDF 上位エッジ ───
    println!("─── 民法 pathway PDF の上位エッジ (最頻出 = 最高確率) ───");
    let mut minpo_top: Vec<((u16, u16), u32)> = counts[1].iter().map(|(&k, &v)| (k, v)).collect();
    minpo_top.sort_by(|a, b| b.1.cmp(&a.1));
    for (rank, (edge, c)) in minpo_top.iter().take(10).enumerate() {
        let p_int = (*c * 1000000) / total_edges[1];  // ppm
        println!("  rank {:>2} edge=({:>5},{:>5}) count={:>5} P≈{:>5} ppm  ilog2(rank)={}", rank+1, edge.0, edge.1, c, p_int, ilog2((rank+1) as u32));
    }
    println!();

    // ─── ilog2 の意味 ───
    println!("─── ilog2(rank) = 整数 log-likelihood surrogate ───");
    println!("  rank=1   ilog2=1  (最頻出 = 高尤度 = 1 bit)");
    println!("  rank=2   ilog2=2");
    println!("  rank=4   ilog2=3");
    println!("  rank=16  ilog2=5");
    println!("  rank=256 ilog2=9");
    println!("  rank=65536 ilog2=17");
    println!("  → ilog2(rank) は -log P(edge) の整数代理: 値が小さいほど Q が L から生成されやすい");
    println!();

    // ─── クエリの最尤法律推定 ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(刑)", "被告人を罰金五十万円に処する"),
        ("妥当(刑)", "被告人は無罪"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(民)", "訴訟費用は被告の負担とする"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("怪しい",   "被告人を懲役カレーに処する"),
        ("怪しい",   "被告は原告に謝罪のチョコを贈呈せよ"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリの整数 NLL score (低 = 高尤度) ───");
    println!("    各法律 PDF からクエリ pathway を生成する整数対数尤度");
    println!("    score = Σ ilog2(R_L(edge)),  edge 不在は ilog2(|L|+1) penalty");
    println!();
    print!("{:<10} | {:<35} | edges |", "label", "query");
    for (_, l) in &laws { print!(" {:>5}", l); }
    println!(" | MLE 法律 (avg)");
    println!("{}", "─".repeat(140));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let mut scores: Vec<(u32, u32, u32, &str)> = Vec::new();
        let mut n_edges = 0u32;
        for (i, (_, l)) in laws.iter().enumerate() {
            let (total, n, hits, _pens) = nll_score(&chars, &ranks[i], sizes[i]);
            n_edges = n;
            scores.push((total, hits, n, *l));
        }
        // MLE = argmin total NLL
        let best = scores.iter().min_by_key(|x| x.0).unwrap();
        let avg = avg_nll_x1000(best.0, best.2);
        print!("{:<10} | {:<35} | {:>5} |", label, text, n_edges);
        for (s, _, _, _) in &scores { print!(" {:>5}", s); }
        println!(" | {} ({}.{:>03})", best.3, avg / 1000, avg % 1000);
    }
    println!();

    // ─── 法律サイズ正規化版: avg NLL per edge ───
    println!("─── 法律サイズ正規化 NLL (1 edge 当たり平均 bit) ───");
    println!("    avg = score / n_edges  (法律サイズによらず比較可能)");
    println!();
    print!("{:<10} | {:<35} |", "label", "query");
    for (_, l) in &laws { print!(" {:>6}", l); }
    println!(" | MLE 法律 (avg)");
    println!("{}", "─".repeat(140));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let mut avgs: Vec<(u32, &str)> = Vec::new();
        for (i, (_, l)) in laws.iter().enumerate() {
            let (total, n, _, _) = nll_score(&chars, &ranks[i], sizes[i]);
            let a = avg_nll_x1000(total, n);
            avgs.push((a, *l));
        }
        let best = avgs.iter().min_by_key(|x| x.0).unwrap();
        print!("{:<10} | {:<35} |", label, text);
        for (a, _) in &avgs { print!(" {:>3}.{:>02}", a / 1000, (a / 10) % 100); }
        println!(" | {} ({}.{:>03})", best.1, best.0 / 1000, best.0 % 1000);
    }
    println!();

    // ─── hit 率 + avg NLL の二次元判定 ───
    println!("─── 二次元判定: hit rate × avg NLL ───");
    println!("    hit rate (= H/N)        : 高=本文逐字寄り, 低=未知 token 多");
    println!("    avg NLL                  : 低=高頻度 edge 多, 高=希少 edge 中心");
    println!("    judge: hit≥40% & avg≤4   = VALID★ (本文 paraphrase)");
    println!("           hit=0  & avg=pen  = INVALID (corpus 完全外)");
    println!("           hit<40%           = MAYBE (主文 or 部分 paraphrase)");
    println!();
    print!("{:<10} | {:<35} | best L | hit% | avg | judge", "label", "query");
    println!();
    println!("{}", "─".repeat(120));
    for (label, text) in &queries {
        let chars: Vec<char> = text.chars().collect();
        let mut best: Option<(u32, u32, u32, &str, u32)> = None;
        for (i, (_, l)) in laws.iter().enumerate() {
            let (total, n, hits, _pens) = nll_score(&chars, &ranks[i], sizes[i]);
            let a = avg_nll_x1000(total, n);
            if best.is_none() || a < best.unwrap().4 {
                best = Some((total, n, hits, *l, a));
            }
        }
        if let Some((_total, n, hits, l, avg)) = best {
            let hit_pct = if n > 0 { hits * 100 / n } else { 0 };
            let judge = if hit_pct == 0 {
                "INVALID★ (corpus 外, 生成確率実質 0)"
            } else if hit_pct >= 40 && avg <= 4000 {
                "VALID★ (本文 paraphrase)"
            } else if hit_pct >= 40 {
                "MAYBE (本文寄りだが希少 edge 多)"
            } else {
                "WEAK (部分 hit)"
            };
            println!("{:<10} | {:<35} | {:<6} | {:>3}% | {}.{:>02} | {}",
                     label, text, l, hit_pct, avg / 1000, (avg / 10) % 100, judge);
        }
    }

    println!("\n=== E144-OUT-END ===");
}
