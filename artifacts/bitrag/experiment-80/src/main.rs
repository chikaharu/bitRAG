use plotters::prelude::*;
use std::fs;
use std::path::Path;

const DATASET: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD: &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT: &str = "artifacts/bitrag/experiment-80/results";
const PROOF: &str = "artifacts/bitrag/experiment-80/proof";

fn walk_rs(dir: &str) -> Vec<String> {
    fn rec(p: &Path, out: &mut Vec<String>) {
        if p.is_dir() {
            let mut ents: Vec<_> = fs::read_dir(p).unwrap().filter_map(|e| e.ok()).collect();
            ents.sort_by_key(|e| e.path());
            for e in ents { rec(&e.path(), out); }
        } else if p.extension().map_or(false, |e| e == "rs") {
            out.push(fs::read_to_string(p).unwrap_or_default());
        }
    }
    let mut out = Vec::new();
    rec(Path::new(dir), &mut out);
    out
}

fn xnor_popcount_spectrum(bytes: &[u8], kmax: usize) -> Vec<u64> {
    if bytes.is_empty() { return vec![0; kmax + 1]; }
    let n = bytes.len();
    let mut out = vec![0u64; kmax + 1];
    for k in 0..=kmax {
        let mut acc = 0u64;
        for i in 0..n {
            let a = bytes[i] as u64;
            let b = bytes[(i + k) % n] as u64;
            acc += (!(a ^ b)).count_ones() as u64;
        }
        out[k] = acc;
    }
    out
}

fn align_score(hay: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || hay.len() < needle.len() { return 0; }
    let mut best = 0usize;
    for i in 0..=hay.len() - needle.len() {
        let mut s = 0usize;
        for j in 0..needle.len() {
            s += (!(hay[i + j] ^ needle[j])).count_ones() as usize;
        }
        best = best.max(s);
    }
    best
}

fn spectrum_path(name: &str) -> String { format!("{OUT}/{name}") }

fn plot_spectrum(name: &str, spectra: &[(String, Vec<u64>)]) {
    let path = spectrum_path(name);
    let root = BitMapBackend::new(&path, (1000, 520)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let max_y = spectra.iter().flat_map(|(_, v)| v.iter()).copied().max().unwrap_or(1) as f64;
    let max_x = spectra.first().map(|(_, v)| v.len()).unwrap_or(1);
    let mut chart = ChartBuilder::on(&root)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..max_x, 0f64..max_y).unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    let colors = [&RED, &BLUE, &GREEN, &MAGENTA, &CYAN, &BLACK];
    for (idx, (_, s)) in spectra.iter().enumerate() {
        chart.draw_series(LineSeries::new(s.iter().enumerate().map(|(i, &v)| (i, v as f64)), colors[idx % colors.len()])).unwrap();
    }
}

fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(PROOF).unwrap();
    let buggy = walk_rs(DATASET);
    let _gold = walk_rs(GOLD);
    let _corpus = walk_rs(CORPUS);

    let name_list = ["type-ascription", "type-check-defaults", "type-unsatisfiable", "typeid-consistency", "verbose"];
    let mut spectrum_pairs = Vec::new();
    let mut md = String::from("# E80\n\n");
    for name in name_list {
        let b = fs::read(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let g = fs::read(format!("{GOLD}/{name}.rs")).unwrap_or_default();
        let sb = xnor_popcount_spectrum(&b, 256);
        let sg = xnor_popcount_spectrum(&g, 256);
        spectrum_pairs.push((format!("{name}_buggy"), sb.clone()));
        spectrum_pairs.push((format!("{name}_gold"), sg.clone()));
        let delta: Vec<u64> = sb.iter().zip(sg.iter()).map(|(a, b)| a.abs_diff(*b)).collect();
        fs::write(format!("{OUT}/delta_{name}.txt"), delta.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
        md.push_str(&format!("- {name}: spectrum computed\n"));
    }

    plot_spectrum("spectrum_delta.png", &spectrum_pairs);

    let q = b"fn main";
    let mut align = Vec::new();
    for s in &buggy {
        align.push((s.len(), align_score(s.as_bytes(), q)));
    }
    let align_path = spectrum_path("alignment_main.png");
    let root = BitMapBackend::new(&align_path, (800, 400)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let mut chart = ChartBuilder::on(&root).margin(10).x_label_area_size(0).y_label_area_size(0).build_cartesian_2d(0usize..align.len().max(2), 0usize..(align.iter().map(|x| x.1).max().unwrap_or(1) + 1)).unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(align.iter().enumerate().map(|(i, x)| (i, x.1)), &RED)).unwrap();

    let needle = b"extern crate ";
    let mut auto = String::new();
    for s in &buggy {
        if let Some(pos) = s.as_bytes().windows(needle.len()).position(|w| w == needle) {
            auto.push_str(&format!("found extern at {pos}\n"));
        }
    }
    fs::write(format!("{OUT}/extern_auto.txt"), auto).unwrap();

    let proof = r#"# NAND完全性背理法証明

## 補題L1
NANDは機能的完全である。

## 補題L2
XNORはNANDの有限合成で表せる。

## 補題L3
cyclic shift は有限回のビット移動と選択で表現できる。

## 補題L4
popcount は有限個の加算木に分解でき、各加算木はNANDへ還元できる。

## 定理T1
A[k] を計算するNAND回路が存在しないと仮定する。
しかし L1-L4 により A[k] の各構成要素は NAND 化できる。
よって仮定は矛盾する。
したがって A[k] を計算するNAND回路は存在する。QED.
"#;
    fs::write(format!("{PROOF}/nand_completeness_proof.md"), proof).unwrap();
    fs::write(format!("{OUT}/result.md"), md).unwrap();
}
