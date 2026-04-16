use plotters::prelude::*;
use std::collections::HashMap;

fn rol8(v: u8, n: u8) -> u8 {
    let n = n % 8;
    if n == 0 {
        v
    } else {
        (v << n) | (v >> (8 - n))
    }
}

fn nibble_hash_matrix(data: &[u8]) -> (u8, u8) {
    let len = (data.len() & 0xFF) as u8;

    let mut mat: [[u8; 4]; 2] = [
        [
            len,
            len.wrapping_mul(3),
            len.wrapping_mul(7),
            len.wrapping_mul(11),
        ],
        [
            len.wrapping_mul(5),
            len.wrapping_mul(13),
            len.wrapping_mul(17),
            len.wrapping_mul(19),
        ],
    ];

    for (i, &b) in data.iter().enumerate() {
        let col = i % 4;
        let rot0 = (col + 1) as u8;
        let rot1 = ((col + 2) % 4 + 1) as u8;

        mat[0][col] = mat[0][col].wrapping_add(b);
        mat[0][col] = rol8(mat[0][col], rot0);
        mat[0][col] ^= b;

        mat[1][col] ^= b;
        mat[1][col] = mat[1][col].wrapping_add(mat[0][col]);
        mat[1][col] = rol8(mat[1][col], rot1);
    }

    for _round in 0..2 {
        for col in 0..4 {
            let nc = (col + 1) % 4;
            let nc2 = (col + 2) % 4;
            mat[0][col] = rol8(mat[0][col].wrapping_add(mat[0][nc]), (col + 1) as u8)
                ^ mat[1][nc2];
            mat[1][col] = rol8(
                mat[1][col].wrapping_add(mat[0][col]),
                ((col + 2) % 4 + 1) as u8,
            ) ^ mat[0][nc];
        }
    }

    let lo = mat[0][0] ^ mat[0][1] ^ mat[0][2] ^ mat[0][3];
    let hi = mat[1][0] ^ mat[1][1] ^ mat[1][2] ^ mat[1][3];
    (hi, lo)
}

fn hash_to_u16(data: &[u8]) -> u16 {
    let (hi, lo) = nibble_hash_matrix(data);
    ((hi as u16) << 8) | (lo as u16)
}

struct AvalancheResult {
    matrix: Vec<Vec<f64>>,
    mean_rate: f64,
    mean_bits: f64,
}

fn compute_avalanche(inputs: &[Vec<u8>]) -> AvalancheResult {
    let out_bits = 16usize;
    let in_bits = inputs[0].len() * 8;

    let mut flip_counts = vec![vec![0u64; out_bits]; in_bits];
    let total_inputs = inputs.len() as u64;

    for input in inputs {
        let ref_hash = hash_to_u16(input);
        for byte_i in 0..input.len() {
            for bit_j in 0..8usize {
                let in_bit = byte_i * 8 + bit_j;
                let mut mutated = input.clone();
                mutated[byte_i] ^= 1u8 << bit_j;
                let mut_hash = hash_to_u16(&mutated);
                let delta = ref_hash ^ mut_hash;
                for out_bit in 0..out_bits {
                    if delta & (1u16 << out_bit) != 0 {
                        flip_counts[in_bit][out_bit] += 1;
                    }
                }
            }
        }
    }

    let mut total_rate = 0.0f64;
    let mut count = 0usize;
    let mut matrix = vec![vec![0.0f64; out_bits]; in_bits];

    for in_bit in 0..in_bits {
        for out_bit in 0..out_bits {
            let rate = flip_counts[in_bit][out_bit] as f64 / total_inputs as f64;
            matrix[in_bit][out_bit] = rate;
            total_rate += rate;
            count += 1;
        }
    }

    let mean_rate = total_rate / count as f64;
    let mean_bits = mean_rate * out_bits as f64;

    AvalancheResult {
        matrix,
        mean_rate,
        mean_bits,
    }
}

fn compute_collision_rate(inputs: &[Vec<u8>]) -> (f64, f64, usize, usize) {
    let mut hash_map: HashMap<u16, usize> = HashMap::new();
    for input in inputs {
        let h = hash_to_u16(input);
        *hash_map.entry(h).or_insert(0) += 1;
    }
    let total = inputs.len();
    let unique_hashes = hash_map.len();
    let mut collision_pairs = 0usize;
    for &count in hash_map.values() {
        if count > 1 {
            collision_pairs += count * (count - 1) / 2;
        }
    }
    let total_pairs = total * (total - 1) / 2;
    let collision_rate = if total_pairs > 0 {
        collision_pairs as f64 / total_pairs as f64
    } else {
        0.0
    };
    let theoretical_upper = 1.0 / 65536.0;
    (collision_rate, theoretical_upper, unique_hashes, total)
}

fn compute_step_avalanche(inputs: &[Vec<u8>]) -> Vec<(String, f64)> {
    let out_bits = 16usize;
    let hash_fns: Vec<(&str, Box<dyn Fn(&[u8]) -> u16>)> = vec![
        (
            "XOR only",
            Box::new(|data: &[u8]| -> u16 {
                let mut acc: u8 = (data.len() & 0xFF) as u8;
                for &b in data { acc ^= b; }
                ((acc as u16) << 8) | (acc.rotate_left(4) as u16)
            }),
        ),
        (
            "ADD only",
            Box::new(|data: &[u8]| -> u16 {
                let mut acc: u8 = (data.len() & 0xFF) as u8;
                for &b in data { acc = acc.wrapping_add(b); }
                ((acc as u16) << 8) | (acc.wrapping_mul(3) as u16)
            }),
        ),
        (
            "ROL+XOR",
            Box::new(|data: &[u8]| -> u16 {
                let mut acc: u8 = (data.len() & 0xFF) as u8;
                for (i, &b) in data.iter().enumerate() {
                    acc ^= b;
                    acc = rol8(acc, (i % 8 + 1) as u8);
                }
                ((acc as u16) << 8) | (rol8(acc, 3) as u16)
            }),
        ),
        (
            "ADD+ROL+XOR (nibble_hash)",
            Box::new(|data: &[u8]| -> u16 { hash_to_u16(data) }),
        ),
    ];
    let mut results = Vec::new();
    for (name, hash_fn) in &hash_fns {
        let mut total_rate = 0.0f64;
        let mut count = 0usize;
        for input in inputs {
            let ref_hash = hash_fn(input);
            for byte_i in 0..input.len() {
                for bit_j in 0..8usize {
                    let mut mutated = input.clone();
                    mutated[byte_i] ^= 1u8 << bit_j;
                    let mut_hash = hash_fn(&mutated);
                    let delta = (ref_hash ^ mut_hash).count_ones() as f64 / out_bits as f64;
                    total_rate += delta;
                    count += 1;
                }
            }
        }
        let mean_rate = if count > 0 { total_rate / count as f64 } else { 0.0 };
        results.push((name.to_string(), mean_rate));
    }
    results
}

fn render_heatmap_plotters(
    matrix: &[Vec<f64>],
    out_path: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let in_bits = matrix.len();
    let out_bits = if in_bits > 0 { matrix[0].len() } else { 0 };

    let cell = 24u32;
    let margin = 10u32;
    let img_w = out_bits as u32 * cell + margin * 2;
    let img_h = in_bits as u32 * cell + margin * 2;

    let root = BitMapBackend::new(out_path, (img_w, img_h)).into_drawing_area();
    root.fill(&BLACK)?;

    for in_bit in 0..in_bits {
        for out_bit in 0..out_bits {
            let rate = matrix[in_bit][out_bit];
            let r = (rate * 255.0).round() as u8;
            let g = 0u8;
            let b = 255 - r;
            let color = RGBColor(r, g, b);

            let x0 = margin as i32 + out_bit as i32 * cell as i32;
            let y0 = margin as i32 + in_bit as i32 * cell as i32;
            let x1 = x0 + cell as i32 - 1;
            let y1 = y0 + cell as i32 - 1;

            root.draw(&Rectangle::new([(x0, y0), (x1, y1)], color.filled()))?;
        }
    }

    root.present()?;
    Ok(())
}

fn main() {
    println!("=== E57: Nibble Hash 雪崩効果 実験 ===\n");

    println!("【入力生成】");
    let inputs_1byte: Vec<Vec<u8>> = (0u8..=255).map(|b| vec![b]).collect();
    let inputs_2byte: Vec<Vec<u8>> = (0u8..=255)
        .flat_map(|a| (0u8..=255).map(move |b| vec![a, b]))
        .collect();
    println!("  1バイト: {} 通り", inputs_1byte.len());
    println!("  2バイト: {} 通り", inputs_2byte.len());

    println!("\n【Avalanche Effect 測定】(1バイト入力, 8入力bit × 16出力bit)");
    let avalanche_1 = compute_avalanche(&inputs_1byte);
    println!("  平均変化率:    {:.4} ({:.2}%)", avalanche_1.mean_rate, avalanche_1.mean_rate * 100.0);
    println!("  平均変化bit数: {:.4} / 16bit", avalanche_1.mean_bits);
    let avg_bits_8 = avalanche_1.mean_rate * 8.0;
    println!("  8bit換算:      {:.4} / 8bit  (仮説: ≥ 3.5)", avg_bits_8);
    let pass_1 = if avg_bits_8 >= 3.5 { "◎ PASS" } else { "✗ FAIL" };
    println!("  判定:          {}", pass_1);

    println!("\n【Avalanche Effect 測定】(2バイト入力, 16入力bit × 16出力bit)");
    let avalanche_2 = compute_avalanche(&inputs_2byte);
    println!("  平均変化率:    {:.4} ({:.2}%)", avalanche_2.mean_rate, avalanche_2.mean_rate * 100.0);
    println!("  平均変化bit数: {:.4} / 16bit", avalanche_2.mean_bits);
    let avg_bits_8_2 = avalanche_2.mean_rate * 8.0;
    println!("  8bit換算:      {:.4} / 8bit  (仮説: ≥ 3.5)", avg_bits_8_2);
    let pass_2 = if avg_bits_8_2 >= 3.5 { "◎ PASS" } else { "✗ FAIL" };
    println!("  判定:          {}", pass_2);

    println!("\n【演算ステップ別 Avalanche 比較】");
    let step_results = compute_step_avalanche(&inputs_1byte);
    for (name, rate) in &step_results {
        let bar_len = (rate * 40.0) as usize;
        let bar: String = "#".repeat(bar_len);
        println!("  {:30}: {:5.2}% {}", name, rate * 100.0, bar);
    }

    println!("\n【衝突率測定】(1バイト入力, 256通り)");
    let (coll_rate_1, theory_1, unique_1, total_1) = compute_collision_rate(&inputs_1byte);
    println!("  入力数:            {}", total_1);
    println!("  ユニークハッシュ数: {}", unique_1);
    println!("  実測衝突率:        {:.8}", coll_rate_1);
    println!("  理論上界:          {:.8} (1/65536)", theory_1);
    let pass_coll_1 = if unique_1 == total_1 { "◎ 完全無衝突（理論上界を下回る）" } else { "✗ 衝突あり" };
    println!("  判定:              {}", pass_coll_1);

    println!("\n【衝突率測定】(2バイト入力, 65536通り)");
    let (coll_rate_2, theory_2, unique_2, total_2) = compute_collision_rate(&inputs_2byte);
    println!("  入力数:            {}", total_2);
    println!("  ユニークハッシュ数: {}", unique_2);
    println!("  実測衝突率:        {:.8}", coll_rate_2);
    println!("  理論上界(1/65536): {:.8}", theory_2);
    let pass_coll_2 = if coll_rate_2 <= theory_2 * 2.0 {
        "◎ PASS（理論上界の2倍以内）"
    } else if coll_rate_2 <= theory_2 * 5.0 {
        "△ 要注意（有限サンプルの揺らぎ範囲）"
    } else {
        "✗ FAIL（理論上界を大幅に超過）"
    };
    println!("  倍率:              {:.3}x（理論上界比）", coll_rate_2 / theory_2);
    println!("  判定:              {}", pass_coll_2);

    println!("\n【Avalancheヒートマップ出力 (Plotters)】(2バイト → avalanche.png)");
    match render_heatmap_plotters(&avalanche_2.matrix, "avalanche.png") {
        Ok(()) => println!("  ✓ avalanche.png 出力完了"),
        Err(e) => println!("  ✗ エラー: {}", e),
    }

    println!("\n========== サマリ ==========");
    println!("  Avalanche率 (1byte): {:5.2}%  [仮説: ≥44%]  {}", avalanche_1.mean_rate * 100.0, pass_1);
    println!("  Avalanche率 (2byte): {:5.2}%  [仮説: ≥44%]  {}", avalanche_2.mean_rate * 100.0, pass_2);
    println!("  衝突率 (1byte):      {:.4e}  [理論: {:.4e}]  {}", coll_rate_1, theory_1, pass_coll_1);
    println!("  衝突率 (2byte):      {:.4e}  [理論: {:.4e}]  {} ({:.3}x)", coll_rate_2, theory_2, pass_coll_2, coll_rate_2 / theory_2);

    let final_avalanche = avalanche_2.mean_rate * 8.0;
    let overall = if final_avalanche >= 3.5 { "仮説を棄却しない（◎ 成立）" } else { "仮説を棄却（✗ 不成立）" };
    println!("\n  総合判定: {}", overall);

    let _ = (unique_1, total_1, unique_2, total_2);
}
