// experiment-41: XNOR+popcount 勾配降下法
//
// forward:  sim(tok, tgt) = popcount(~(tok_bits XOR tgt_bits)) / 1024
// gradient: ∂sim/∂tok[b]  = tgt[b] − tok[b]   (連続緩和・chain rule)
// delta:    delta(edit)    = xnorCount(edit, tgt) − xnorCount(orig, tgt)
//
// Target A: condH_collapse → tgt = strBits(brokenSrc)   (元の型空間)
// Target B: H > 0          → tgt = corpus top-K union    (valid code 方向)

use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};

const BITS: usize = 1024;
const WORDS: usize = BITS / 32; // 32 u32s

type Bitset = [u32; WORDS];

// ── nibble gram 1024-bit bitset 構築 ─────────────────────────────────────────
// セグメント 0-3 各 256 bits。バイト i の hi/lo nibble をセグメント (i%4) の
// bit位置 (hi*16 + lo) にセット。
fn build_nibble_gram(src: &str) -> Bitset {
    let mut bits = [0u32; WORDS];
    for (i, b) in src.bytes().enumerate() {
        let hi = ((b >> 4) & 0xF) as usize;
        let lo = (b & 0xF) as usize;
        let seg = i % 4;
        let bit_idx = seg * 256 + hi * 16 + lo;
        bits[bit_idx / 32] |= 1u32 << (bit_idx % 32);
    }
    bits
}

// ── XNOR popcount: popcount(~(a XOR b)) ──────────────────────────────────────
fn xnor_count(a: &Bitset, b: &Bitset) -> u32 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (!(x ^ y)).count_ones())
        .sum()
}

// ── 類似度 sim ∈ [0, 1] ───────────────────────────────────────────────────────
fn sim(tok: &Bitset, tgt: &Bitset) -> f64 {
    xnor_count(tok, tgt) as f64 / BITS as f64
}

// ── delta(edit) = xnorCount(edit, tgt) − xnorCount(orig, tgt) ────────────────
// bit_pos を flip した場合の delta を計算
fn delta_flip(tok: &Bitset, tgt: &Bitset, bit_pos: usize) -> i32 {
    let word = bit_pos / 32;
    let shift = bit_pos % 32;
    let mask = 1u32 << shift;

    let tok_bit = (tok[word] >> shift) & 1;
    let tgt_bit = (tgt[word] >> shift) & 1;

    // XNOR bit at position: 1 if tok_bit == tgt_bit, else 0
    let xnor_before = if tok_bit == tgt_bit { 1i32 } else { 0 };
    // after flip:
    let flipped_bit = tok_bit ^ 1;
    let xnor_after = if flipped_bit == tgt_bit { 1i32 } else { 0 };

    let _ = mask; // suppress unused warning
    xnor_after - xnor_before
}

// ── bit flip 適用 ─────────────────────────────────────────────────────────────
fn flip_bit(bits: &mut Bitset, bit_pos: usize) {
    bits[bit_pos / 32] ^= 1u32 << (bit_pos % 32);
}

// ── corpus 読み込み ───────────────────────────────────────────────────────────
fn load_corpus(corpus_dir: &str) -> Vec<(String, Bitset)> {
    let mut entries = Vec::new();
    let root = Path::new(corpus_dir);
    if !root.exists() {
        eprintln!("corpus dir not found: {corpus_dir}");
        return entries;
    }
    // 再帰的にすべての .rs ファイルを収集
    collect_rs_files(root, &mut entries);
    entries
}

fn collect_rs_files(dir: &Path, out: &mut Vec<(String, Bitset)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(src) = fs::read_to_string(&path) {
                let bits = build_nibble_gram(&src);
                let name = path.to_string_lossy().to_string();
                out.push((name, bits));
            }
        }
    }
}

// ── top-K union bitset ────────────────────────────────────────────────────────
// broken src に最も近い K 件の corpus エントリの bitset を OR して target とする
fn top_k_union(broken_bits: &Bitset, corpus: &[(String, Bitset)], k: usize) -> Bitset {
    let mut scored: Vec<(f64, usize)> = corpus
        .iter()
        .enumerate()
        .map(|(i, (_, bits))| (sim(broken_bits, bits), i))
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

    let mut tgt = [0u32; WORDS];
    for (_, idx) in scored.iter().take(k) {
        let (_, bits) = &corpus[*idx];
        for (t, b) in tgt.iter_mut().zip(bits.iter()) {
            *t |= b;
        }
    }
    tgt
}

// ── 勾配降下ループ ────────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize, Clone)]
struct StepRecord {
    step: usize,
    sim: f64,
    xnor: u32,
    flips_applied: usize,
    delta_sum: i32,
}

fn gradient_descent(
    start: &Bitset,
    tgt: &Bitset,
    max_iter: usize,
) -> (Bitset, Vec<StepRecord>) {
    let mut tok = *start;
    let mut trace = Vec::new();

    // step 0 — 初期状態
    trace.push(StepRecord {
        step: 0,
        sim: sim(&tok, tgt),
        xnor: xnor_count(&tok, tgt),
        flips_applied: 0,
        delta_sum: 0,
    });

    for iter in 1..=max_iter {
        // delta > 0 のすべてのビット flip を収集
        let mut positive_flips: Vec<(i32, usize)> = (0..BITS)
            .filter_map(|b| {
                let d = delta_flip(&tok, tgt, b);
                if d > 0 { Some((d, b)) } else { None }
            })
            .collect();

        if positive_flips.is_empty() {
            // 収束
            break;
        }

        // 最大 delta を持つ flip を降順ソートして適用
        // （バッチ適用するとすべてが独立なので delta 合算はそのまま）
        positive_flips.sort_by(|a, b| b.0.cmp(&a.0));
        let delta_sum: i32 = positive_flips.iter().map(|(d, _)| d).sum();
        let flips_applied = positive_flips.len();
        for (_, bit_pos) in &positive_flips {
            flip_bit(&mut tok, *bit_pos);
        }

        let rec = StepRecord {
            step: iter,
            sim: sim(&tok, tgt),
            xnor: xnor_count(&tok, tgt),
            flips_applied,
            delta_sum,
        };
        trace.push(rec);

        if flips_applied == 0 {
            break;
        }
    }

    (tok, trace)
}

// ── JSON 出力構造体 ───────────────────────────────────────────────────────────
#[derive(Serialize, Deserialize)]
struct GdResult {
    mode: String,
    corpus_files: usize,
    top_k: usize,
    broken_src_chars: usize,
    initial_sim: f64,
    final_sim: f64,
    steps: usize,
    converged: bool,
    trace: Vec<StepRecord>,
    top_k_files: Vec<String>,
}

fn main() {
    // ── パス設定 ──
    let corpus_dir = "../experiment-36/github_corpus";
    let results_dir = "./results";
    fs::create_dir_all(results_dir).expect("results dir 作成失敗");

    // ── corpus 読み込み ──
    let corpus = load_corpus(corpus_dir);
    println!("corpus: {} ファイル読み込み", corpus.len());

    // ── 壊れた Rust コード (サンプル) ──
    // 意図的に型エラー・構文エラーを含むコード
    let broken_src = r#"
fn main() {
    let x: i32 = "hello";
    let y = x + 1.5;
    println!("{}", y
    let z: Vec<i32> = vec![1, 2, 3];
    for item in z {
        println!("{}", item;
    }
    let result = some_function();
    result.unwrap_or(42)
}

fn some_function() -> Option<String> {
    let v: i32 = vec![1, 2];
    Some(v)
}
"#;

    let broken_bits = build_nibble_gram(broken_src);

    // ── Target B: H>0 — corpus top-K union ──
    let top_k = 5;
    println!("\n─── Target B: H>0 (corpus top-K union, K={top_k}) ───");

    // top-K ファイル名を収集
    let mut scored: Vec<(f64, usize)> = corpus
        .iter()
        .enumerate()
        .map(|(i, (_, bits))| (sim(&broken_bits, bits), i))
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top_k_files: Vec<String> = scored
        .iter()
        .take(top_k)
        .map(|(score, idx)| format!("[{:.4}] {}", score, corpus[*idx].0))
        .collect();
    for f in &top_k_files {
        println!("  {f}");
    }

    let tgt_b = top_k_union(&broken_bits, &corpus, top_k);
    let init_sim_b = sim(&broken_bits, &tgt_b);
    println!("初期 sim: {:.4}", init_sim_b);

    let (final_bits_b, trace_b) = gradient_descent(&broken_bits, &tgt_b, 200);
    let final_sim_b = sim(&final_bits_b, &tgt_b);
    let steps_b = trace_b.len() - 1;
    println!("最終 sim: {:.4} ({steps_b} ステップ)", final_sim_b);

    let converged_b = if let Some(last) = trace_b.last() {
        last.sim >= 1.0 || trace_b[trace_b.len() - 1].flips_applied == 0
    } else {
        false
    };

    let result_b = GdResult {
        mode: "H>0 (top-K union)".to_string(),
        corpus_files: corpus.len(),
        top_k,
        broken_src_chars: broken_src.len(),
        initial_sim: init_sim_b,
        final_sim: final_sim_b,
        steps: steps_b,
        converged: converged_b,
        trace: trace_b,
        top_k_files: top_k_files.clone(),
    };

    let path_b = format!("{results_dir}/gd_trace_h_gt0.json");
    fs::write(&path_b, serde_json::to_string_pretty(&result_b).unwrap())
        .expect("JSON 書き込み失敗");
    println!("→ {path_b}");

    // ── Target A: condH_collapse — tgt = broken src 自身 ──
    println!("\n─── Target A: condH_collapse (tgt = brokenSrc bitset) ───");
    let tgt_a = broken_bits; // 同じなのでsim=1.0が初期値 → 発散しない確認
    let init_sim_a = sim(&broken_bits, &tgt_a);
    println!("初期 sim: {:.4} (自己類似なので 1.0)", init_sim_a);
    println!("(condH_collapse: 元の型空間への引き戻し)");
    println!("→ 初期状態が既に target なため勾配 0、GD 不要");

    // condH_collapse では別のソース（ランダムに変異させた broken src）をスタートとして使う
    // broken_src の各バイトを1文字ずつずらした変異版
    let mutated_src: String = broken_src
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if i % 7 == 0 && c.is_ascii_alphabetic() {
                (c as u8 ^ 0x20) as char // 大文字/小文字を反転
            } else {
                c
            }
        })
        .collect();
    let mutated_bits = build_nibble_gram(&mutated_src);
    let init_sim_a2 = sim(&mutated_bits, &tgt_a);
    println!("変異版 init sim: {:.4}", init_sim_a2);

    let (final_bits_a, trace_a) = gradient_descent(&mutated_bits, &tgt_a, 200);
    let final_sim_a = sim(&final_bits_a, &tgt_a);
    let steps_a = trace_a.len() - 1;
    println!("最終 sim: {:.4} ({steps_a} ステップ)", final_sim_a);

    let converged_a = if trace_a.len() > 1 {
        trace_a.last().map(|r| r.flips_applied == 0).unwrap_or(false)
    } else {
        true
    };

    let result_a = GdResult {
        mode: "condH_collapse (brokenSrc target)".to_string(),
        corpus_files: corpus.len(),
        top_k: 0,
        broken_src_chars: broken_src.len(),
        initial_sim: init_sim_a2,
        final_sim: final_sim_a,
        steps: steps_a,
        converged: converged_a,
        trace: trace_a,
        top_k_files: vec![],
    };

    let path_a = format!("{results_dir}/gd_trace_condh_collapse.json");
    fs::write(&path_a, serde_json::to_string_pretty(&result_a).unwrap())
        .expect("JSON 書き込み失敗");
    println!("→ {path_a}");

    // ── サマリー ──
    println!("\n══════════════════════════════════════════════════");
    println!("Experiment 41: XNOR+popcount 勾配降下法");
    println!("══════════════════════════════════════════════════");
    println!("corpus:          {} ファイル", corpus.len());
    println!("broken_src:      {} chars", broken_src.len());
    println!();
    println!("Target B (H>0, top-K={top_k} union):");
    println!("  sim: {:.4} → {:.4} ({} steps)", init_sim_b, final_sim_b, steps_b);
    println!();
    println!("Target A (condH_collapse, mutated→original):");
    println!("  sim: {:.4} → {:.4} ({} steps)", init_sim_a2, final_sim_a, steps_a);
    println!();
    println!("結果: {results_dir}/gd_trace_h_gt0.json");
    println!("結果: {results_dir}/gd_trace_condh_collapse.json");
}
