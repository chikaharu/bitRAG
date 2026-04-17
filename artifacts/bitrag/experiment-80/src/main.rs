//! E80: XNOR 巡回自己相関スペクトル + NAND 完全性背理法証明
//! 純粋に XNOR / shift / popcount / cyclic modular のみ。
//! 必須入力の読み失敗は loud panic、silent fallback 禁止。

use plotters::prelude::*;
use plotters::style::FontStyle;
use bitrag_core::fonts::{register_all_fonts, FAM_JP_SANS, FAM_LATIN};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const DATASET: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD: &str = "artifacts/bitrag/experiment-59/gold";
const AUX: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset/auxiliary";
const CORPUS: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT: &str = "artifacts/bitrag/experiment-80/results";
const PROOF: &str = "artifacts/bitrag/experiment-80/proof";

const TARGETS: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const KMAX: usize = 512;
const CHUNKS: usize = 16;

fn read_required(p: &str) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("required read failed: {p}: {e}"))
}

fn to_u64_words(bytes: &[u8]) -> Vec<u64> {
    let mut out = Vec::with_capacity(bytes.len().div_ceil(8));
    for chunk in bytes.chunks(8) {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        out.push(u64::from_le_bytes(buf));
    }
    if out.is_empty() {
        out.push(0);
    }
    out
}

/// A[k] = Σ_i popcount( !(W[i] XOR W[(i+k) mod n]) )
fn xnor_spectrum(words: &[u64], kmax: usize) -> Vec<u64> {
    let n = words.len();
    let mut out = vec![0u64; kmax + 1];
    for k in 0..=kmax {
        let mut acc = 0u64;
        for i in 0..n {
            let j = (i + k) % n;
            acc += (!(words[i] ^ words[j])).count_ones() as u64;
        }
        out[k] = acc;
    }
    out
}

/// チャンクごとに含まれる nibble の bitmap (16bit)
fn chunk_nibble_bitmaps(bytes: &[u8], chunks: usize) -> (Vec<u16>, [u16; 16]) {
    let n = bytes.len();
    let cs = n.div_ceil(chunks).max(1);
    let mut per_chunk = vec![0u16; chunks];
    for c in 0..chunks {
        let lo = (c * cs).min(n);
        let hi = ((c + 1) * cs).min(n);
        let mut bm = 0u16;
        for &b in &bytes[lo..hi] {
            bm |= 1u16 << (b & 0x0f);
            bm |= 1u16 << ((b >> 4) & 0x0f);
        }
        per_chunk[c] = bm;
    }
    // df_bitmap[t] = 各 chunk が nibble t を含むか
    let mut df_bm = [0u16; 16];
    for (c, bm) in per_chunk.iter().enumerate() {
        for t in 0..16 {
            if (bm >> t) & 1 == 1 {
                df_bm[t] |= 1u16 << c;
            }
        }
    }
    (per_chunk, df_bm)
}

/// IDF²: idf(t) = popcount(NOT(df_bm[t])) (chunks 中で t を含まない数)
/// チャンクスコア: Σ_{t∈chunk} idf(t)² (純整数演算)
fn chunk_idf2_scores(bytes: &[u8], chunks: usize) -> Vec<u64> {
    let (per_chunk, df_bm) = chunk_nibble_bitmaps(bytes, chunks);
    // chunks==16 のとき 1u16<<16 はオーバーフロー → u32 で計算してから切り出し
    let mask: u16 = (((1u32 << chunks).wrapping_sub(1)) & 0xFFFF) as u16;
    let mut idf2 = [0u64; 16];
    for t in 0..16 {
        let pc = ((!df_bm[t]) & mask).count_ones() as u64;
        idf2[t] = pc * pc;
    }
    per_chunk
        .iter()
        .map(|bm| {
            let mut s = 0u64;
            for t in 0..16 {
                if (bm >> t) & 1 == 1 {
                    s += idf2[t];
                }
            }
            s
        })
        .collect()
}

fn apply_one_chunk(
    current: &mut [u64],
    gold_words: &[u64],
    c: usize,
    chunks: usize,
) {
    let n_b = current.len();
    let n_g = gold_words.len();
    let cs_b = n_b.div_ceil(chunks).max(1);
    let cs_g = n_g.div_ceil(chunks).max(1);
    let lo_b = (c * cs_b).min(n_b);
    let hi_b = ((c + 1) * cs_b).min(n_b);
    let lo_g = (c * cs_g).min(n_g);
    let hi_g = ((c + 1) * cs_g).min(n_g);
    let len = (hi_b - lo_b).min(hi_g - lo_g);
    for i in 0..len {
        current[lo_b + i] = gold_words[lo_g + i];
    }
}

/// 真の greedy steepest descent: 各ステップで残り全チャンクを試し
/// L1(spectrum→gold) を最も減らすものを選ぶ
fn greedy_steepest_descent(
    buggy_words: &[u64],
    gold_words: &[u64],
    chunks: usize,
    kmax: usize,
) -> (Vec<usize>, Vec<u64>) {
    let mut current = buggy_words.to_vec();
    let gold_spec = xnor_spectrum(gold_words, kmax);
    let mut traj = Vec::with_capacity(chunks + 1);
    let mut order = Vec::with_capacity(chunks);
    let mut remaining: Vec<usize> = (0..chunks).collect();

    let cur_spec = xnor_spectrum(&current, kmax);
    traj.push(l1_distance(&cur_spec, &gold_spec));

    while !remaining.is_empty() {
        let mut best: Option<(usize, u64)> = None;
        for (idx, &c) in remaining.iter().enumerate() {
            let mut trial = current.clone();
            apply_one_chunk(&mut trial, gold_words, c, chunks);
            let l1 = l1_distance(&xnor_spectrum(&trial, kmax), &gold_spec);
            match best {
                None => best = Some((idx, l1)),
                Some((_, cur_l1)) if l1 < cur_l1 => best = Some((idx, l1)),
                _ => {}
            }
        }
        let (best_idx, best_l1) = best.unwrap();
        let chosen = remaining.remove(best_idx);
        apply_one_chunk(&mut current, gold_words, chosen, chunks);
        order.push(chosen);
        traj.push(best_l1);
    }
    (order, traj)
}

fn apply_chunks_in_order(
    buggy_words: &[u64],
    gold_words: &[u64],
    order: &[usize],
    chunks: usize,
    kmax: usize,
) -> Vec<u64> {
    let mut current = buggy_words.to_vec();
    let gold_spec = xnor_spectrum(gold_words, kmax);
    let mut traj = Vec::with_capacity(order.len() + 1);
    let cur_spec = xnor_spectrum(&current, kmax);
    traj.push(l1_distance(&cur_spec, &gold_spec));
    for &c in order {
        apply_one_chunk(&mut current, gold_words, c, chunks);
        let cur_spec = xnor_spectrum(&current, kmax);
        traj.push(l1_distance(&cur_spec, &gold_spec));
    }
    traj
}

fn l1_distance(a: &[u64], b: &[u64]) -> u64 {
    a.iter().zip(b.iter()).map(|(x, y)| x.abs_diff(*y)).sum()
}

/// 折れ線グラフを日本語タイトル/軸ラベル/凡例つきで描画する。
fn plot_lines_titled(
    path: &str,
    series: &[(String, Vec<u64>)],
    w: u32,
    h: u32,
    title: &str,
    x_desc: &str,
    y_desc: &str,
    x_tick_labels: Option<&[String]>,
) {
    // 解像度を 1.5 倍にしてラベルが潰れないようにする
    let w = (w as f32 * 1.5) as u32;
    let h = (h as f32 * 1.5) as u32;
    let backend = BitMapBackend::new(path, (w, h)).into_drawing_area();
    backend.fill(&WHITE).unwrap();

    let (title_area, body) = backend.split_vertically(80);
    title_area
        .titled(
            title,
            (FAM_JP_SANS, 28, FontStyle::Bold).into_font().color(&BLACK),
        )
        .expect("title");

    let max_y = series
        .iter()
        .flat_map(|(_, v)| v.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_x = series.iter().map(|(_, v)| v.len()).max().unwrap_or(1);
    let mut chart = ChartBuilder::on(&body)
        .margin(20)
        .x_label_area_size(70)
        .y_label_area_size(90)
        .build_cartesian_2d(0usize..max_x.max(1), 0f64..max_y * 1.05)
        .unwrap();

    let owned_x_labels: Vec<String> = x_tick_labels.map(|s| s.to_vec()).unwrap_or_default();
    let has_x_labels = x_tick_labels.is_some();
    let fmt = move |i: &usize| {
        if has_x_labels {
            owned_x_labels.get(*i).cloned().unwrap_or_default()
        } else {
            i.to_string()
        }
    };
    chart
        .configure_mesh()
        .x_desc(x_desc)
        .y_desc(y_desc)
        .axis_desc_style((FAM_JP_SANS, 20, FontStyle::Normal).into_font().color(&BLACK))
        .label_style((FAM_LATIN, 16, FontStyle::Normal).into_font().color(&BLACK))
        .x_labels(10)
        .y_labels(8)
        .light_line_style(RGBColor(230, 230, 230))
        .bold_line_style(RGBColor(180, 180, 180))
        .x_label_formatter(&fmt)
        .draw()
        .unwrap();

    let colors: [&RGBColor; 6] = [&RED, &BLUE, &GREEN, &MAGENTA, &CYAN, &BLACK];
    for (i, (label, v)) in series.iter().enumerate() {
        let c = colors[i % colors.len()];
        let style = ShapeStyle { color: c.to_rgba(), filled: false, stroke_width: 3 };
        chart
            .draw_series(LineSeries::new(
                v.iter().enumerate().map(|(x, &y)| (x, y as f64)),
                style,
            ))
            .unwrap()
            .label(label.clone())
            .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 30, y)], style));
    }
    chart
        .configure_series_labels()
        .background_style(WHITE.mix(0.85))
        .border_style(BLACK)
        .label_font((FAM_JP_SANS, 18, FontStyle::Normal).into_font().color(&BLACK))
        .position(SeriesLabelPosition::UpperRight)
        .draw()
        .unwrap();
}

/// 棒グラフを日本語タイトル/軸ラベル/凡例つきで描画する。
fn plot_bars_titled(
    path: &str,
    values: &[u64],
    color: &RGBColor,
    threshold: Option<u64>,
    title: &str,
    x_desc: &str,
    y_desc: &str,
    x_tick_labels: Option<&[String]>,
    bar_label: &str,
    threshold_label: &str,
) {
    let backend = BitMapBackend::new(path, (1350, 720)).into_drawing_area();
    backend.fill(&WHITE).unwrap();

    let (title_area, body) = backend.split_vertically(80);
    title_area
        .titled(
            title,
            (FAM_JP_SANS, 28, FontStyle::Bold).into_font().color(&BLACK),
        )
        .expect("title");

    let max_y = values
        .iter()
        .copied()
        .max()
        .unwrap_or(1)
        .max(threshold.unwrap_or(0))
        .max(1) as f64;
    let mut chart = ChartBuilder::on(&body)
        .margin(20)
        .x_label_area_size(70)
        .y_label_area_size(90)
        .build_cartesian_2d(0..values.len().max(1), 0f64..max_y * 1.1)
        .unwrap();

    let owned_x_labels: Vec<String> = x_tick_labels.map(|s| s.to_vec()).unwrap_or_default();
    let has_x_labels = x_tick_labels.is_some();
    let fmt = move |i: &usize| {
        if has_x_labels {
            owned_x_labels.get(*i).cloned().unwrap_or_default()
        } else {
            i.to_string()
        }
    };
    chart
        .configure_mesh()
        .x_desc(x_desc)
        .y_desc(y_desc)
        .axis_desc_style((FAM_JP_SANS, 20, FontStyle::Normal).into_font().color(&BLACK))
        .label_style((FAM_JP_SANS, 16, FontStyle::Normal).into_font().color(&BLACK))
        .x_labels(values.len().max(1))
        .y_labels(8)
        .light_line_style(RGBColor(230, 230, 230))
        .bold_line_style(RGBColor(180, 180, 180))
        .x_label_formatter(&fmt)
        .draw()
        .unwrap();

    let bar_style = color.mix(0.6).filled();
    chart
        .draw_series(values.iter().enumerate().map(|(i, &v)| {
            Rectangle::new([(i, 0f64), (i + 1, v as f64)], bar_style)
        }))
        .unwrap()
        .label(bar_label.to_string())
        .legend(move |(x, y)| Rectangle::new([(x, y - 6), (x + 24, y + 6)], bar_style));
    if let Some(t) = threshold {
        chart
            .draw_series(LineSeries::new(
                (0..=values.len()).map(|i| (i, t as f64)),
                RED.stroke_width(2),
            ))
            .unwrap()
            .label(threshold_label.to_string())
            .legend(|(x, y)| PathElement::new(vec![(x, y), (x + 30, y)], RED.stroke_width(2)));
    }
    chart
        .configure_series_labels()
        .background_style(WHITE.mix(0.85))
        .border_style(BLACK)
        .label_font((FAM_JP_SANS, 18, FontStyle::Normal).into_font().color(&BLACK))
        .position(SeriesLabelPosition::UpperRight)
        .draw()
        .unwrap();
}

/// XNOR popcount alignment: best score over all positions
fn align_score(hay: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || hay.len() < needle.len() {
        return 0;
    }
    let mut best = 0usize;
    for i in 0..=hay.len() - needle.len() {
        let mut s = 0usize;
        for j in 0..needle.len() {
            s += (!(hay[i + j] ^ needle[j])).count_ones() as usize;
        }
        if s > best {
            best = s;
        }
    }
    best
}

fn classify_kind(score: usize, needle_len: usize) -> &'static str {
    let thresh = (needle_len * 8 * 85) / 100;
    if score >= thresh { "binary" } else { "lib" }
}

/// XNOR 走査による extern crate 検出
/// "extern crate " のバイト列に対し各位置で XNOR-popcount を取り、閾値以上のヒットを採る。
fn detect_externs_xnor(src: &[u8]) -> Vec<String> {
    let needle = b"extern crate ";
    let nl = needle.len();
    let full_match = nl * 8;
    let thresh = (full_match * 95) / 100;
    let mut out = Vec::new();
    if src.len() < nl {
        return out;
    }
    let mut i = 0usize;
    while i + nl <= src.len() {
        let mut s = 0usize;
        for j in 0..nl {
            s += (!(src[i + j] ^ needle[j])).count_ones() as usize;
        }
        if s >= thresh && s == full_match {
            // 名前抽出
            let mut k = i + nl;
            let mut name = String::new();
            while k < src.len() {
                let b = src[k];
                if b.is_ascii_alphanumeric() || b == b'_' {
                    name.push(b as char);
                    k += 1;
                } else {
                    break;
                }
            }
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
            i = k;
        } else {
            i += 1;
        }
    }
    out
}

fn candidate_filenames(crate_name: &str) -> Vec<String> {
    let kebab = crate_name.replace('_', "-");
    vec![
        format!("{kebab}.rs"),
        format!("{crate_name}.rs"),
    ]
}

/// XNOR popcount スキャンで needle と完全一致する位置を全列挙
fn xnor_find_all(src: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let nl = needle.len();
    let full = nl * 8;
    if src.len() < nl {
        return out;
    }
    let mut i = 0usize;
    while i + nl <= src.len() {
        let mut s = 0usize;
        for j in 0..nl {
            s += (!(src[i + j] ^ needle[j])).count_ones() as usize;
        }
        if s == full {
            out.push(i);
            i += nl;
        } else {
            i += 1;
        }
    }
    out
}

fn synthesize_stub_from_source(crate_name: &str, source: &str) -> String {
    let bytes = source.as_bytes();
    let mut stub = String::new();
    stub.push_str(&format!("// auto-synthesized stub for `{crate_name}`\n"));
    stub.push_str(&format!("#![crate_name = \"{crate_name}\"]\n"));
    let mut emitted = 0usize;
    let mut hits: Vec<usize> = Vec::new();
    for needle in &[
        &b"pub struct "[..],
        &b"pub fn "[..],
        &b"pub use "[..],
        &b"pub enum "[..],
        &b"pub trait "[..],
        &b"pub type "[..],
        &b"pub const "[..],
    ] {
        for h in xnor_find_all(bytes, needle) {
            // 行頭限定: 直前が改行 or ファイル先頭、ただしインデント許容のため遡って空白スキップ
            let mut p = h;
            while p > 0 {
                let c = bytes[p - 1];
                if c == b' ' || c == b'\t' {
                    p -= 1;
                } else {
                    break;
                }
            }
            if p == 0 || bytes[p - 1] == b'\n' {
                hits.push(h);
            }
        }
    }
    hits.sort();
    hits.dedup();
    for h in hits {
        // 行末まで取り出す
        let mut e = h;
        while e < bytes.len() && bytes[e] != b'\n' {
            e += 1;
        }
        if let Ok(line) = std::str::from_utf8(&bytes[h..e]) {
            stub.push_str(line);
            stub.push('\n');
            emitted += 1;
        }
    }
    stub.push_str(&format!("// emitted_pub_items={emitted}\n"));
    stub
}

fn fallback_stub(crate_name: &str) -> String {
    format!(
        "// auto-synthesized FALLBACK stub for `{crate_name}` (no source resolved)\n#![crate_name = \"{crate_name}\"]\npub struct {pascal};\n",
        crate_name = crate_name,
        pascal = pascal_case(crate_name)
    )
}

fn pascal_case(s: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for c in s.chars() {
        if c == '_' || c == '-' {
            up = true;
            continue;
        }
        if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    if out.is_empty() {
        out.push_str("Stub");
    }
    out
}

fn auto_stub_for(crate_name: &str, search_dirs: &[&str]) -> (String, String, bool) {
    let candidates = candidate_filenames(crate_name);
    for dir in search_dirs {
        for fname in &candidates {
            let p = format!("{dir}/{fname}");
            if Path::new(&p).is_file() {
                if let Ok(src) = fs::read_to_string(&p) {
                    return (p, synthesize_stub_from_source(crate_name, &src), true);
                }
            }
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    for fname in &candidates {
                        let pp = p.join(fname);
                        if pp.is_file() {
                            if let Ok(src) = fs::read_to_string(&pp) {
                                return (
                                    pp.display().to_string(),
                                    synthesize_stub_from_source(crate_name, &src),
                                    true,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    (
        String::from("FALLBACK"),
        fallback_stub(crate_name),
        false,
    )
}

#[allow(dead_code)]

fn main() {
    register_all_fonts();
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(PROOF).unwrap();

    // ── 1. スペクトルと真の Δ ──────────────────────────────────────
    let mut delta_series: Vec<(String, Vec<u64>)> = Vec::new();
    let mut per_target_summary = String::new();
    let mut delta_total: BTreeMap<&str, u64> = BTreeMap::new();
    let mut chunk_repair: Vec<(String, Vec<(usize, u64)>, Vec<(usize, u64)>)> = Vec::new(); // name, spectrum_order, idf2_order
    let mut trajectories: Vec<(String, Vec<u64>, Vec<u64>)> = Vec::new(); // name, traj_spec, traj_idf2

    for &name in TARGETS {
        let bbytes = read_required(&format!("{DATASET}/{name}.rs"));
        let gbytes = read_required(&format!("{GOLD}/{name}.rs"));
        let bw = to_u64_words(&bbytes);
        let gw = to_u64_words(&gbytes);
        let sb = xnor_spectrum(&bw, KMAX);
        let sg = xnor_spectrum(&gw, KMAX);
        let delta: Vec<u64> = sb.iter().zip(sg.iter()).map(|(a, b)| a.abs_diff(*b)).collect();
        let dsum: u64 = delta.iter().sum();
        delta_total.insert(name, dsum);

        fs::write(
            format!("{OUT}/spectrum_buggy_{name}.txt"),
            sb.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n"),
        )
        .unwrap();
        fs::write(
            format!("{OUT}/spectrum_gold_{name}.txt"),
            sg.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n"),
        )
        .unwrap();
        fs::write(
            format!("{OUT}/delta_{name}.txt"),
            delta.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n"),
        )
        .unwrap();

        per_target_summary.push_str(&format!(
            "- {name}: |W_b|={} bytes, |W_g|={} bytes, KMAX={KMAX}, Σ|ΔA[k]|={}\n",
            bbytes.len(),
            gbytes.len(),
            dsum
        ));
        delta_series.push((name.to_string(), delta));

        // 真の greedy steepest descent (毎ステップ post-application L1 で最良を選ぶ)
        let (order_spec, traj_spec) = greedy_steepest_descent(&bw, &gw, CHUNKS, KMAX);
        let spec_mags: Vec<(usize, u64)> = order_spec
            .iter()
            .enumerate()
            .map(|(rank, &c)| {
                let drop = traj_spec[rank].saturating_sub(traj_spec[rank + 1]);
                (c, drop)
            })
            .collect();

        // IDF² 順
        let idf2 = chunk_idf2_scores(&bbytes, CHUNKS);
        let mut idf2_mags: Vec<(usize, u64)> = idf2.iter().enumerate().map(|(c, &v)| (c, v)).collect();
        idf2_mags.sort_by(|a, b| b.1.cmp(&a.1));
        let order_idf2: Vec<usize> = idf2_mags.iter().map(|(c, _)| *c).collect();
        let traj_idf2 = apply_chunks_in_order(&bw, &gw, &order_idf2, CHUNKS, KMAX);

        chunk_repair.push((name.to_string(), spec_mags, idf2_mags));
        trajectories.push((name.to_string(), traj_spec, traj_idf2));
    }

    // ── 2. spectrum_delta.png ──
    plot_lines_titled(
        &format!("{OUT}/spectrum_delta.png"),
        &delta_series,
        1100,
        560,
        "E80: XNOR 巡回スペクトルの差分 |A_buggy[k] − A_gold[k]|",
        "巡回シフト k (cyclic shift, 0..=512)",
        "差分 |ΔA[k]| (popcount)",
        None,
    );

    // ── 5. 修復軌跡 PNG (spectrum-steepest vs IDF²) ──
    for (name, traj_spec, traj_idf2) in &trajectories {
        let series = vec![
            (
                "spectrum-steepest 順 (L1 最急降下)".to_string(),
                traj_spec.clone(),
            ),
            (
                "IDF² 降順 (nibble 重要度)".to_string(),
                traj_idf2.clone(),
            ),
        ];
        plot_lines_titled(
            &format!("{OUT}/repair_{name}.png"),
            &series,
            1000,
            520,
            &format!("E80: チャンク修復軌跡 ({name}) — L1(spectrum, gold)"),
            "適用ステップ (チャンク数)",
            "L1 距離 Σ|A_cur[k] − A_gold[k]|",
            None,
        );
    }
    // 代表軌跡を repair_spectrum.png に
    // 仕様: repair_spectrum.png は type-ascription をカノニカル比較対象とする
    let canonical = "type-ascription";
    if let Some((_, ts, ti)) = trajectories.iter().find(|(n, _, _)| n == canonical) {
        let series = vec![
            (
                "spectrum-steepest 順 (L1 最急降下)".to_string(),
                ts.clone(),
            ),
            ("IDF² 降順 (nibble 重要度)".to_string(), ti.clone()),
        ];
        plot_lines_titled(
            &format!("{OUT}/repair_spectrum.png"),
            &series,
            1000,
            520,
            "E80: 代表修復軌跡 — type-ascription (カノニカル比較)",
            "適用ステップ (チャンク数)",
            "L1 距離 Σ|A_cur[k] − A_gold[k]|",
            None,
        );
    } else {
        panic!("canonical target {canonical} missing in trajectories");
    }
    let _ = &delta_total;

    // 修復順序ログ (spec / idf2 両方)
    let mut repair_txt = String::new();
    for (name, spec, idf2) in &chunk_repair {
        repair_txt.push_str(&format!("# {name} — spectrum-steepest order\n"));
        for (rank, (chunk, mag)) in spec.iter().enumerate() {
            repair_txt.push_str(&format!("rank{rank}\tchunk{chunk}\t{mag}\n"));
        }
        repair_txt.push_str(&format!("# {name} — idf2 order\n"));
        for (rank, (chunk, mag)) in idf2.iter().enumerate() {
            repair_txt.push_str(&format!("rank{rank}\tchunk{chunk}\t{mag}\n"));
        }
    }
    fs::write(format!("{OUT}/repair_order.txt"), repair_txt).unwrap();

    // 軌跡 txt
    let mut traj_txt = String::new();
    for (name, ts, ti) in &trajectories {
        traj_txt.push_str(&format!("# {name}\n"));
        traj_txt.push_str("step\tL1_spec\tL1_idf2\n");
        for i in 0..ts.len().max(ti.len()) {
            let s = ts.get(i).copied().unwrap_or(0);
            let d = ti.get(i).copied().unwrap_or(0);
            traj_txt.push_str(&format!("{i}\t{s}\t{d}\n"));
        }
    }
    fs::write(format!("{OUT}/repair_trajectory.txt"), traj_txt).unwrap();

    // ── 3. 5 ターゲット限定 fn main() XNOR alignment + 種別判定 ──
    let needle = b"fn main()";
    let mut score_values = Vec::new();
    let mut classify_txt = String::from("# target\tscore\tthreshold\tkind\n");
    let thresh = (needle.len() * 8 * 85) as u64 / 100;
    for &name in TARGETS {
        let src = read_required(&format!("{DATASET}/{name}.rs"));
        let s = align_score(&src, needle);
        let kind = classify_kind(s, needle.len());
        classify_txt.push_str(&format!("{name}\t{s}\t{thresh}\t{kind}\n"));
        score_values.push(s as u64);
    }
    fs::write(format!("{OUT}/codetype_auto.txt"), classify_txt).unwrap();
    let target_labels: Vec<String> = TARGETS.iter().map(|s| s.to_string()).collect();
    plot_bars_titled(
        &format!("{OUT}/alignment_main.png"),
        &score_values,
        &BLUE,
        Some(thresh),
        "E80: 「fn main()」XNOR popcount アライメント (バイナリ判定)",
        "対象ファイル",
        "XNOR popcount スコア (max = 9 byte × 8 bit = 72)",
        Some(&target_labels),
        "整列スコア (高いほど fn main() に近い)",
        &format!("判定閾値 = {} (満点の85%)", thresh),
    );

    // ── 4. extern crate XNOR 検出 + スタブ合成 (フォールバック付) ──
    let mut extern_log = String::new();
    for &name in TARGETS {
        let src_bytes = read_required(&format!("{DATASET}/{name}.rs"));
        let externs = detect_externs_xnor(&src_bytes);
        if externs.is_empty() {
            extern_log.push_str(&format!("# {name}: no extern crate\n"));
            continue;
        }
        extern_log.push_str(&format!("# {name}: externs={externs:?}\n"));
        for ec in &externs {
            let (src_path, stub, resolved) = auto_stub_for(ec, &[AUX, CORPUS, DATASET]);
            let stub_path = format!("{OUT}/stub_{name}_{ec}.rs");
            fs::write(&stub_path, &stub).unwrap();
            let n_pub = stub.matches("\npub ").count();
            extern_log.push_str(&format!(
                "  {ec}: source={src_path}, stub={stub_path}, pub_items={n_pub}, resolved={resolved}\n"
            ));
        }
    }
    fs::write(format!("{OUT}/extern_auto.txt"), extern_log).unwrap();

    // ── 6. NAND 完全性背理法証明 ──
    // proof/nand_completeness_proof.md は単一ソース (リポジトリにコミット済み)。
    // 存在を fail-loud で検証するのみで、コードからは生成しない。
    let proof_path = format!("{PROOF}/nand_completeness_proof.md");
    if !Path::new(&proof_path).is_file() {
        panic!("required proof missing: {proof_path}");
    }

    // ── 7. result.md ──
    let mut md = String::new();
    md.push_str("# E80 results\n\n");
    md.push_str("## Per-target Δ summary (KMAX=512)\n");
    md.push_str(&per_target_summary);
    md.push_str("\n## Spectrum-steepest top chunks per target\n");
    for (name, spec, _idf2) in &chunk_repair {
        md.push_str(&format!("- {name}: "));
        let top: Vec<String> = spec.iter().take(4).map(|(c, m)| format!("c{c}({m})")).collect();
        md.push_str(&top.join(", "));
        md.push('\n');
    }
    md.push_str("\n## Repair trajectory L1(end) — spectrum vs idf2\n");
    for (name, ts, ti) in &trajectories {
        let s_end = ts.last().copied().unwrap_or(0);
        let d_end = ti.last().copied().unwrap_or(0);
        let s_start = ts.first().copied().unwrap_or(0);
        md.push_str(&format!(
            "- {name}: start={s_start}, end_spec={s_end}, end_idf2={d_end}\n"
        ));
    }
    md.push_str("\n## Canonical repair comparison\n");
    md.push_str("- repair_spectrum.png は仕様により type-ascription をカノニカル比較対象とする\n");
    md.push_str("  (spec_steepest vs idf2 の 17 ステップ軌跡)\n");
    md.push_str("\n## Artifacts\n");
    md.push_str("- spectrum_delta.png\n- alignment_main.png\n- codetype_auto.txt\n");
    md.push_str("- extern_auto.txt + stub_*.rs\n");
    md.push_str("- repair_spectrum.png (type-ascription, canonical) + repair_<target>.png (per-target)\n");
    md.push_str("- repair_order.txt + repair_trajectory.txt\n- delta_*.txt / spectrum_*.txt\n");
    md.push_str("- ../proof/nand_completeness_proof.md\n");
    fs::write(format!("{OUT}/result.md"), md).unwrap();
}
