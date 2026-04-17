//! E80: XNOR 巡回自己相関スペクトル + NAND 完全性背理法証明
//! 純粋に XNOR / shift / popcount / cyclic modular のみ。
//! 必須入力の読み失敗は loud panic、silent fallback 禁止。

use plotters::prelude::*;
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

const KMAX: usize = 256;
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

/// チャンク別 XNOR スペクトル寄与
fn chunk_spectrum_contributions(words: &[u64], kmax: usize, chunks: usize) -> Vec<Vec<u64>> {
    let n = words.len();
    let cs = n.div_ceil(chunks).max(1);
    let mut out = vec![vec![0u64; kmax + 1]; chunks];
    for c in 0..chunks {
        let lo = c * cs;
        let hi = ((c + 1) * cs).min(n);
        if lo >= hi {
            continue;
        }
        for k in 0..=kmax {
            let mut acc = 0u64;
            for i in lo..hi {
                let j = (i + k) % n;
                acc += (!(words[i] ^ words[j])).count_ones() as u64;
            }
            out[c][k] = acc;
        }
    }
    out
}

fn plot_spectrum_delta(path: &str, series: &[(String, Vec<u64>)]) {
    let backend = SVGBackend::new(path, (1100, 560)).into_drawing_area();
    backend.fill(&WHITE).unwrap();
    let max_y = series
        .iter()
        .flat_map(|(_, v)| v.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_x = series.first().map(|(_, v)| v.len()).unwrap_or(1);
    let mut chart = ChartBuilder::on(&backend)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..max_x, 0f64..max_y * 1.05)
        .unwrap();
    chart.configure_mesh().disable_mesh().disable_axes().draw().unwrap();
    let colors: [&RGBColor; 5] = [&RED, &BLUE, &GREEN, &MAGENTA, &BLACK];
    for (i, (_, v)) in series.iter().enumerate() {
        let c = colors[i % colors.len()];
        chart
            .draw_series(LineSeries::new(
                v.iter().enumerate().map(|(x, &y)| (x, y as f64)),
                c,
            ))
            .unwrap();
    }
}

fn plot_alignment_main(path: &str, scores: &[(String, usize, usize)]) {
    let backend = SVGBackend::new(path, (900, 480)).into_drawing_area();
    backend.fill(&WHITE).unwrap();
    let max_y = scores.iter().map(|x| x.1).max().unwrap_or(1).max(1) as f64;
    let mut chart = ChartBuilder::on(&backend)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0..scores.len(), 0f64..max_y * 1.1)
        .unwrap();
    chart.configure_mesh().disable_mesh().disable_axes().draw().unwrap();
    chart
        .draw_series(scores.iter().enumerate().map(|(i, (_, s, _))| {
            Rectangle::new([(i, 0f64), (i + 1, *s as f64)], BLUE.mix(0.6).filled())
        }))
        .unwrap();
    // 閾値線
    if let Some((_, _, t)) = scores.first() {
        let thresh = *t as f64;
        chart
            .draw_series(LineSeries::new(
                (0..=scores.len()).map(|i| (i, thresh)),
                RED.stroke_width(2),
            ))
            .unwrap();
    }
}

fn plot_repair_spectrum(path: &str, _name: &str, ranking: &[(usize, u64)]) {
    let backend = SVGBackend::new(path, (1000, 520)).into_drawing_area();
    backend.fill(&WHITE).unwrap();
    let max_y = ranking.iter().map(|x| x.1).max().unwrap_or(1).max(1) as f64;
    let mut chart = ChartBuilder::on(&backend)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0..ranking.len(), 0f64..max_y * 1.1)
        .unwrap();
    chart.configure_mesh().disable_mesh().disable_axes().draw().unwrap();
    chart
        .draw_series(ranking.iter().enumerate().map(|(i, (_chunk, mag))| {
            Rectangle::new([(i, 0f64), (i + 1, *mag as f64)], RED.mix(0.7).filled())
        }))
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
    // 閾値: needle_len * 8 bit * 0.85
    let thresh = (needle_len * 8 * 85) / 100;
    if score >= thresh {
        "binary"
    } else {
        "lib"
    }
}

/// extern crate 名抽出: "extern crate X" / "extern crate X as Y"
fn detect_externs(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in src.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("extern crate ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// crate 名 (snake_case) → 候補ファイル名 (kebab-case .rs)
fn candidate_filenames(crate_name: &str) -> Vec<String> {
    let kebab = crate_name.replace('_', "-");
    vec![
        format!("{kebab}.rs"),
        format!("{crate_name}.rs"),
        format!("{kebab}.lib.rs"),
    ]
}

/// pub item (struct/fn) のシグネチャ抽出 → 最小スタブ生成
fn synthesize_stub_from_source(crate_name: &str, source: &str) -> String {
    let mut stub = String::new();
    stub.push_str(&format!("// auto-synthesized stub for `{crate_name}`\n"));
    stub.push_str(&format!("#![crate_name = \"{crate_name}\"]\n"));
    let mut emitted = 0usize;
    for line in source.lines() {
        let t = line.trim_start();
        if t.starts_with("pub struct ")
            || t.starts_with("pub fn ")
            || t.starts_with("pub use ")
            || t.starts_with("pub enum ")
            || t.starts_with("pub trait ")
            || t.starts_with("pub type ")
            || t.starts_with("pub const ")
        {
            stub.push_str(line);
            stub.push('\n');
            emitted += 1;
        }
    }
    stub.push_str(&format!("// emitted_pub_items={emitted}\n"));
    stub
}

/// 自動 stub 生成: extern crate 名 → 候補ファイル探索 → pub item 抽出
fn auto_stub_for(crate_name: &str, search_dirs: &[&str]) -> Option<(String, String)> {
    let candidates = candidate_filenames(crate_name);
    for dir in search_dirs {
        for fname in &candidates {
            let p = format!("{dir}/{fname}");
            if Path::new(&p).is_file() {
                if let Ok(src) = fs::read_to_string(&p) {
                    return Some((p, synthesize_stub_from_source(crate_name, &src)));
                }
            }
        }
        // 再帰的に1階層下も探す
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    for fname in &candidates {
                        let pp = p.join(fname);
                        if pp.is_file() {
                            if let Ok(src) = fs::read_to_string(&pp) {
                                return Some((
                                    pp.display().to_string(),
                                    synthesize_stub_from_source(crate_name, &src),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn write_proof() {
    let proof = r#"# E80 NAND完全性背理法 — 構成的証明

XNOR 巡回自己相関スペクトル A[k] = Σ_i popcount(NOT(W[i] XOR W[(i+k) mod n])) を構成する
全ての演算が NAND の有限合成へ還元できることを示し、それを用いて
「A[k] を計算する NAND 回路は存在する」を背理法で締める。
さらに局在性 (C1) と判別性 (C2) を構成的に展開する。

---

## 補題 L1 — NAND の機能的完全性 (構成的)

NOT, AND, OR, XOR を NAND ゲートのみで明示的に構成する。

- **NOT(a)** = NAND(a, a)
  真理値表: NAND(0,0)=1, NAND(1,1)=0 ⇒ NOT 一致。

- **AND(a, b)** = NAND(NAND(a, b), NAND(a, b)) = NOT(NAND(a, b))
  NAND(a,b) = NOT(AND(a,b)) なので二重反転で AND を回復。

- **OR(a, b)** = NAND(NAND(a, a), NAND(b, b)) = NAND(NOT a, NOT b)
  ド・モルガン: NOT(NOT a AND NOT b) = a OR b。

- **XOR(a, b)** = NAND(NAND(a, NAND(a,b)), NAND(b, NAND(a,b)))
  検証: a=0,b=0 → NAND(a,b)=1, NAND(0,1)=1, NAND(0,1)=1, NAND(1,1)=0 ✓
        a=0,b=1 → NAND(a,b)=1, NAND(0,1)=1, NAND(1,1)=0, NAND(1,0)=1 ✓
        a=1,b=0 → 対称で 1 ✓
        a=1,b=1 → NAND(a,b)=0, NAND(1,0)=1, NAND(1,0)=1, NAND(1,1)=0 ✓

したがって {NOT, AND, OR, XOR} ⊂ ⟨NAND⟩。
∎ L1

---

## 補題 L2 — XNOR の NAND 還元

XNOR(a, b) = NOT(XOR(a, b)) であり、L1 で XOR と NOT が NAND 化されているから、
XNOR(a, b) = NAND(XOR(a, b), XOR(a, b))
ここで XOR(a, b) は L1 で示した 4 個の NAND ゲートで実現できる。
よって XNOR は 5 個の NAND ゲートで実現される。
∎ L2

---

## 補題 L3 — cyclic shift の NAND 還元

n ビットレジスタ W[0..n] の cyclic shift by k は写像 σ_k: i ↦ (i+k) mod n である。
これは値の演算ではなく配線 (wire permutation) で実現でき、NAND ゲートを 0 個用いる。
ただし「cycle modular の選択」を NAND 回路として明示するなら、
インデックス比較器 (i+k < n ? i+k : i+k-n) を以下の形で構成する:

- 二進加算: i + k は半加算器 (HA = XOR + AND) を桁上げ伝搬で連結。
  HA は L1 で全て NAND 化済み。
- 比較 (i+k < n): 減算器 + 最上位桁の符号ビット参照。減算器は加算器 + NOT。
- 多重化 (mux): mux(s, x, y) = OR(AND(NOT s, x), AND(s, y))。L1 で全て NAND 化済み。

したがって cyclic shift は有限個の NAND ゲートで実現される。
∎ L3

---

## 補題 L4 — popcount の NAND 還元

w 個のビット b_1, ..., b_w の popcount は半加算器の二分木 (Wallace tree) で実現できる:

- 段 0: w 本のビット線
- 段 t: 2 本ずつ HA(x, y) = (XOR(x,y), AND(x,y)) で合流させ、桁上げを次段の同位置へ繰り上げ
- 全段 ⌈log2 w⌉ で打ち止め

各 HA は XOR + AND であり L1 で NAND 化される。
したがって popcount は O(w) 個の NAND ゲートで実現される。
∎ L4

---

## 定理 T1 — A[k] を計算する NAND 回路の存在 (背理法)

**仮定 (¬T1):** A[k] = Σ_i popcount(NOT(W[i] XOR W[(i+k) mod n])) を計算する有限 NAND 回路は存在しない。

**展開:**
- L3 により W[(i+k) mod n] の取り出しは NAND 回路で実現可能。
- L1 (XOR) により W[i] XOR W[(i+k) mod n] は NAND 回路で実現可能。
- L1 (NOT) により NOT(...) は NAND 回路で実現可能。
- L4 により popcount(...) は NAND 回路で実現可能。
- 多項加算 Σ_i は HA の連結で NAND 化されるから (L1)、総和も NAND 回路で実現可能。

これら有限個の NAND サブ回路を合成すれば A[k] 全体を計算する有限 NAND 回路が構成される。
これは仮定 ¬T1 と矛盾する。

**結論:** A[k] を計算する有限 NAND 回路は存在する。
∎ T1

---

## 系 C1 — 運命不変性 (局在性)

入力ビット列 W が固定されれば、A[k] は各 k に対して決定論的な値を取る (T1 の構成は純関数的だから)。
したがって ΔA[k] = |A_buggy[k] - A_gold[k]| は (W_buggy, W_gold) のみで決まる不変量である。
特に W_buggy が W_gold とチャンク c のみで異なるとき、

  ΔA[k] = | Σ_{i∈c} popcount(...) − Σ_{i∈c} popcount(...) |

は寄与がチャンク c に局在する (他チャンクの寄与は同一でキャンセル)。
よって ΔA[k] のピーク位置は欠落/差分位置を保持する。
∎ C1

---

## 系 C2 — ビット分布の判別性

コード種別 (binary / lib / extern-dep) ごとに

- binary: `fn main()` パターンが必ず存在 → 該当バイト列の XNOR 自己一致が高い
- lib: `fn main()` 不在 → 自己一致が閾値未満
- extern-dep: `extern crate` プレフィックス出現 → 自己一致のサブピークが存在

ゆえに |bit-1 / bit-0| の偏りと A[k] のピーク位置の組で 3 種は分離可能である。
T1 と L1〜L4 から、この判別を行う有限 NAND 回路 (パターンマッチ + 閾値判定) も構成可能。
∎ C2

---

## 結論

全証明は構成的であり、各補題は実際の NAND ゲート列 (NOT/AND/OR/XOR/HA/mux) を提示している。
ハイパーパラメータ・実数・対数・指数フィットを一切用いない。
"#;
    fs::write(format!("{PROOF}/nand_completeness_proof.md"), proof).unwrap();
}

fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(PROOF).unwrap();

    // ── 1. スペクトルと真の Δ ──────────────────────────────────────
    let mut delta_series: Vec<(String, Vec<u64>)> = Vec::new();
    let mut per_target_summary = String::new();
    let mut delta_total: BTreeMap<&str, u64> = BTreeMap::new();
    let mut chunk_repair: Vec<(String, Vec<(usize, u64)>)> = Vec::new();

    for &name in TARGETS {
        let buggy_path = format!("{DATASET}/{name}.rs");
        let gold_path = format!("{GOLD}/{name}.rs");
        let bbytes = read_required(&buggy_path);
        let gbytes = read_required(&gold_path);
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
            "- {name}: |W_b|={} bytes, |W_g|={} bytes, Σ|ΔA[k]|={}\n",
            bbytes.len(),
            gbytes.len(),
            dsum
        ));
        delta_series.push((name.to_string(), delta));

        // ── 5. spectrum-steepest-descent repair ordering ──
        let bchunks = chunk_spectrum_contributions(&bw, KMAX, CHUNKS);
        let gchunks = chunk_spectrum_contributions(&gw, KMAX, CHUNKS);
        let mut mags: Vec<(usize, u64)> = (0..CHUNKS)
            .map(|c| {
                let m: u64 = (0..=KMAX).map(|k| bchunks[c][k].abs_diff(gchunks[c][k])).sum();
                (c, m)
            })
            .collect();
        mags.sort_by(|a, b| b.1.cmp(&a.1));
        chunk_repair.push((name.to_string(), mags));
    }

    plot_spectrum_delta(&format!("{OUT}/spectrum_delta.png"), &delta_series);

    // 各ターゲットの修復順序
    for (name, ranking) in &chunk_repair {
        plot_repair_spectrum(&format!("{OUT}/repair_{name}.png"), name, ranking);
    }
    // 代表として最も Δ の大きいターゲットを repair_spectrum.png に出す
    if let Some((best_name, _)) = delta_total.iter().max_by_key(|(_, v)| **v) {
        if let Some((_, ranking)) = chunk_repair.iter().find(|(n, _)| n == *best_name) {
            plot_repair_spectrum(&format!("{OUT}/repair_spectrum.png"), best_name, ranking);
        }
    }

    let mut repair_txt = String::new();
    for (name, ranking) in &chunk_repair {
        repair_txt.push_str(&format!("# {name}\n"));
        for (rank, (chunk, mag)) in ranking.iter().enumerate() {
            repair_txt.push_str(&format!("rank{rank}\tchunk{chunk}\t{mag}\n"));
        }
    }
    fs::write(format!("{OUT}/repair_order.txt"), repair_txt).unwrap();

    // ── 3. 5 ターゲット限定の fn main() XNOR alignment + コード種別判定 ──
    let needle = b"fn main()";
    let mut scores: Vec<(String, usize, usize)> = Vec::new();
    let mut classify_txt = String::from("# target\tscore\tthreshold\tkind\n");
    for &name in TARGETS {
        let src = read_required(&format!("{DATASET}/{name}.rs"));
        let s = align_score(&src, needle);
        let kind = classify_kind(s, needle.len());
        let thresh = (needle.len() * 8 * 85) / 100;
        classify_txt.push_str(&format!("{name}\t{s}\t{thresh}\t{kind}\n"));
        scores.push((name.to_string(), s, thresh));
    }
    fs::write(format!("{OUT}/codetype_auto.txt"), classify_txt).unwrap();
    plot_alignment_main(&format!("{OUT}/alignment_main.png"), &scores);

    // ── 4. extern crate 自動検出 + スタブ合成 ──
    let mut extern_log = String::new();
    for &name in TARGETS {
        let src_path = format!("{DATASET}/{name}.rs");
        let src = String::from_utf8_lossy(&read_required(&src_path)).to_string();
        let externs = detect_externs(&src);
        if externs.is_empty() {
            extern_log.push_str(&format!("# {name}: no extern crate\n"));
            continue;
        }
        extern_log.push_str(&format!("# {name}: externs={externs:?}\n"));
        for ec in &externs {
            match auto_stub_for(ec, &[AUX, CORPUS, DATASET]) {
                Some((src_path, stub)) => {
                    let stub_path = format!("{OUT}/stub_{name}_{ec}.rs");
                    fs::write(&stub_path, &stub).unwrap();
                    let n_pub = stub.matches("\npub ").count();
                    extern_log.push_str(&format!(
                        "  {ec}: source={src_path}, stub={stub_path}, pub_items={n_pub}\n"
                    ));
                }
                None => {
                    extern_log.push_str(&format!("  {ec}: NOT_FOUND in [AUX, CORPUS, DATASET]\n"));
                }
            }
        }
    }
    fs::write(format!("{OUT}/extern_auto.txt"), extern_log).unwrap();

    // ── 6. NAND 完全性背理法証明 ──
    write_proof();

    // ── 7. result.md ──
    let mut md = String::new();
    md.push_str("# E80 results\n\n");
    md.push_str("## Per-target Δ summary\n");
    md.push_str(&per_target_summary);
    md.push_str("\n## Repair order (top chunks per target)\n");
    for (name, ranking) in &chunk_repair {
        md.push_str(&format!("- {name}: "));
        let top: Vec<String> = ranking
            .iter()
            .take(4)
            .map(|(c, m)| format!("c{c}({m})"))
            .collect();
        md.push_str(&top.join(", "));
        md.push('\n');
    }
    md.push_str("\n## Artifacts\n");
    md.push_str("- spectrum_delta.png\n- alignment_main.png\n- codetype_auto.txt\n");
    md.push_str("- extern_auto.txt\n- repair_spectrum.png\n- repair_*.png (per target)\n");
    md.push_str("- repair_order.txt\n- delta_*.txt / spectrum_*_*.txt\n");
    md.push_str("- ../proof/nand_completeness_proof.md\n");
    fs::write(format!("{OUT}/result.md"), md).unwrap();
}
