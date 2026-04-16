use std::collections::{HashMap, HashSet};
use std::fs;
use image::{ImageBuffer, Rgb};

// ============================================================
// Constants
// ============================================================
const SEEDS_4: [u64; 4] = [
    0x517cc1b727220a95,
    0x6c62272e07bb0142,
    0xdeadbeef_cafe1234,
    0xa5a5a5a5_f0f0f0f0,
];
const SEEDS_1: [u64; 1] = [0x517cc1b727220a95];

const BITS: usize = 4096;
const BUCKET_BITS_4: usize = BITS / 4; // 1024
const BUCKET_BITS_1: usize = BITS / 1; // 4096

type BitVec4096 = [u64; 64];

// ============================================================
// Hash function
// ============================================================
fn nibble_hash_single(s: &str, seed: u64, bucket_bits: usize) -> usize {
    let mut h: u64 = seed;
    for byte in s.bytes() {
        h ^= byte as u64;
        h = h.wrapping_mul(0x517cc1b727220a95);
        h = h.rotate_left(17);
        h ^= h >> 32;
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^= h >> 33;
    (h as usize) % bucket_bits
}

// ============================================================
// Encode n-gram into bitvec
// ============================================================
fn encode_ngram_multi(ngram: &str, bitvec: &mut BitVec4096, seeds: &[u64], bucket_bits: usize) {
    for (seed_idx, &seed) in seeds.iter().enumerate() {
        let bit_pos = seed_idx * bucket_bits + nibble_hash_single(ngram, seed, bucket_bits);
        let word_idx = bit_pos / 64;
        let bit_idx = bit_pos % 64;
        bitvec[word_idx] |= 1u64 << bit_idx;
    }
}

fn collect_ngrams(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut ngrams = Vec::new();
    for n in 2..=4usize {
        if chars.len() < n {
            continue;
        }
        for i in 0..=(chars.len() - n) {
            ngrams.push(chars[i..i + n].iter().collect::<String>());
        }
    }
    ngrams
}

fn encode_document(text: &str, seeds: &[u64], bucket_bits: usize) -> BitVec4096 {
    let mut bitvec: BitVec4096 = [0u64; 64];
    for ngram in collect_ngrams(text) {
        encode_ngram_multi(&ngram, &mut bitvec, seeds, bucket_bits);
    }
    bitvec
}

// ============================================================
// Jaccard similarity (bitvec)
// ============================================================
fn jaccard_4096(a: &BitVec4096, b: &BitVec4096) -> f64 {
    let mut inter: u32 = 0;
    let mut union_: u32 = 0;
    for i in 0..64 {
        inter += (a[i] & b[i]).count_ones();
        union_ += (a[i] | b[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f64 / union_ as f64 }
}

// ============================================================
// Exact Jaccard on n-gram sets (ground truth)
// ============================================================
fn exact_jaccard(ngrams_a: &HashSet<String>, ngrams_b: &HashSet<String>) -> f64 {
    let inter = ngrams_a.intersection(ngrams_b).count();
    let union_ = ngrams_a.union(ngrams_b).count();
    if union_ == 0 { 0.0 } else { inter as f64 / union_ as f64 }
}

// ============================================================
// Collision rate measurement
// ============================================================
fn measure_collision_rate(all_ngrams: &[String], seeds: &[u64], bucket_bits: usize) -> f64 {
    let mut bit_to_ngrams: HashMap<usize, HashSet<String>> = HashMap::new();
    for ngram in all_ngrams {
        for (seed_idx, &seed) in seeds.iter().enumerate() {
            let bit_pos = seed_idx * bucket_bits + nibble_hash_single(ngram, seed, bucket_bits);
            bit_to_ngrams.entry(bit_pos).or_default().insert(ngram.clone());
        }
    }
    let total_active = bit_to_ngrams.len();
    if total_active == 0 {
        return 0.0;
    }
    let collisions = bit_to_ngrams.values().filter(|set| set.len() >= 2).count();
    collisions as f64 / total_active as f64
}

// ============================================================
// Spearman rank correlation
// ============================================================
fn spearman_correlation(x: &[f64], y: &[f64]) -> f64 {
    assert_eq!(x.len(), y.len());
    let n = x.len();
    if n == 0 { return 0.0; }
    let rank_x = compute_ranks(x);
    let rank_y = compute_ranks(y);
    let mean_rx = rank_x.iter().sum::<f64>() / n as f64;
    let mean_ry = rank_y.iter().sum::<f64>() / n as f64;
    let cov: f64 = rank_x.iter().zip(rank_y.iter())
        .map(|(rx, ry)| (rx - mean_rx) * (ry - mean_ry)).sum();
    let std_x: f64 = rank_x.iter().map(|rx| (rx - mean_rx).powi(2)).sum::<f64>().sqrt();
    let std_y: f64 = rank_y.iter().map(|ry| (ry - mean_ry).powi(2)).sum::<f64>().sqrt();
    if std_x < 1e-12 || std_y < 1e-12 { 0.0 } else { cov / (std_x * std_y) }
}

fn compute_ranks(vals: &[f64]) -> Vec<f64> {
    let n = vals.len();
    let mut indexed: Vec<(usize, f64)> = vals.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let mut ranks = vec![0.0f64; n];
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && (indexed[j].1 - indexed[i].1).abs() < 1e-12 { j += 1; }
        let avg_rank = (i + j - 1) as f64 / 2.0 + 1.0;
        for k in i..j { ranks[indexed[k].0] = avg_rank; }
        i = j;
    }
    ranks
}

// ============================================================
// Precision@10
// ============================================================
fn precision_at_k(
    query_idx: usize,
    scores_approx: &[f64],
    scores_gt: &[f64],
    k: usize,
) -> f64 {
    let n = scores_approx.len();
    let mut gt_ranked: Vec<usize> = (0..n).filter(|&i| i != query_idx).collect();
    gt_ranked.sort_by(|&a, &b| scores_gt[b].partial_cmp(&scores_gt[a]).unwrap());
    let gt_top_k: HashSet<usize> = gt_ranked.iter().take(k).copied().collect();
    let mut approx_ranked: Vec<usize> = (0..n).filter(|&i| i != query_idx).collect();
    approx_ranked.sort_by(|&a, &b| scores_approx[b].partial_cmp(&scores_approx[a]).unwrap());
    let approx_top_k: HashSet<usize> = approx_ranked.iter().take(k).copied().collect();
    let hits = gt_top_k.intersection(&approx_top_k).count();
    hits as f64 / k as f64
}

// ============================================================
// PNG drawing utilities (pure Rust, no system fonts needed)
// ============================================================

type Canvas = ImageBuffer<Rgb<u8>, Vec<u8>>;

fn fill_rect(img: &mut Canvas, x0: u32, y0: u32, x1: u32, y1: u32, color: [u8; 3]) {
    for y in y0..y1.min(img.height()) {
        for x in x0..x1.min(img.width()) {
            img.put_pixel(x, y, Rgb(color));
        }
    }
}

fn draw_line(img: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, color: [u8; 3]) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx: i32 = if x0 < x1 { 1 } else { -1 };
    let sy: i32 = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;
    let mut cx = x0;
    let mut cy = y0;
    loop {
        if cx >= 0 && cy >= 0 && (cx as u32) < img.width() && (cy as u32) < img.height() {
            img.put_pixel(cx as u32, cy as u32, Rgb(color));
        }
        if cx == x1 && cy == y1 { break; }
        let e2 = 2 * err;
        if e2 > -dy { err -= dy; cx += sx; }
        if e2 < dx { err += dx; cy += sy; }
    }
}

fn draw_dot(img: &mut Canvas, x: i32, y: i32, r: i32, color: [u8; 3]) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                let px = x + dx;
                let py = y + dy;
                if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                    img.put_pixel(px as u32, py as u32, Rgb(color));
                }
            }
        }
    }
}

// ============================================================
// Plot: 2-panel PNG (bar chart + Spearman scatter)
// ============================================================
fn plot_result(
    cr_s1: f64,
    cr_s4: f64,
    spearman_s1: f64,
    spearman_s4: f64,
    gt_scores: &[f64],
    s1_scores: &[f64],
    s4_scores: &[f64],
    output_path: &str,
) {
    let panel_w = 600u32;
    let panel_h = 500u32;
    let total_w = panel_w * 2;
    let total_h = panel_h;
    let mut img: Canvas = ImageBuffer::from_pixel(total_w, total_h, Rgb([255u8, 255, 255]));

    // ---- Panel 1: Collision rate bar chart (left) ----
    let left = 0u32;
    let margin = 60u32;
    let chart_x0 = left + margin;
    let chart_x1 = left + panel_w - margin;
    let chart_y0 = margin;
    let chart_y1 = panel_h - margin - 20;
    let chart_h = chart_y1 - chart_y0;

    // Axes
    draw_line(&mut img, chart_x0 as i32, chart_y0 as i32, chart_x0 as i32, chart_y1 as i32, [0, 0, 0]);
    draw_line(&mut img, chart_x0 as i32, chart_y1 as i32, chart_x1 as i32, chart_y1 as i32, [0, 0, 0]);

    // Y gridlines at 0.25, 0.5, 0.75, 1.0
    for &frac in &[0.25f64, 0.5, 0.75, 1.0] {
        let gy = chart_y1 - (frac * chart_h as f64) as u32;
        for x in (chart_x0..chart_x1).step_by(6) {
            if x < img.width() && gy < img.height() {
                img.put_pixel(x, gy, Rgb([200, 200, 200]));
            }
        }
        // Tick
        draw_line(&mut img, (chart_x0 as i32) - 4, gy as i32, chart_x0 as i32, gy as i32, [0,0,0]);
    }

    // Bars
    let bar_width = (chart_x1 - chart_x0) / 4;
    let bar_x1 = chart_x0 + bar_width;
    let bar_h1 = (cr_s1 * chart_h as f64) as u32;
    let bar_top1 = chart_y1 - bar_h1;
    fill_rect(&mut img, bar_x1, bar_top1, bar_x1 + bar_width, chart_y1, [200, 60, 60]);

    let bar_x2 = chart_x0 + 3 * bar_width - bar_width;
    let bar_h2 = (cr_s4 * chart_h as f64) as u32;
    let bar_top2 = chart_y1 - bar_h2;
    fill_rect(&mut img, bar_x2 + bar_width / 2, bar_top2, bar_x2 + bar_width + bar_width / 2, chart_y1, [60, 60, 200]);

    // Panel 1 title: draw a thick border at top as visual indicator
    draw_line(&mut img, left as i32, 10, (left + panel_w - 1) as i32, 10, [80, 80, 80]);
    draw_line(&mut img, left as i32, 11, (left + panel_w - 1) as i32, 11, [80, 80, 80]);

    // Value text as horizontal lines indicating the bar height values (visual indicator)
    // Draw a small horizontal marker line across bar tops
    draw_line(&mut img, (bar_x1 - 4) as i32, bar_top1 as i32, (bar_x1 + bar_width + 4) as i32, bar_top1 as i32, [180, 0, 0]);
    draw_line(&mut img, (bar_x2 + bar_width/2 - 4) as i32, bar_top2 as i32, (bar_x2 + bar_width + bar_width/2 + 4) as i32, bar_top2 as i32, [0, 0, 180]);

    // Spearman values as horizontal reference lines on bar chart
    // Draw Spearman info as a second set of thin vertical lines within the bars
    let spearman_y1 = chart_y1 - (spearman_s1 * chart_h as f64) as u32;
    let spearman_y4 = chart_y1 - (spearman_s4 * chart_h as f64) as u32;
    draw_line(&mut img, (bar_x1 + bar_width / 4) as i32, spearman_y1 as i32, (bar_x1 + bar_width * 3 / 4) as i32, spearman_y1 as i32, [255, 200, 0]);
    draw_line(&mut img, (bar_x2 + bar_width * 3 / 4) as i32, spearman_y4 as i32, (bar_x2 + bar_width + bar_width / 4) as i32, spearman_y4 as i32, [255, 200, 0]);

    // ---- Panel 2: Spearman scatter plot (right) ----
    let right = panel_w;
    let sc_x0 = right + margin;
    let sc_x1 = right + panel_w - margin;
    let sc_y0 = margin;
    let sc_y1 = panel_h - margin - 20;
    let sc_w = sc_x1 - sc_x0;
    let sc_h = sc_y1 - sc_y0;

    // Border line at top
    draw_line(&mut img, right as i32, 10, (right + panel_w - 1) as i32, 10, [80, 80, 80]);
    draw_line(&mut img, right as i32, 11, (right + panel_w - 1) as i32, 11, [80, 80, 80]);

    // Axes
    draw_line(&mut img, sc_x0 as i32, sc_y0 as i32, sc_x0 as i32, sc_y1 as i32, [0, 0, 0]);
    draw_line(&mut img, sc_x0 as i32, sc_y1 as i32, sc_x1 as i32, sc_y1 as i32, [0, 0, 0]);

    // Diagonal reference line (y=x)
    draw_line(&mut img, sc_x0 as i32, sc_y1 as i32, sc_x1 as i32, sc_y0 as i32, [180, 180, 180]);

    // Scatter: find min/max of gt
    let gt_min = gt_scores.iter().cloned().fold(f64::INFINITY, f64::min);
    let gt_max = gt_scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let approx_min = s1_scores.iter().chain(s4_scores.iter()).cloned().fold(f64::INFINITY, f64::min);
    let approx_max = s1_scores.iter().chain(s4_scores.iter()).cloned().fold(f64::NEG_INFINITY, f64::max);
    let gt_range = (gt_max - gt_min).max(1e-9);
    let approx_range = (approx_max - approx_min).max(1e-9);

    for i in 0..gt_scores.len() {
        let gx = ((gt_scores[i] - gt_min) / gt_range * sc_w as f64) as i32 + sc_x0 as i32;
        let s1y = sc_y1 as i32 - ((s1_scores[i] - approx_min) / approx_range * sc_h as f64) as i32;
        let s4y = sc_y1 as i32 - ((s4_scores[i] - approx_min) / approx_range * sc_h as f64) as i32;
        draw_dot(&mut img, gx, s1y, 2, [200, 60, 60]);
        draw_dot(&mut img, gx, s4y, 2, [60, 60, 200]);
    }

    // Grid lines for scatter
    for &frac in &[0.25f64, 0.5, 0.75] {
        let gx = sc_x0 + (frac * sc_w as f64) as u32;
        let gy = sc_y1 - (frac * sc_h as f64) as u32;
        for y in (sc_y0..sc_y1).step_by(6) {
            if gx < img.width() && y < img.height() {
                img.put_pixel(gx, y, Rgb([220, 220, 220]));
            }
        }
        for x in (sc_x0..sc_x1).step_by(6) {
            if x < img.width() && gy < img.height() {
                img.put_pixel(x, gy, Rgb([220, 220, 220]));
            }
        }
    }

    img.save(output_path).expect("PNG save failed");
}

// ============================================================
// Main
// ============================================================
fn main() {
    let corpus_path = "../experiment-20/corpus.txt";
    let content = fs::read_to_string(corpus_path)
        .unwrap_or_else(|_| {
            fs::read_to_string("artifacts/bitrag/experiment-20/corpus.txt")
                .expect("corpus.txt not found")
        });

    let docs: Vec<&str> = content.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();

    println!("=== 実験No.32-1: Nibble Multi-Hash 4096bit ===");
    println!("コーパス: {} 文書", docs.len());

    let mut all_ngrams_set: HashSet<String> = HashSet::new();
    for doc in &docs {
        for ng in collect_ngrams(doc) { all_ngrams_set.insert(ng); }
    }
    let all_ngrams: Vec<String> = all_ngrams_set.into_iter().collect();
    println!("全ユニーク n-gram 数: {}", all_ngrams.len());

    // ---- Collision rate ----
    println!("\n--- 衝突率計測 ---");
    let cr_s1 = measure_collision_rate(&all_ngrams, &SEEDS_1, BUCKET_BITS_1);
    let cr_s4 = measure_collision_rate(&all_ngrams, &SEEDS_4, BUCKET_BITS_4);
    println!("SEEDS=1 衝突率: {:.4} ({:.1}%)", cr_s1, cr_s1 * 100.0);
    println!("SEEDS=4 衝突率: {:.4} ({:.1}%)", cr_s4, cr_s4 * 100.0);
    let reduction = if cr_s1 > 0.0 { (cr_s1 - cr_s4) / cr_s1 * 100.0 } else { 0.0 };
    println!("衝突率削減率: {:.1}%", reduction);
    let collision_success = reduction >= 50.0;
    println!("成功条件 (≥50% 削減): {}", if collision_success { "OK" } else { "NG" });

    // ---- Encode documents ----
    println!("\n--- 文書エンコード ---");
    let ngram_sets: Vec<HashSet<String>> = docs.iter()
        .map(|d| collect_ngrams(d).into_iter().collect()).collect();
    let bvecs_s1: Vec<BitVec4096> = docs.iter()
        .map(|d| encode_document(d, &SEEDS_1, BUCKET_BITS_1)).collect();
    let bvecs_s4: Vec<BitVec4096> = docs.iter()
        .map(|d| encode_document(d, &SEEDS_4, BUCKET_BITS_4)).collect();
    println!("エンコード完了");

    // ---- Pairwise similarities (first 50 docs) ----
    let n_eval = docs.len().min(50);
    println!("\n--- 類似度評価 (最初の {} 文書のペア) ---", n_eval);
    let mut gt_scores = Vec::new();
    let mut s1_scores = Vec::new();
    let mut s4_scores = Vec::new();
    for i in 0..n_eval {
        for j in (i + 1)..n_eval {
            gt_scores.push(exact_jaccard(&ngram_sets[i], &ngram_sets[j]));
            s1_scores.push(jaccard_4096(&bvecs_s1[i], &bvecs_s1[j]));
            s4_scores.push(jaccard_4096(&bvecs_s4[i], &bvecs_s4[j]));
        }
    }
    println!("評価ペア数: {}", gt_scores.len());

    // ---- Spearman correlation ----
    let spearman_s1 = spearman_correlation(&gt_scores, &s1_scores);
    let spearman_s4 = spearman_correlation(&gt_scores, &s4_scores);
    let spearman_improvement = spearman_s4 - spearman_s1;
    println!("\n--- Spearman 相関 ---");
    println!("SEEDS=1 Spearman: {:.4}", spearman_s1);
    println!("SEEDS=4 Spearman: {:.4}", spearman_s4);
    println!("向上量: {:.4}", spearman_improvement);
    let spearman_success = spearman_improvement >= 0.01;
    println!("成功条件 (≥+0.01): {}", if spearman_success { "OK" } else { "NG" });

    // ---- Precision@10 ----
    println!("\n--- Precision@10 ---");
    let k = 10;
    let n_p10_eval = docs.len().min(30);
    let mut p10_s1_sum = 0.0f64;
    let mut p10_s4_sum = 0.0f64;
    for query_idx in 0..n_p10_eval {
        let scores_gt: Vec<f64> = (0..docs.len())
            .map(|j| if j == query_idx { -1.0 } else { exact_jaccard(&ngram_sets[query_idx], &ngram_sets[j]) })
            .collect();
        let scores_s1: Vec<f64> = (0..docs.len())
            .map(|j| if j == query_idx { -1.0 } else { jaccard_4096(&bvecs_s1[query_idx], &bvecs_s1[j]) })
            .collect();
        let scores_s4: Vec<f64> = (0..docs.len())
            .map(|j| if j == query_idx { -1.0 } else { jaccard_4096(&bvecs_s4[query_idx], &bvecs_s4[j]) })
            .collect();
        p10_s1_sum += precision_at_k(query_idx, &scores_s1, &scores_gt, k);
        p10_s4_sum += precision_at_k(query_idx, &scores_s4, &scores_gt, k);
    }
    let p10_s1 = p10_s1_sum / n_p10_eval as f64;
    let p10_s4 = p10_s4_sum / n_p10_eval as f64;
    let p10_improvement = p10_s4 - p10_s1;
    println!("SEEDS=1 Precision@10: {:.4} ({:.1}%)", p10_s1, p10_s1 * 100.0);
    println!("SEEDS=4 Precision@10: {:.4} ({:.1}%)", p10_s4, p10_s4 * 100.0);
    println!("向上量: {:.4} ({:+.1}%)", p10_improvement, p10_improvement * 100.0);
    let p10_success = p10_improvement >= 0.01;
    println!("成功条件 (≥+1%): {}", if p10_success { "OK" } else { "NG" });

    // ---- Summary ----
    println!("\n=== サマリー ===");
    println!("衝突率削減 {:.1}% (≥50%): {}", reduction, if collision_success { "SUCCESS" } else { "FAILED" });
    println!("Spearman 向上 {:.4} (≥+0.01): {}", spearman_improvement, if spearman_success { "SUCCESS" } else { "FAILED" });
    println!("Precision@10 向上 {:.4} ({:+.1}%) (≥+1%): {}", p10_improvement, p10_improvement * 100.0, if p10_success { "SUCCESS" } else { "FAILED" });

    // ---- Plot PNG (2-panel: bar chart + Spearman scatter) ----
    println!("\n--- グラフ出力 ---");
    plot_result(cr_s1, cr_s4, spearman_s1, spearman_s4, &gt_scores, &s1_scores, &s4_scores, "result.png");
    println!("result.png を出力しました（左: 衝突率棒グラフ / 右: Spearman散布図）");

    // ---- Raw values for result.md ----
    println!("\n--- 実測値 (result.md 用) ---");
    println!("衝突率 SEEDS=1: {:.4}", cr_s1);
    println!("衝突率 SEEDS=4: {:.4}", cr_s4);
    println!("衝突率削減率: {:.2}%", reduction);
    println!("Spearman SEEDS=1: {:.4}", spearman_s1);
    println!("Spearman SEEDS=4: {:.4}", spearman_s4);
    println!("Spearman 向上: {:.4}", spearman_improvement);
    println!("Precision@10 SEEDS=1: {:.4}", p10_s1);
    println!("Precision@10 SEEDS=4: {:.4}", p10_s4);
    println!("Precision@10 向上: {:+.4} ({:+.1}%)", p10_improvement, p10_improvement * 100.0);
}
