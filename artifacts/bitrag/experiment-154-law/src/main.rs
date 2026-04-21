// E154-法律: dyadic ensemble + soft 集約 4 種
//
// E153 の発見: dyadic は per-offset 精度を上げたが多数決は逆転した。
// 失敗の独立性が高すぎて過半数賛成が得られなかった。
// 対策: 多数決ではなく各オフセットの予測信頼度 (popcount) で加重投票する。
//
// 集約方式 (どれも leaf index を予測 → offset=0 の leaf 範囲で hit 判定):
//   (M0) E153 baseline: per-offset 成功票の多数決 (≥K/2+1 オフセットで hit)
//   (M1) leaf-vote majority: 各 k が argmax_i score(k,i) に投票 → 最頻 leaf 採用
//   (M2) sum-popcount argmax: argmax_i Σ_k score(k,i)
//   (M3) normalized argmax: argmax_i Σ_k score(k,i) / max(root_pop(k), 1)
//   (M4) max-confidence: (k*, i*) = argmax_(k,i) score(k,i) → i*
//
//   score(k, i) = popcount(seg^(k)[i] ∩ q)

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

struct OffsetTree {
    seg_starts: Vec<usize>,
    seg_ends:   Vec<usize>,
    or_tree:    Vec<Bitmap>,
    and_tree:   Vec<Bitmap>,
    leaf_pop:   Vec<u32>,
}

fn build_offset_tree(chars: &[char], k: usize, offset: usize) -> OffsetTree {
    let n = chars.len();
    let body_len = n - offset;
    let mut starts = Vec::with_capacity(k);
    let mut ends = Vec::with_capacity(k);
    let mut segs: Vec<Bitmap> = Vec::with_capacity(k);
    for i in 0..k {
        let s = offset + i * body_len / k;
        let e = offset + (i + 1) * body_len / k;
        starts.push(s); ends.push(e);
        segs.push(build_bitmap(&chars[s..e]));
    }
    let leaf_pop: Vec<u32> = segs.iter().map(pop_bm).collect();
    let mut or_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    let mut and_tree: Vec<Bitmap> = vec![[0u64; WORDS]; TREE_NODES];
    for i in 0..k { or_tree[k - 1 + i] = segs[i]; and_tree[k - 1 + i] = segs[i]; }
    for i in (0..k - 1).rev() {
        or_tree[i] = bor(&or_tree[2*i+1], &or_tree[2*i+2]);
        and_tree[i] = band(&and_tree[2*i+1], &and_tree[2*i+2]);
    }
    OffsetTree { seg_starts: starts, seg_ends: ends, or_tree, and_tree, leaf_pop }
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

fn main() {
    println!("=== E154-法律-OUT-START dyadic ensemble + soft 集約 ===\n");

    let laws: Vec<&str> = vec!["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let names: Vec<&str> = vec!["憲法", "民法", "商法", "刑法", "民訴", "刑訴"];
    let mut corpus = String::new();
    println!("─── 入力 ───");
    for (id, name) in laws.iter().zip(names.iter()) {
        let path = format!("../experiment-135/data/{}.txt", id);
        let t = fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {}", path));
        println!("  {:<6} chars={}", name, t.chars().count());
        corpus.push_str(&t); corpus.push('\n');
    }
    let chars: Vec<char> = corpus.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets(seg_w, K_OFFSETS);
    println!("  total = {}, seg_w = {}, K = {}", n, seg_w, K_OFFSETS);
    println!("  dyadic offsets = {:?}\n", offsets);

    let mut otrees: Vec<OffsetTree> = Vec::with_capacity(K_OFFSETS);
    for &off in &offsets { otrees.push(build_offset_tree(&chars, NSEG, off)); }

    let queries = extract_queries(&chars, NSEG, 2, 40);
    let total = queries.len() as u32;
    let majority = K_OFFSETS / 2 + 1;

    // 集約方式の集計
    let mut hit_m0 = 0u32; // E153 baseline (per-offset success majority)
    let mut hit_m1 = 0u32; // leaf-vote majority
    let mut hit_m2 = 0u32; // sum
    let mut hit_m3 = 0u32; // normalized
    let mut hit_m4 = 0u32; // max-confidence
    // OR-tree 経路集約
    let mut hit_or_m0 = 0u32; // OR per-offset success majority
    let mut hit_or_m1 = 0u32; // OR leaf-vote majority

    let mut detail_lines: Vec<String> = Vec::new();
    let mut deep_dive_targets: Vec<usize> = vec![470988, 642277];

    println!("─── per-クエリ評価 (各方式の予測 leaf と hit) ───");
    println!("  src_pos  | M0_AND M0_OR M1_AND M1_OR M2_sum M3_nrm M4_max");
    println!("  {}", "─".repeat(72));

    for (_gold0, src_pos, q) in &queries {
        let qbm = build_bitmap(&q.chars().collect::<Vec<_>>());

        // per-offset, per-leaf scores
        let mut score: Vec<Vec<u32>> = vec![vec![0; NSEG]; K_OFFSETS];
        let mut root_pop_q: Vec<u32> = vec![0; K_OFFSETS];
        let mut pred_or_per_off: Vec<usize> = vec![0; K_OFFSETS];
        let mut pred_and_per_off: Vec<usize> = vec![0; K_OFFSETS];
        let mut succ_or_per_off: Vec<bool> = vec![false; K_OFFSETS];
        let mut succ_and_per_off: Vec<bool> = vec![false; K_OFFSETS];

        for k in 0..K_OFFSETS {
            let ot = &otrees[k];
            // leaf scores
            for i in 0..NSEG {
                score[k][i] = pop_bm(&band(&ot.and_tree[NSEG - 1 + i], &qbm));
            }
            root_pop_q[k] = pop_bm(&band(&ot.or_tree[0], &qbm));
            // OR route
            let mut node = 0;
            while 2 * node + 1 < TREE_NODES {
                let l = 2 * node + 1; let r = 2 * node + 2;
                let sl = pop_bm(&band(&ot.or_tree[l], &qbm));
                let sr = pop_bm(&band(&ot.or_tree[r], &qbm));
                node = if sl >= sr { l } else { r };
            }
            pred_or_per_off[k] = node - (NSEG - 1);
            // AND best leaf
            let mut best = (0usize, 0u32);
            for i in 0..NSEG { if score[k][i] > best.1 { best = (i, score[k][i]); } }
            pred_and_per_off[k] = best.0;
            // 成功判定
            succ_or_per_off[k]  = *src_pos >= ot.seg_starts[pred_or_per_off[k]]  && *src_pos < ot.seg_ends[pred_or_per_off[k]];
            succ_and_per_off[k] = *src_pos >= ot.seg_starts[pred_and_per_off[k]] && *src_pos < ot.seg_ends[pred_and_per_off[k]];
        }

        // (M0) E153 baseline: per-offset 成功多数決
        let or_succ_count  = succ_or_per_off.iter().filter(|&&b| b).count();
        let and_succ_count = succ_and_per_off.iter().filter(|&&b| b).count();
        let m0_or  = or_succ_count  >= majority;
        let m0_and = and_succ_count >= majority;

        // (M1) leaf-vote majority: 各 k が予測 leaf に投票 → 最頻 leaf を採用 → offset=0 範囲で hit
        let mut votes_or  = vec![0u32; NSEG];
        let mut votes_and = vec![0u32; NSEG];
        for k in 0..K_OFFSETS {
            votes_or[pred_or_per_off[k]]   += 1;
            votes_and[pred_and_per_off[k]] += 1;
        }
        let m1_or_leaf  = (0..NSEG).max_by_key(|&i| votes_or[i]).unwrap();
        let m1_and_leaf = (0..NSEG).max_by_key(|&i| votes_and[i]).unwrap();
        let m1_or  = *src_pos >= otrees[0].seg_starts[m1_or_leaf]  && *src_pos < otrees[0].seg_ends[m1_or_leaf];
        let m1_and = *src_pos >= otrees[0].seg_starts[m1_and_leaf] && *src_pos < otrees[0].seg_ends[m1_and_leaf];

        // (M2) sum-popcount: argmax_i Σ_k score(k,i)
        let mut sum_score = vec![0u64; NSEG];
        for i in 0..NSEG { for k in 0..K_OFFSETS { sum_score[i] += score[k][i] as u64; } }
        let m2_leaf = (0..NSEG).max_by_key(|&i| sum_score[i]).unwrap();
        let m2 = *src_pos >= otrees[0].seg_starts[m2_leaf] && *src_pos < otrees[0].seg_ends[m2_leaf];

        // (M3) normalized: argmax_i Σ_k score(k,i) / max(root_pop_q(k), 1)
        let mut nrm_score = vec![0.0_f64; NSEG];
        for i in 0..NSEG {
            for k in 0..K_OFFSETS {
                let denom = root_pop_q[k].max(1) as f64;
                nrm_score[i] += score[k][i] as f64 / denom;
            }
        }
        let m3_leaf = (0..NSEG).max_by(|&a, &b| nrm_score[a].partial_cmp(&nrm_score[b]).unwrap()).unwrap();
        let m3 = *src_pos >= otrees[0].seg_starts[m3_leaf] && *src_pos < otrees[0].seg_ends[m3_leaf];

        // (M4) max-confidence: (k*, i*) = argmax_(k,i) score(k,i)
        let mut best_kc = (0usize, 0usize, 0u32);
        for k in 0..K_OFFSETS { for i in 0..NSEG {
            if score[k][i] > best_kc.2 { best_kc = (k, i, score[k][i]); }
        }}
        let m4_leaf = best_kc.1;
        let m4 = *src_pos >= otrees[0].seg_starts[m4_leaf] && *src_pos < otrees[0].seg_ends[m4_leaf];

        if m0_and { hit_m0 += 1; }
        if m0_or  { hit_or_m0 += 1; }
        if m1_and { hit_m1 += 1; }
        if m1_or  { hit_or_m1 += 1; }
        if m2 { hit_m2 += 1; }
        if m3 { hit_m3 += 1; }
        if m4 { hit_m4 += 1; }

        let mark = |b: bool| if b { "✓" } else { "✗" };
        let line = format!(
            "  {:>7}  |   {}      {}     {}      {}     {}      {}      {}    [leaves: M1AND={} M1OR={} M2={} M3={} M4={}]",
            src_pos,
            mark(m0_and), mark(m0_or), mark(m1_and), mark(m1_or),
            mark(m2), mark(m3), mark(m4),
            m1_and_leaf, m1_or_leaf, m2_leaf, m3_leaf, m4_leaf
        );
        println!("{}", line);
        detail_lines.push(line);

        // deep dive
        if deep_dive_targets.contains(src_pos) {
            println!("    ┌── deep dive: src_pos={} の per-offset × per-leaf score 行列 ──", src_pos);
            print!("    │ k\\i ");
            for i in 0..NSEG { print!(" leaf{}", i); }
            println!("  | OR_pred AND_pred succ_OR succ_AND");
            for k in 0..K_OFFSETS {
                print!("    │  {}  ", k);
                for i in 0..NSEG { print!("  {:>4}", score[k][i]); }
                println!("  | t{}      t{}      {}      {}",
                    pred_or_per_off[k] + 1, pred_and_per_off[k] + 1,
                    if succ_or_per_off[k] {"✓"} else {"✗"},
                    if succ_and_per_off[k] {"✓"} else {"✗"});
            }
            print!("    │ Σ   ");
            for i in 0..NSEG { print!("  {:>4}", sum_score[i]); }
            println!("  | sum-row");
            print!("    │ nrm ");
            for i in 0..NSEG { print!(" {:>5.2}", nrm_score[i]); }
            println!("  | normalized-row");
            print!("    │ root_pop_q = ");
            for k in 0..K_OFFSETS { print!("{} ", root_pop_q[k]); }
            println!();
            print!("    │ leaf_pop^(0) = ");
            for i in 0..NSEG { print!("{} ", otrees[0].leaf_pop[i]); }
            println!();
            println!("    └────────────────────────────────────────────────────");
            // remove from list
            deep_dive_targets.retain(|&p| p != *src_pos);
        }
    }
    println!();

    // サマリ
    println!("─── 集約方式別 一致率 ({} クエリ) ───", total);
    let pct = |n: u32| 100.0 * n as f64 / total as f64;
    println!("  方式                              | hit/total | %");
    println!("  ─────────────────────────────────────────────────────");
    println!("  M0  per-offset 多数決 (E153 OR ) | {:>4}/{:<4} | {:.1}%", hit_or_m0, total, pct(hit_or_m0));
    println!("  M0  per-offset 多数決 (E153 AND) | {:>4}/{:<4} | {:.1}%", hit_m0, total, pct(hit_m0));
    println!("  M1  leaf-vote majority (OR )     | {:>4}/{:<4} | {:.1}%", hit_or_m1, total, pct(hit_or_m1));
    println!("  M1  leaf-vote majority (AND)     | {:>4}/{:<4} | {:.1}%", hit_m1, total, pct(hit_m1));
    println!("  M2  sum-popcount argmax          | {:>4}/{:<4} | {:.1}%", hit_m2, total, pct(hit_m2));
    println!("  M3  normalized argmax            | {:>4}/{:<4} | {:.1}%", hit_m3, total, pct(hit_m3));
    println!("  M4  max-confidence pick          | {:>4}/{:<4} | {:.1}%", hit_m4, total, pct(hit_m4));

    println!("\n─── 比較リファレンス ───");
    println!("  E152 線形 多数決 AND : 16/16 = 100.0%  (基準)");
    println!("  E153 dyadic 多数決 AND: 15/16 = 93.8%   (悪化)");
    println!("  E153 dyadic per-off 平均 AND: 96.9%");

    println!("\n=== E154-法律-OUT-END ===");
}
