// E81: XNOR反復ビット閉ループ生成器
// 純粋に XNOR / shift / popcount / cyclic modular のみで動く閉ループ
// 出力_{n+1} = G( XNOR(入力, 出力_n) ⊕ XNOR(入力, 出力_{n-1}) )

use plotters::prelude::*;
use std::fs;

const OUT: &str = "artifacts/bitrag/experiment-81/results";
const PROOF: &str = "artifacts/bitrag/experiment-81/proof";
const ITERATIONS: usize = 32;

// ───────── n4 トークナイザ : UTF-8 → nibble(u4) 列 ─────────
// 仕様: 入力を 1 文字単位 (Unicode scalar) で読み, 各文字の UTF-8 バイト列を
//       高 nibble → 低 nibble の順で並べる。マルチバイト文字も文字境界を保つ。
fn utf8_to_nibbles(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4];
    for ch in s.chars() {
        let bytes = ch.encode_utf8(&mut buf).as_bytes();
        for b in bytes {
            out.push((b >> 4) & 0x0F);
            out.push(b & 0x0F);
        }
    }
    out
}

fn nibbles_to_bytes(n: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(n.len() / 2);
    let mut i = 0;
    while i + 1 < n.len() {
        out.push(((n[i] & 0x0F) << 4) | (n[i + 1] & 0x0F));
        i += 2;
    }
    out
}

// ───────── bipolar 1-bit cyclic modular gold 系列 (length 127) ─────────
// 二本の 7bit LFSR を XNOR 融合して Gold 系列を作る (primitives: x^7+x+1, x^7+x^3+1)
fn gold_sequence() -> Vec<u8> {
    let mut a: u8 = 0x7F; // 7bit nonzero
    let mut b: u8 = 0x5A;
    let mut out = Vec::with_capacity(127);
    for _ in 0..127 {
        let bit_a = ((a >> 6) ^ (a >> 5)) & 1;
        let bit_b = ((b >> 6) ^ (b >> 3)) & 1;
        let bit = bit_a ^ bit_b; // bipolar bit (XOR fusion)
        out.push(bit & 1);
        a = ((a << 1) | bit_a) & 0x7F;
        b = ((b << 1) | bit_b) & 0x7F;
    }
    out
}

// bipolar mask : g=1 → 0x00 (恒等), g=0 → 0x0F (4bit 反転)
fn bipolar_modulate(nibs: &[u8], gold: &[u8]) -> Vec<u8> {
    let n = nibs.len();
    let g = gold.len();
    if n == 0 { return Vec::new(); }
    (0..n).map(|i| {
        let mask = if gold[i % g] == 1 { 0x00 } else { 0x0F };
        // XNOR との関係: !(nib ^ mask) の下位4bitを取る = (nib XNOR mask) & 0x0F
        // 但しここでは XOR で同値: nib ^ mask
        (nibs[i] ^ mask) & 0x0F
    }).collect()
}

// ───────── 1/2/4/8/16-gram XOR 融合 ─────────
fn ngram_xor_fusion(nibs: &[u8]) -> Vec<u8> {
    let n = nibs.len();
    if n == 0 { return Vec::new(); }
    let ks = [1usize, 2, 4, 8, 16];
    (0..n).map(|i| {
        let mut acc = nibs[i];
        for &k in &ks {
            acc ^= nibs[(i + k) % n];
        }
        acc & 0x0F
    }).collect()
}

// ───────── XNOR (バイト単位, 巡回モジュラ) ─────────
fn xnor_cyclic(a: &[u8], b: &[u8]) -> Vec<u8> {
    let la = a.len().max(1);
    let lb = b.len().max(1);
    let n = la.max(lb);
    if a.is_empty() || b.is_empty() { return vec![0; n]; }
    (0..n).map(|i| !(a[i % la] ^ b[i % lb])).collect()
}

fn xor_cyclic(a: &[u8], b: &[u8]) -> Vec<u8> {
    let la = a.len().max(1);
    let lb = b.len().max(1);
    let n = la.max(lb);
    if a.is_empty() || b.is_empty() { return vec![0; n]; }
    (0..n).map(|i| a[i % la] ^ b[i % lb]).collect()
}

fn popcount_total(v: &[u8]) -> u64 {
    v.iter().map(|x| x.count_ones() as u64).sum()
}

fn bit_match_rate(a: &[u8], b: &[u8]) -> f64 {
    if a.is_empty() || b.is_empty() { return 0.0; }
    let n = a.len().max(b.len());
    let xn = xnor_cyclic(a, b);
    let matches = popcount_total(&xn) as f64;
    matches / (n as f64 * 8.0)
}

// ───────── 決定論的 ビット列 → 文 生成器 G ─────────
// 入力 bits を 7-bit ずつ切り出し、cyclic modular 95 で 0x20..=0x7E に写像
// 長さは popcount に基づく決定論的関数
fn gen_g(bits: &[u8]) -> Vec<u8> {
    if bits.is_empty() { return vec![b'.']; }
    let pc = popcount_total(bits) as usize;
    // 出力長 = 16 + (pc cyclic-mod 48) 文字 + 終端 '\n'
    let out_len = 16 + (pc % 48);
    let total_bits = bits.len() * 8;
    let mut out = Vec::with_capacity(out_len + 1);
    for i in 0..out_len {
        // 7bit ウィンドウを cyclic に取り出す
        let bit_off = (i * 7) % total_bits;
        let mut v: u32 = 0;
        for k in 0..7 {
            let p = (bit_off + k) % total_bits;
            let byte = bits[p / 8];
            let bit = (byte >> (7 - (p % 8))) & 1;
            v = (v << 1) | (bit as u32);
        }
        // cyclic modular 95 (0x7E - 0x20 + 1)
        let c = 0x20u8 + ((v % 95) as u8);
        out.push(c);
    }
    // 8 文字毎に空白を入れて文らしく見せる (XNOR で位置判定: i & 7 == 7)
    let mut spaced = Vec::with_capacity(out.len() + out.len() / 8);
    for (i, &c) in out.iter().enumerate() {
        spaced.push(c);
        if (i & 7) == 7 && i + 1 < out.len() {
            spaced.push(b' ');
        }
    }
    spaced.push(b'.');
    spaced.push(b'\n');
    spaced
}

// ───────── プロット汎用ヘルパー (PNG + SVG 両方を出力) ─────────
fn with_png_svg<F1, F2>(stem: &str, w: u32, h: u32, png_draw: F1, svg_draw: F2)
where
    F1: FnOnce(&plotters::drawing::DrawingArea<plotters::backend::BitMapBackend, plotters::coord::Shift>),
    F2: FnOnce(&plotters::drawing::DrawingArea<plotters::backend::SVGBackend, plotters::coord::Shift>),
{
    let png_path = format!("{OUT}/{stem}.png");
    let svg_path = format!("{OUT}/{stem}.svg");
    {
        let root = BitMapBackend::new(&png_path, (w, h)).into_drawing_area();
        root.fill(&WHITE).unwrap();
        png_draw(&root);
        root.present().unwrap();
    }
    {
        let root = SVGBackend::new(&svg_path, (w, h)).into_drawing_area();
        root.fill(&WHITE).unwrap();
        svg_draw(&root);
        root.present().unwrap();
    }
}

// ───────── プロット : nibble 分布ヒストグラム ─────────
fn plot_nibble_hist(stem: &str, _title: &str, nibs: &[u8]) {
    let mut hist = [0u32; 16];
    for &n in nibs { hist[(n & 0x0F) as usize] += 1; }
    let max_y = (*hist.iter().max().unwrap_or(&1)) as f64 * 1.1 + 1.0;
    let hist_clone = hist;
    with_png_svg(stem, 800, 400,
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0i32..16i32, 0f64..max_y).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(hist_clone.iter().enumerate().map(|(i, &v)| {
                Rectangle::new([(i as i32, 0.0), (i as i32 + 1, v as f64)], BLUE.filled())
            })).unwrap();
        },
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0i32..16i32, 0f64..max_y).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(hist_clone.iter().enumerate().map(|(i, &v)| {
                Rectangle::new([(i as i32, 0.0), (i as i32 + 1, v as f64)], BLUE.filled())
            })).unwrap();
        });
}

// ───────── プロット : bit 一致率時系列 ─────────
fn plot_match_rate(stem: &str, rates: &[f64]) {
    let n = rates.len().max(2);
    with_png_svg(stem, 900, 420,
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..n, 0.3f64..0.85f64).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(rates.iter().enumerate().map(|(i, &v)| (i, v)), &RED)).unwrap();
            chart.draw_series(rates.iter().enumerate().map(|(i, &v)| Circle::new((i, v), 3, RED.filled()))).unwrap();
        },
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..n, 0.3f64..0.85f64).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(rates.iter().enumerate().map(|(i, &v)| (i, v)), &RED)).unwrap();
            chart.draw_series(rates.iter().enumerate().map(|(i, &v)| Circle::new((i, v), 3, RED.filled()))).unwrap();
        });
}

// ───────── プロット : 残差スペクトル (popcount per byte) ─────────
fn plot_residual_spectrum(stem: &str, residual: &[u8]) {
    let series: Vec<(usize, f64)> = residual.iter().enumerate().map(|(i, b)| (i, b.count_ones() as f64)).collect();
    let max_x = series.len().max(2);
    with_png_svg(stem, 900, 360,
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..max_x, 0f64..9f64).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(series.clone(), &MAGENTA)).unwrap();
        },
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..max_x, 0f64..9f64).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(series.clone(), &MAGENTA)).unwrap();
        });
}

// ───────── プロット : convergence (bit drift) ─────────
fn plot_convergence(stem: &str, drift: &[f64]) {
    let max_y = drift.iter().cloned().fold(0.0f64, f64::max).max(0.01) * 1.2;
    let n = drift.len().max(2);
    with_png_svg(stem, 900, 420,
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..n, 0f64..max_y).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(drift.iter().enumerate().map(|(i, &v)| (i, v)), &GREEN)).unwrap();
            chart.draw_series(drift.iter().enumerate().map(|(i, &v)| Circle::new((i, v), 3, GREEN.filled()))).unwrap();
        },
        |root| {
            let mut chart = ChartBuilder::on(root)
                .margin(15).x_label_area_size(0).y_label_area_size(0)
                .build_cartesian_2d(0usize..n, 0f64..max_y).unwrap();
            chart.configure_mesh().disable_mesh().draw().unwrap();
            chart.draw_series(LineSeries::new(drift.iter().enumerate().map(|(i, &v)| (i, v)), &GREEN)).unwrap();
            chart.draw_series(drift.iter().enumerate().map(|(i, &v)| Circle::new((i, v), 3, GREEN.filled()))).unwrap();
        });
}

// ───────── ハミング距離率 ─────────
fn hamming_ratio(a: &[u8], b: &[u8]) -> f64 {
    if a.is_empty() && b.is_empty() { return 0.0; }
    let n = a.len().max(b.len()).max(1);
    let mut d = 0u64;
    for i in 0..n {
        let av = if a.is_empty() { 0 } else { a[i % a.len()] };
        let bv = if b.is_empty() { 0 } else { b[i % b.len()] };
        d += (av ^ bv).count_ones() as u64;
    }
    d as f64 / (n as f64 * 8.0)
}

// ───────── G の再現性チェック ─────────
fn determinism_check() -> bool {
    let bits = b"hello world! XNOR fate proof".to_vec();
    let a = gen_g(&bits);
    let b = gen_g(&bits);
    let c = gen_g(&bits);
    a == b && b == c
}

// ───────── メイン ─────────
fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(PROOF).unwrap();

    // ---- 入力例 (UTF-8) ----
    let inputs = [
        ("ascii",   "The quick brown fox jumps over the lazy dog. NAND completeness drives the fate."),
        ("japanese","運命的決定論はNAND完全性から構成される。XNORの反復は閉ループに収束する。"),
        ("mixed",   "bitRAG: ビット演算のみで意味空間を構成 (XNOR / shift / popcount / cyclic-mod)"),
    ];

    let mut report = String::from("# E81 XNOR 反復ビット閉ループ生成器\n\n");

    // 再現性チェック
    let det_ok = determinism_check();
    report.push_str(&format!("- G 決定論性チェック: {}\n", if det_ok { "PASS (3回出力一致)" } else { "FAIL" }));
    fs::write(format!("{OUT}/g_determinism.txt"),
              format!("determinism_pass = {}\n", det_ok)).unwrap();

    let gold = gold_sequence();
    fs::write(format!("{OUT}/gold_sequence.txt"),
              gold.iter().map(|b| (b'0' + b) as char).collect::<String>()).unwrap();

    for (label, text) in inputs.iter() {
        report.push_str(&format!("\n## input = {label}\n\n"));
        report.push_str(&format!("- bytes: {}\n", text.len()));

        // 1. nibble 列
        let nibs = utf8_to_nibbles(text);
        plot_nibble_hist(&format!("nibbles_raw_{label}"),
                         &format!("raw nibbles ({label})"), &nibs);

        // 2. bipolar gold 変調
        let modulated = bipolar_modulate(&nibs, &gold);
        plot_nibble_hist(&format!("nibbles_gold_{label}"),
                         &format!("gold-modulated nibbles ({label})"), &modulated);

        // 3. n-gram XOR fusion
        let fused = ngram_xor_fusion(&modulated);
        plot_nibble_hist(&format!("nibbles_fused_{label}"),
                         &format!("1/2/4/8/16-gram XOR fused ({label})"), &fused);

        // ---- 4. XNOR 反復ループ ----
        let input_bytes = text.as_bytes().to_vec();
        // 種: gold で変調した nibble を再パック
        let seed_bytes = nibbles_to_bytes(&modulated);

        let mut outputs: Vec<Vec<u8>> = Vec::with_capacity(ITERATIONS + 2);
        outputs.push(seed_bytes.clone()); // out_0

        let mut match_rates: Vec<f64> = Vec::new();
        let mut drift: Vec<f64> = Vec::new();
        let mut sentences: Vec<String> = Vec::new();

        // out_1 = G( XNOR(input, out_0) )
        {
            let r = xnor_cyclic(&input_bytes, &outputs[0]);
            let s = gen_g(&r);
            match_rates.push(bit_match_rate(&input_bytes, &outputs[0]));
            drift.push(hamming_ratio(&outputs[0], &s));
            outputs.push(s.clone());
            sentences.push(String::from_utf8_lossy(&s).to_string());
        }

        // out_{n+1} = G( XNOR(input, out_n) XOR XNOR(input, out_{n-1}) )
        for n in 1..=ITERATIONS {
            let on = &outputs[n].clone();
            let on_1 = &outputs[n - 1].clone();
            let xn1 = xnor_cyclic(&input_bytes, on);
            let xn0 = xnor_cyclic(&input_bytes, on_1);
            let combined = xor_cyclic(&xn1, &xn0);
            let next = gen_g(&combined);

            match_rates.push(bit_match_rate(&input_bytes, on));
            drift.push(hamming_ratio(on, &next));
            sentences.push(String::from_utf8_lossy(&next).to_string());
            outputs.push(next);
        }

        // 残差 (最終 vs 入力 の XOR)
        let final_out = outputs.last().unwrap();
        let residual = xor_cyclic(&input_bytes, final_out);

        plot_match_rate(&format!("match_rate_{label}"), &match_rates);
        plot_residual_spectrum(&format!("residual_spectrum_{label}"), &residual);
        plot_convergence(&format!("convergence_{label}"), &drift);

        // 収束判定
        let last_drifts: Vec<f64> = drift.iter().rev().take(8).cloned().collect();
        let mean: f64 = last_drifts.iter().sum::<f64>() / last_drifts.len() as f64;
        let var: f64 = last_drifts.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / last_drifts.len() as f64;
        let verdict = if var < 1e-4 && mean < 1e-3 {
            "FIXED-POINT"
        } else if var < 1e-3 {
            "PERIODIC / QUASI-STABLE"
        } else {
            "DIVERGENT / CHAOTIC"
        };

        report.push_str(&format!("- 最終一致率: {:.4}\n", match_rates.last().unwrap()));
        report.push_str(&format!("- 末尾8反復の drift 平均={:.5}, 分散={:.5e}\n", mean, var));
        report.push_str(&format!("- 収束判定: **{}**\n", verdict));

        // 生成文ログ
        let mut sent_log = String::new();
        for (i, s) in sentences.iter().enumerate() {
            sent_log.push_str(&format!("[n={i:02}] {s}"));
        }
        fs::write(format!("{OUT}/sentences_{label}.txt"), sent_log).unwrap();

        // ───── 生成文の差分: バイト単位 XOR diff + 文字単位 unified-style diff ─────
        let mut byte_diff = String::from("# byte-level XOR diff between sentence_n and sentence_{n-1}\n");
        byte_diff.push_str("# columns: n, len_prev, len_cur, hamming_bits, edit_distance(LCS based), changed_chars\n");
        for n in 1..sentences.len() {
            let prev = sentences[n - 1].as_bytes();
            let cur  = sentences[n].as_bytes();
            // hamming over min length
            let m = prev.len().min(cur.len());
            let mut hb: u64 = 0;
            for i in 0..m {
                hb += (prev[i] ^ cur[i]).count_ones() as u64;
            }
            // simple LCS edit distance proxy = max(len) - common-prefix - common-suffix matches
            let mut cp = 0;
            while cp < m && prev[cp] == cur[cp] { cp += 1; }
            let mut cs = 0;
            while cs < m - cp && prev[prev.len() - 1 - cs] == cur[cur.len() - 1 - cs] { cs += 1; }
            let changed = (prev.len().max(cur.len())) - cp - cs;
            byte_diff.push_str(&format!("{},{},{},{},{},{}\n",
                n, prev.len(), cur.len(), hb, prev.len().abs_diff(cur.len()) + hb as usize, changed));
        }
        fs::write(format!("{OUT}/sentence_byte_diff_{label}.csv"), byte_diff).unwrap();

        // 文字単位 unified-style diff (各反復ごとに - prev / + cur)
        let mut udiff = String::new();
        for n in 1..sentences.len() {
            let prev = sentences[n - 1].trim_end_matches('\n');
            let cur  = sentences[n].trim_end_matches('\n');
            udiff.push_str(&format!("@@ iter {n} @@\n- {prev}\n+ {cur}\n"));
            // marker line: '^' under positions where bytes differ
            let pb = prev.as_bytes();
            let cb = cur.as_bytes();
            let mlen = pb.len().min(cb.len());
            let mut marker = String::with_capacity(mlen + 2);
            marker.push_str("? ");
            for i in 0..mlen {
                marker.push(if pb[i] == cb[i] { ' ' } else { '^' });
            }
            udiff.push_str(&marker);
            udiff.push('\n');
        }
        fs::write(format!("{OUT}/sentence_diff_{label}.txt"), udiff).unwrap();

        let mut diff_log = String::from("iter,drift_ratio,match_rate\n");
        for i in 0..drift.len() {
            diff_log.push_str(&format!("{},{:.6},{:.6}\n", i, drift[i], match_rates[i]));
        }
        fs::write(format!("{OUT}/series_{label}.csv"), diff_log).unwrap();
    }

    fs::write(format!("{OUT}/result.md"), report).unwrap();

    // 証明文書 proof/nibble_fate_nand_proof.md は手書きの source-of-truth として
    // リポジトリ内に直接コミットされる。runtime からは生成・上書きしない。
    // (旧版では同名文字列を runtime で書き出していたが手動編集を破壊するため廃止)
}
