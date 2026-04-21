// E156-法律: オフセット間予測相関行列の解析
//
// 目的: E154 (環状 dyadic K=8) で k=7 (sw/2 対蹠点) の per-offset 一致率が崩壊する。
// それが「他オフセットと予測が独立して逆向き (= 系統的に有害)」なのか
// 「単に各オフセットが独立に同じくらい悪い (= ランダムに有害)」なのか
// を区別するため、8x8 の予測相関行列を計算する。
//
// 入力: 法律コーパスのみ。E154 と同じ 16 クエリ × 8 dyadic オフセット。
//
// 出力 (OR と AND それぞれ):
//   M[i][j] = Σ_q [pred_i(q) == pred_j(q)] / |Q|     一致率行列
//   H[i][j] = Σ_q [hit_i(q) ∧ hit_j(q)] / |Q|        hit 共起行列
//   F[i][j] = Σ_q [¬hit_i(q) ∧ ¬hit_j(q)] / |Q|      失敗共起行列
//
//   k=7 vs others の平均と k=0..6 同士の平均を対比。
//   隣接距離による簡易階層クラスタリング (k=7 が独立クラスタか判定)。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 8;

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] & b[i]; } r
}
#[inline] fn bor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] | b[i]; } r
}

fn build_bitmap(text_chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if text_chars.len() < N { return b; }
    for i in 0..=text_chars.len() - N { set_bit(&mut b, nhm_u16(&text_chars[i..i + N])); }
    b
}

fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n {
        build_bitmap(&chars[start..end])
    } else {
        let mut combined: Vec<char> = Vec::with_capacity(end - start);
        combined.extend_from_slice(&chars[start..n]);
        combined.extend_from_slice(&chars[0..end - n]);
        build_bitmap(&combined)
    }
}

fn hit_wrap(src_pos: usize, start: usize, end: usize, n: usize) -> bool {
    if end <= n { src_pos >= start && src_pos < end }
    else { src_pos >= start || src_pos < end - n }
}

struct OffsetTree {
    seg_starts: Vec<usize>,
    seg_ends:   Vec<usize>,
    or_tree:    Vec<Bitmap>,
    and_tree:   Vec<Bitmap>,
}

fn build_offset_tree_circ(chars: &[char], k: usize, offset: usize) -> OffsetTree {
    let n = chars.len();
    let seg_w = n / k;
    let mut starts = Vec::with_capacity(k);
    let mut ends = Vec::with_capacity(k);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(k);
    for i in 0..k {
        let raw_s = offset + i * seg_w;
        let s = raw_s % n;
        let e_len = if i == k - 1 { n - i * seg_w } else { seg_w };
        let e = s + e_len;
        starts.push(s); ends.push(e);
        segs.push(build_bitmap_wrap(chars, s, e));
    }
    let mut or_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..k { or_tree[k - 1 + i] = segs[i]; and_tree[k - 1 + i] = segs[i]; }
    for i in (0..k - 1).rev() {
        or_tree[i] = bor(&or_tree[2*i+1], &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    OffsetTree { seg_starts: starts, seg_ends: ends, or_tree, and_tree }
}

fn route_greedy(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1; let r = 2 * node + 2;
        let sl = pop_bm(&band(&tree[l], q));
        let sr = pop_bm(&band(&tree[r], q));
        node = if sl >= sr { l } else { r };
    }
    node - (NSEG - 1)
}

fn best_leaf_and(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut best = (0usize, 0u32);
    for i in 0..NSEG {
        let s = pop_bm(&band(&tree[NSEG - 1 + i], q));
        if s > best.1 { best = (i, s); }
    }
    best.0
}

fn extract_queries(chars: &[char], k: usize, k_per_seg: usize, qlen: usize) -> Vec<(usize, usize, String)> {
    let n = chars.len();
    let mut out = Vec::new();
    for i in 0..k {
        let center = (2 * i + 1) * n / (2 * k);
        for j in 0..k_per_seg {
            let off = j * (qlen / k_per_seg + 1);
            let s = center.saturating_sub(qlen / 2).saturating_add(off);
            let s = s.min(n.saturating_sub(qlen));
            let e = (s + qlen).min(n);
            if e > s + N {
                let q: String = chars[s..e].iter().collect();
                let mid = (s + e) / 2;
                out.push((i, mid, q));
            }
        }
    }
    out
}

fn dyadic_offsets(seg_w: usize, k: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(k);
    v.push(0);
    for d in 1..k { v.push(seg_w >> (k - d)); }
    v
}

fn print_matrix(name: &str, m: &[[f64; K_OFFSETS]; K_OFFSETS]) {
    println!("─── {} ───", name);
    print!("       ");
    for j in 0..K_OFFSETS { print!("  k={:<3}", j); }
    println!();
    for i in 0..K_OFFSETS {
        print!("  k={:<2} |", i);
        for j in 0..K_OFFSETS {
            print!(" {:>6.3}", m[i][j]);
        }
        println!();
    }
    println!();
}

// 「k=7 vs others」と「k=0..6 同士」を比較するサマリ
fn summarize_k7(name: &str, m: &[[f64; K_OFFSETS]; K_OFFSETS]) {
    let last = K_OFFSETS - 1;
    let mut k7_vs_others = 0.0;
    for j in 0..last { k7_vs_others += m[last][j]; }
    k7_vs_others /= last as f64;

    let mut others = 0.0;
    let mut cnt = 0.0;
    for i in 0..last {
        for j in (i+1)..last {
            others += m[i][j];
            cnt += 1.0;
        }
    }
    others /= cnt;

    let ratio = if others.abs() > 1e-9 { k7_vs_others / others } else { f64::NAN };
    println!("  {}: k=7 vs others 平均 = {:.3},  k=0..6 同士 平均 = {:.3}  (比 = {:.3})",
        name, k7_vs_others, others, ratio);
}

// 簡易階層クラスタリング: 距離 d[i][j] = 1 - M[i][j] を使い、
// 最短距離法 (single-linkage) で K_OFFSETS 個の点を 1 クラスタに併合していき
// 各併合ステップを表示。k=7 が最後まで合流しないかを確認。
fn hier_cluster(name: &str, m: &[[f64; K_OFFSETS]; K_OFFSETS]) {
    println!("─── 階層クラスタリング (single-linkage, distance = 1 - {}) ───", name);
    let mut clusters: Vec<Vec<usize>> = (0..K_OFFSETS).map(|i| vec![i]).collect();
    let mut dist = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    for i in 0..K_OFFSETS {
        for j in 0..K_OFFSETS {
            dist[i][j] = 1.0 - m[i][j];
        }
    }
    let mut active: Vec<usize> = (0..K_OFFSETS).collect();
    let mut step = 1;
    while active.len() > 1 {
        let mut best = (0usize, 1usize, f64::INFINITY);
        for ai in 0..active.len() {
            for bi in (ai+1)..active.len() {
                let a = active[ai]; let b = active[bi];
                let mut d = f64::INFINITY;
                for &ca in &clusters[a] {
                    for &cb in &clusters[b] {
                        if dist[ca][cb] < d { d = dist[ca][cb]; }
                    }
                }
                if d < best.2 { best = (a, b, d); }
            }
        }
        let (a, b, d) = best;
        let cb = clusters[b].clone();
        clusters[a].extend(cb);
        clusters[b].clear();
        active.retain(|&x| x != b);
        let merged: Vec<String> = clusters[a].iter().map(|x| format!("k{}", x)).collect();
        println!("  step {}: merge ({}) at distance {:.3}", step, merged.join("+"), d);
        step += 1;
    }
    println!();
}

fn main() {
    println!("=== E156-法律-OUT-START オフセット間予測相関行列 ===\n");

    let laws: Vec<&str> = vec!["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let names: Vec<&str> = vec!["憲法", "民法", "商法", "刑法", "民訴", "刑訴"];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (id, name) in laws.iter().zip(names.iter()) {
        let path = format!("/home/runner/workspace/artifacts/bitrag/experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets(seg_w, K_OFFSETS);
    println!("  total = {}, seg_w = {}, K = {} (環状 dyadic)", n, seg_w, K_OFFSETS);
    println!("  dyadic offsets = {:?}\n", offsets);

    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for &off in &offsets {
        otrees.push(build_offset_tree_circ(&chars, NSEG, off));
    }

    let queries = extract_queries(&chars, NSEG, 2, 40);
    let q_count = queries.len();
    println!("─── 評価対象クエリ ({} 件) ───\n", q_count);

    // 予測行列: rows[q][k] = (pred_or, hit_or, pred_and, hit_and)
    let mut rows: Vec<[(usize, bool, usize, bool); K_OFFSETS]> = Vec::with_capacity(q_count);

    for (_g0, src_pos, q) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        let mut row = [(0usize, false, 0usize, false); K_OFFSETS];
        for (k, ot) in otrees.iter().enumerate() {
            let pr_or  = route_greedy(&ot.or_tree, &qbm);
            let pr_and = best_leaf_and(&ot.and_tree, &qbm);
            let hit_or  = hit_wrap(*src_pos, ot.seg_starts[pr_or],  ot.seg_ends[pr_or],  n);
            let hit_and = hit_wrap(*src_pos, ot.seg_starts[pr_and], ot.seg_ends[pr_and], n);
            row[k] = (pr_or, hit_or, pr_and, hit_and);
        }
        rows.push(row);
    }

    // 予測行列の生表示 (確認用)
    println!("─── OR-tree 予測 leaf 行列 (行=クエリ, 列=k, 数字=予測leaf, *=hit) ───");
    print!("  q#  src_pos |");
    for k in 0..K_OFFSETS { print!(" k={:<2}", k); }
    println!();
    for (qi, ((_g0, src_pos, _q), row)) in queries.iter().zip(rows.iter()).enumerate() {
        print!("  {:>2}  {:>7} |", qi, src_pos);
        for k in 0..K_OFFSETS {
            let mark = if row[k].1 {"*"} else {" "};
            print!(" {}{} ", row[k].0, mark);
        }
        println!();
    }
    println!();

    println!("─── AND-tree 予測 leaf 行列 ───");
    print!("  q#  src_pos |");
    for k in 0..K_OFFSETS { print!(" k={:<2}", k); }
    println!();
    for (qi, ((_g0, src_pos, _q), row)) in queries.iter().zip(rows.iter()).enumerate() {
        print!("  {:>2}  {:>7} |", qi, src_pos);
        for k in 0..K_OFFSETS {
            let mark = if row[k].3 {"*"} else {" "};
            print!(" {}{} ", row[k].2, mark);
        }
        println!();
    }
    println!();

    // 行列の計算
    let mut or_m  = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let mut or_h  = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let mut or_f  = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let mut and_m = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let mut and_h = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let mut and_f = [[0.0f64; K_OFFSETS]; K_OFFSETS];
    let qf = q_count as f64;

    for i in 0..K_OFFSETS {
        for j in 0..K_OFFSETS {
            let mut m_or = 0u32; let mut hh_or = 0u32; let mut ff_or = 0u32;
            let mut m_and = 0u32; let mut hh_and = 0u32; let mut ff_and = 0u32;
            for r in &rows {
                if r[i].0 == r[j].0 { m_or += 1; }
                if r[i].1 && r[j].1 { hh_or += 1; }
                if !r[i].1 && !r[j].1 { ff_or += 1; }
                if r[i].2 == r[j].2 { m_and += 1; }
                if r[i].3 && r[j].3 { hh_and += 1; }
                if !r[i].3 && !r[j].3 { ff_and += 1; }
            }
            or_m[i][j]  = m_or  as f64 / qf;
            or_h[i][j]  = hh_or as f64 / qf;
            or_f[i][j]  = ff_or as f64 / qf;
            and_m[i][j] = m_and as f64 / qf;
            and_h[i][j] = hh_and as f64 / qf;
            and_f[i][j] = ff_and as f64 / qf;
        }
    }

    println!("════════ OR-tree 8x8 行列 ════════");
    print_matrix("M  予測一致率", &or_m);
    print_matrix("H  hit 共起率",  &or_h);
    print_matrix("F  miss 共起率", &or_f);

    println!("════════ AND-tree 8x8 行列 ════════");
    print_matrix("M  予測一致率", &and_m);
    print_matrix("H  hit 共起率",  &and_h);
    print_matrix("F  miss 共起率", &and_f);

    println!("════════ k=7 vs others サマリ ════════");
    println!("[OR-tree]");
    summarize_k7("M (予測一致率)",  &or_m);
    summarize_k7("H (hit 共起率)",  &or_h);
    summarize_k7("F (miss 共起率)", &or_f);
    println!("[AND-tree]");
    summarize_k7("M (予測一致率)",  &and_m);
    summarize_k7("H (hit 共起率)",  &and_h);
    summarize_k7("F (miss 共起率)", &and_f);
    println!();

    println!("════════ 階層クラスタリング ════════");
    hier_cluster("OR.M",  &or_m);
    hier_cluster("AND.M", &and_m);

    // 結論ヒント
    println!("─── 解釈ガイド ───");
    println!("  - k=7 vs others (M) の比 ≪ 1  → k=7 は他と非相関に動く (独立的にノイズ)");
    println!("    かつ k=0..6 同士の M が高い → k=7 だけが浮いている (対蹠点ペナルティ)");
    println!("  - k=7 vs others (F) の比 ≫ 1  → k=7 が外すと他も外す (相関的失敗 = ensemble に救えない)");
    println!("  - 階層クラスタリングで k=7 が最後まで単独であれば「独立クラスタ」と判定。");

    println!("\n=== E156-法律-OUT-END ===");
}
