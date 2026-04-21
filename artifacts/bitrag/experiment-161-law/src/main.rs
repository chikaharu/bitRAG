// E161-法律: 全論理演算子ルーティング比較
//
// 10 種のルーティング戦略を NSEG=8, K=7 (対蹠除外 dyadic) で評価。
//
// flat scan (全 leaf 網羅):
//   AND      argmax popcount(Q & S)
//   OR       argmin popcount(Q | S)
//   XOR      argmin popcount(Q ^ S)   [Hamming 距離最小]
//   XNOR     argmax popcount(~(Q^S))  [= XOR と同一routing]
//   NOR      argmax popcount(~(Q|S))  [= OR と同一routing]
//   NAND     argmin popcount(~(Q&S))  [= AND と同一routing]
//   NOT_AND  argmax popcount(~Q & S)  [差集合 S\Q]
//   NOT_Q    argmin popcount(Q & ~S)  [差集合 Q\S = AND と同一routing]
//
// tree (greedy descent):
//   AND_tree  OR-treeノードで popcount(node & Q) max を辿る (E155 OR-tree 相当)
//   OR_tree   OR-treeノードで同様 (E155 実装と同じ)
//
// 等価グループ予測:
//   [AND ≡ NAND ≡ NOT_Q]  [OR ≡ NOR]  [XOR ≡ XNOR]  [NOT_AND 独立]

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TREE_NODES: usize = 2 * NSEG - 1;
const K_OFFSETS: usize = 7;
const TOTAL_BITS: u32 = (WORDS * 64) as u32;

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
#[inline] fn bxor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] ^ b[i]; } r
}
#[inline] fn bnot(a: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = !a[i]; } r
}

// 8 flat scan スコア関数
#[inline] fn score_and    (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(q, s)) }
#[inline] fn score_or     (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&bor(q, s)) }
#[inline] fn score_xor    (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&bxor(q, s)) }
#[inline] fn score_xnor   (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_xor(q, s) }
#[inline] fn score_nor    (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_or(q, s) }
#[inline] fn score_nand   (q: &Bitmap, s: &Bitmap) -> u32 { TOTAL_BITS - score_and(q, s) }
#[inline] fn score_not_and(q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(&bnot(q), s)) }
#[inline] fn score_not_q  (q: &Bitmap, s: &Bitmap) -> u32 { pop_bm(&band(q, &bnot(s))) }

fn argmax_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate()
        .map(|(i, s)| (i, f(q, s)))
        .max_by_key(|&(_, sc)| sc).map(|(i, _)| i).unwrap_or(0)
}
fn argmin_score<F: Fn(&Bitmap, &Bitmap) -> u32>(segs: &[Bitmap], q: &Bitmap, f: F) -> usize {
    segs.iter().enumerate()
        .map(|(i, s)| (i, f(q, s)))
        .min_by_key(|&(_, sc)| sc).map(|(i, _)| i).unwrap_or(0)
}

// AND/OR tree greedy descent (E155 互換)
fn route_greedy_or(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1; let r = 2 * node + 2;
        node = if pop_bm(&band(&tree[l], q)) >= pop_bm(&band(&tree[r], q)) { l } else { r };
    }
    node - (NSEG - 1)
}
fn route_greedy_and(tree: &[Bitmap], q: &Bitmap) -> usize {
    let mut node = 0;
    while 2 * node + 1 < TREE_NODES {
        let l = 2 * node + 1; let r = 2 * node + 2;
        node = if pop_bm(&band(&tree[l], q)) >= pop_bm(&band(&tree[r], q)) { l } else { r };
    }
    node - (NSEG - 1)
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n { return build_bitmap(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn hit_wrap(src_pos: usize, start: usize, end: usize, n: usize) -> bool {
    if end <= n { src_pos >= start && src_pos < end }
    else { src_pos >= start || src_pos < end - n }
}

struct SegTrees {
    segs:     Vec<Bitmap>,
    starts:   Vec<usize>,
    ends:     Vec<usize>,
    or_tree:  Vec<Bitmap>,
    and_tree: Vec<Bitmap>,
}

fn build_segtrees(chars: &[char], offset: usize) -> SegTrees {
    let n = chars.len();
    let seg_w = n / NSEG;
    let mut starts = Vec::with_capacity(NSEG);
    let mut ends   = Vec::with_capacity(NSEG);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(NSEG);
    for i in 0..NSEG {
        let s = (offset + i * seg_w) % n;
        let elen = if i == NSEG - 1 { n - i * seg_w } else { seg_w };
        let e = s + elen;
        starts.push(s); ends.push(e);
        segs.push(build_bitmap_wrap(chars, s, e));
    }
    let mut or_tree:  Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..NSEG { or_tree[NSEG-1+i] = segs[i]; and_tree[NSEG-1+i] = segs[i]; }
    for i in (0..NSEG-1).rev() {
        or_tree[i]  = bor(&or_tree[2*i+1],  &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    SegTrees { segs, starts, ends, or_tree, and_tree }
}

// 演算子名と routing 方向 (最大化 or 最小化)
const OPS: &[(&str, bool)] = &[
    ("AND",      true ),  // 0 argmax
    ("OR",       false),  // 1 argmin
    ("XOR",      false),  // 2 argmin
    ("XNOR",     true ),  // 3 argmax  [≡XOR]
    ("NOR",      true ),  // 4 argmax  [≡OR]
    ("NAND",     true ),  // 5 argmax  [≡AND]
    ("NOT_AND",  true ),  // 6 argmax  [S\Q, 独立]
    ("NOT_Q",    false),  // 7 argmin  [Q\S, ≡AND]
    ("OR_tree",  true ),  // 8 tree
    ("AND_tree", true ),  // 9 tree
];
const N_OPS: usize = 10;

fn route(op_idx: usize, st: &SegTrees, q: &Bitmap) -> usize {
    match op_idx {
        0 => argmax_score(&st.segs, q, score_and),
        1 => argmin_score(&st.segs, q, score_or),
        2 => argmin_score(&st.segs, q, score_xor),
        3 => argmax_score(&st.segs, q, score_xnor),
        4 => argmax_score(&st.segs, q, score_nor),
        5 => argmax_score(&st.segs, q, score_nand),
        6 => argmax_score(&st.segs, q, score_not_and),
        7 => argmin_score(&st.segs, q, score_not_q),
        8 => route_greedy_or(&st.or_tree, q),
        9 => route_greedy_and(&st.and_tree, q),
        _ => unreachable!(),
    }
}

fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w >> 7, seg_w >> 6, seg_w >> 5, seg_w >> 4, seg_w >> 3, seg_w >> 2]
}

fn main() {
    println!("=== E161-法律-OUT-START 全演算子ルーティング比較 ===\n");

    let corpus_dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let laws: Vec<(&str, &str)> = vec![
        ("憲法", "kenpo"), ("民法", "minpo"), ("商法", "shoho"),
        ("刑法", "keiho"), ("民訴", "minso"), ("刑訴", "keiso"),
    ];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (name, id) in &laws {
        let t = fs::read_to_string(format!("{}/{}.txt", corpus_dir, id))
            .unwrap_or_else(|e| panic!("{}", e));
        println!("  {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("  total={} seg_w={} K={} NSEG={}", n, seg_w, K_OFFSETS, NSEG);
    println!("  offsets={:?}\n", offsets);

    // ── 演算子定義表 ──
    println!("─── 演算子定義 ───");
    println!("  {:>8} │ {:<28} │ {:>4} │ {}", "演算子", "スコア式", "方向", "理論的等価");
    println!("  {:─<8}─┼─{:─<28}─┼─{:─<4}─┼─{:─<20}", "", "", "", "");
    let defs: &[(&str, &str, &str, &str)] = &[
        ("AND",     "popcount(Q & S)",      "max", "─"),
        ("OR",      "popcount(Q | S)",      "min", "─"),
        ("XOR",     "popcount(Q ^ S)",      "min", "Hamming 距離最小"),
        ("XNOR",    "popcount(~(Q^S))",     "max", "≡ XOR (補数)"),
        ("NOR",     "popcount(~(Q|S))",     "max", "≡ OR  (補数)"),
        ("NAND",    "popcount(~(Q&S))",     "min", "≡ AND (補数)"),
        ("NOT_AND", "popcount(~Q & S)",     "max", "差集合 S\\Q [独立]"),
        ("NOT_Q",   "popcount(Q & ~S)",     "min", "≡ AND (Q\\S→argmin = AND argmax)"),
        ("OR_tree", "tree greedy (OR node)","max", "E155 OR_tree 互換"),
        ("AND_tree","tree greedy (AND node)","max","E155 AND_tree 互換"),
    ];
    for (name, formula, dir, equiv) in defs {
        println!("  {:>8} │ {:<28} │ {:<4} │ {}", name, formula, dir, equiv);
    }
    println!();

    // ── 全オフセット × 全クエリ評価 ──
    let n_queries_per_seg = 2usize;
    let mut queries: Vec<(usize, usize, String)> = Vec::new();
    for i in 0..NSEG {
        for j in 0..n_queries_per_seg {
            let center = (2 * i + 1) * n / (2 * NSEG);
            let off = j * 31;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s + 40).min(n);
            if e > s + N {
                queries.push((i, (s + e) / 2, chars[s..e].iter().collect()));
            }
        }
    }
    let total = queries.len() as u32;
    println!("─── クエリ ({} 件) ───", total);
    for (seg0, src_pos, q) in &queries {
        let p: String = q.chars().take(28).collect::<String>().replace('\n', " ");
        println!("  src={:>7} (k=0: t{}) 「{}」", src_pos, seg0 + 1, p);
    }
    println!();

    // per-op per-offset 集計
    let mut hits = vec![[0u32; K_OFFSETS]; N_OPS]; // hits[op][k]
    let mut maj  = vec![0u32; N_OPS];

    // per-query × per-op 多数決ヒット数
    let mut per_q_op_hits: Vec<Vec<u32>> = vec![vec![0u32; N_OPS]; queries.len()];

    let all_trees: Vec<SegTrees> = offsets.iter()
        .map(|&off| build_segtrees(&chars, off))
        .collect();

    for (qi, (_seg0, src_pos, q)) in queries.iter().enumerate() {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        for (k, st) in all_trees.iter().enumerate() {
            for op in 0..N_OPS {
                let pred = route(op, st, &qbm);
                if hit_wrap(*src_pos, st.starts[pred], st.ends[pred], n) {
                    hits[op][k] += 1;
                    per_q_op_hits[qi][op] += 1;
                }
            }
        }
    }
    let majority = K_OFFSETS / 2 + 1;
    for qi in 0..queries.len() {
        for op in 0..N_OPS {
            if per_q_op_hits[qi][op] as usize >= majority { maj[op] += 1; }
        }
    }

    // ── per-query ヒット表 ──
    println!("─── per-query 多数決ヒット (各セルは K オフセット中の成功数) ───");
    print!("  {:>7} │", "src_pos");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!(" │ 多数決");
    println!("  {:─<7}─┼─{}", "", "─".repeat(N_OPS * 8 + 8));
    for (qi, (_seg0, src_pos, _q)) in queries.iter().enumerate() {
        print!("  {:>7} │", src_pos);
        let mut maj_row = String::new();
        for op in 0..N_OPS {
            let h = per_q_op_hits[qi][op];
            print!(" {:>7}", h);
            maj_row.push(if h as usize >= majority {'✓'} else {'✗'});
        }
        println!(" │ {}", maj_row);
    }
    println!();

    // ── per-offset × per-op 一致率 ──
    println!("─── per-offset 一致率 ({} クエリ) ───", total);
    print!("  k │ offset  │");
    for (name, _) in OPS { print!(" {:>7}", name); }
    println!();
    let off_labels = ["   0", "sw/128", " sw/64", " sw/32", " sw/16", "  sw/8", "  sw/4"];
    for k in 0..K_OFFSETS {
        print!("  {} │ {:>7} │", k, off_labels[k]);
        for op in 0..N_OPS {
            print!(" {:>5.1}%", 100.0 * hits[op][k] as f64 / total as f64);
        }
        println!();
    }
    print!("  avg      │");
    for op in 0..N_OPS {
        let avg = hits[op].iter().sum::<u32>() as f64 / (K_OFFSETS as f64 * total as f64) * 100.0;
        print!(" {:>5.1}%", avg);
    }
    println!("\n");

    // ── 多数決 一致率サマリー ──
    println!("─── 多数決 (≧{}/{}) 一致率 ───", majority, K_OFFSETS);
    print!("  {:>9} │", "演算子");
    println!("  一致率  │ 等価グループ");
    println!("  {:─<9}─┼─{:─<8}─┼─{:─<30}", "", "", "");
    let groups = [
        "GROUP_A", "GROUP_B", "GROUP_C", "GROUP_C", "GROUP_B", "GROUP_A",
        "UNIQUE",  "GROUP_A", "TREE",    "TREE",
    ];
    for op in 0..N_OPS {
        let pct = 100.0 * maj[op] as f64 / total as f64;
        println!("  {:>9} │ {:>3}/{:<3}={:>5.1}% │ {}",
            OPS[op].0, maj[op], total, pct, groups[op]);
    }
    println!();

    // ── 等価グループ検証 ──
    println!("─── 等価グループ検証 ───");
    println!("  理論予測: AND≡NAND≡NOT_Q, OR≡NOR, XOR≡XNOR");
    let check = |a: usize, b: usize, tag: &str| {
        let same = (0..queries.len()).all(|qi|
            (0..K_OFFSETS).all(|k| {
                let qbm = build_bitmap(&queries[qi].2.chars().collect::<Vec<_>>());
                route(a, &all_trees[k], &qbm) == route(b, &all_trees[k], &qbm)
            })
        );
        println!("  {} ≡ {} : {}", OPS[a].0, OPS[b].0, if same { "完全一致 ✓" } else { "相違あり ✗" });
        let _ = tag;
    };
    check(0, 5, "AND≡NAND");   // AND ≡ NAND
    check(0, 7, "AND≡NOT_Q");  // AND ≡ NOT_Q
    check(1, 4, "OR≡NOR");     // OR ≡ NOR
    check(2, 3, "XOR≡XNOR");   // XOR ≡ XNOR
    check(0, 9, "AND≡AND_tree"); // AND_flat ≡ AND_tree?
    check(8, 9, "OR_tree≡AND_tree"); // 両 tree は同一?

    // ── スコア分布サマリー (k=0, 最初のクエリ) ──
    println!("\n─── スコア分布: leaf ごとのスコア (k=0, src={}) ───",
        queries[0].1);
    let qbm = build_bitmap(&queries[0].2.chars().collect::<Vec<_>>());
    let st0 = &all_trees[0];
    println!("  leaf │ AND   OR   XOR  XNOR  NOR  NAND NOT_AND NOT_Q");
    for i in 0..NSEG {
        let s = &st0.segs[i];
        println!("   {:>2}  │{:>5}{:>5}{:>5} {:>5}{:>5} {:>5}  {:>5}  {:>5}",
            i,
            score_and(&qbm, s),    score_or(&qbm, s),
            score_xor(&qbm, s),   score_xnor(&qbm, s),
            score_nor(&qbm, s),   score_nand(&qbm, s),
            score_not_and(&qbm, s), score_not_q(&qbm, s));
    }

    // ── 失敗クエリ解剖 ──
    println!("\n─── 失敗クエリ解剖 (AND で失敗 OR で失敗 etc.) ───");
    println!("  src_pos  │ 演算子別 routing 先 (leaf 番号)");
    println!("  {:─<7}──┼─{}", "", "─".repeat(80));
    for (qi, (seg0, src_pos, q)) in queries.iter().enumerate() {
        let all_ok = (0..N_OPS).all(|op| per_q_op_hits[qi][op] as usize >= majority);
        if all_ok { continue; }
        print!("  {:>7}  │ 正解=t{} │", src_pos, seg0 + 1);
        for op in 0..N_OPS {
            let h = per_q_op_hits[qi][op];
            print!(" {}:{}", OPS[op].0, if h as usize >= majority { "✓" } else { "✗" });
        }
        println!();
        // k=0 での各演算子の routing 先
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());
        print!("  {:>7}  │ k=0 leaf │", "");
        for op in 0..N_OPS {
            let pred = route(op, &all_trees[0], &qbm);
            print!(" {:>7}", format!("t{}", pred + 1));
        }
        println!();
    }

    // ── 最終サマリー ──
    println!("\n─── 最終サマリー ───");
    println!("  コーパス: 法律 6法 total={}", n);
    println!("  NSEG={} seg_w={} K={}", NSEG, seg_w, K_OFFSETS);
    println!();
    println!("  {:>9} │ 多数決一致率", "演算子");
    for op in 0..N_OPS {
        let pct = 100.0 * maj[op] as f64 / total as f64;
        let bar: String = "█".repeat((pct / 5.0) as usize);
        println!("  {:>9} │ {:>5.1}% {}", OPS[op].0, pct, bar);
    }

    println!("\n=== E161-法律-OUT-END ===");
}
