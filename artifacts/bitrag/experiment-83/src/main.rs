//! E83: 5 ターゲットの buggy/gold + greedy 修復軌跡を実際に rustc に通し、
//! E80 の delta / L1 軌跡と突き合わせる比較表を生成する。
//!
//! 純粋に std + rustc サブプロセスのみ。silent fallback 禁止。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD: &str = "artifacts/bitrag/experiment-59/gold";
const E80_RESULTS: &str = "artifacts/bitrag/experiment-80/results";
const OUT: &str = "artifacts/bitrag/experiment-83/results";
const STEPS_DIR: &str = "artifacts/bitrag/experiment-83/results/steps";
const RUSTC_LOG: &str = "artifacts/bitrag/experiment-83/results/rustc";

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

fn read_required_str(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("required read failed: {p}: {e}"))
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

fn words_to_bytes(words: &[u64], orig_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(words.len() * 8);
    for &w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out.truncate(orig_len);
    out
}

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

fn l1_distance(a: &[u64], b: &[u64]) -> u64 {
    a.iter().zip(b.iter()).map(|(x, y)| x.abs_diff(*y)).sum()
}

fn apply_one_chunk(current: &mut [u64], gold_words: &[u64], c: usize, chunks: usize) {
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

#[derive(Debug, Clone)]
struct CompileResult {
    ok: bool,
    errors: usize,
    warnings: usize,
    log_path: String,
}

/// rustc を --crate-type lib --emit=metadata で起動 (リンクなし)。
/// stderr を保存し、`error[` / `warning:` 行を数える。
fn rustc_compile(src_path: &str, log_path: &str, target_name: &str) -> CompileResult {
    let tmp_out = format!("/tmp/e83_{}.rmeta", target_name.replace('-', "_"));
    let _ = fs::remove_file(&tmp_out);
    let output = Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--emit=metadata",
            "-A",
            "warnings",
            "-o",
            &tmp_out,
            src_path,
        ])
        .output()
        .unwrap_or_else(|e| panic!("rustc spawn failed for {src_path}: {e}"));
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let combined = format!("# exit={}\n# stdout\n{}\n# stderr\n{}\n", output.status, stdout, stderr);
    fs::write(log_path, &combined).unwrap();
    let errors = stderr
        .lines()
        .filter(|l| l.starts_with("error[") || l.starts_with("error:") || l.starts_with("error "))
        .count();
    // -A warnings 抑制下では warning は基本 0 だが、念のため
    let warnings = stderr
        .lines()
        .filter(|l| l.starts_with("warning:"))
        .count();
    CompileResult {
        ok: output.status.success(),
        errors,
        warnings,
        log_path: log_path.to_string(),
    }
}

/// E80 の repair_trajectory.txt を {target -> (L1_spec, L1_idf2) per step} に分解
fn parse_e80_trajectory(text: &str) -> BTreeMap<String, Vec<(u64, u64)>> {
    let mut out: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(rest) = l.strip_prefix('#') {
            cur = Some(rest.trim().to_string());
            out.entry(cur.clone().unwrap()).or_default();
            continue;
        }
        if l.starts_with("step") {
            continue;
        }
        let parts: Vec<&str> = l.split('\t').collect();
        if parts.len() == 3 {
            if let (Ok(s), Ok(d)) = (parts[1].parse::<u64>(), parts[2].parse::<u64>()) {
                if let Some(name) = &cur {
                    out.get_mut(name).unwrap().push((s, d));
                }
            }
        }
    }
    out
}

/// E80 の delta_<name>.txt を Σ で読む
fn read_delta_sum(name: &str) -> u64 {
    let path = format!("{E80_RESULTS}/delta_{name}.txt");
    let s = read_required_str(&path);
    s.lines()
        .filter_map(|l| l.trim().parse::<u64>().ok())
        .sum()
}

fn main() {
    fs::create_dir_all(OUT).unwrap();
    fs::create_dir_all(STEPS_DIR).unwrap();
    fs::create_dir_all(RUSTC_LOG).unwrap();

    // E80 出力を必ず読み込み
    let e80_traj = parse_e80_trajectory(&read_required_str(&format!(
        "{E80_RESULTS}/repair_trajectory.txt"
    )));

    let mut summary = String::new();
    summary.push_str("# E83 — 5 ターゲット rustc 直接コンパイル + 修復軌跡突合\n\n");
    summary.push_str(
        "rustc 1.88, `--edition 2021 --crate-type lib --emit=metadata -A warnings`\n\n",
    );

    // Phase 1: buggy / gold をそのまま rustc に通す
    let mut bg_summary = String::from("## Phase 1 — buggy / gold 直接コンパイル\n\n");
    bg_summary.push_str("| target | buggy_ok | buggy_errors | gold_ok | gold_errors | Σ\\|ΔA[k]\\| |\n");
    bg_summary.push_str("|---|---|---|---|---|---|\n");
    let mut delta_sums: BTreeMap<String, u64> = BTreeMap::new();
    let mut buggy_results: BTreeMap<String, CompileResult> = BTreeMap::new();
    let mut gold_results: BTreeMap<String, CompileResult> = BTreeMap::new();
    for &t in TARGETS {
        let buggy_path = format!("{DATASET}/{t}.rs");
        let gold_path = format!("{GOLD}/{t}.rs");
        // 存在検証 (read_required で fail-loud)
        let _ = read_required(&buggy_path);
        let _ = read_required(&gold_path);
        let br = rustc_compile(
            &buggy_path,
            &format!("{RUSTC_LOG}/buggy_{t}.log"),
            &format!("buggy_{t}"),
        );
        let gr = rustc_compile(
            &gold_path,
            &format!("{RUSTC_LOG}/gold_{t}.log"),
            &format!("gold_{t}"),
        );
        let dsum = read_delta_sum(t);
        delta_sums.insert(t.to_string(), dsum);
        bg_summary.push_str(&format!(
            "| {t} | {} | {} | {} | {} | {} |\n",
            br.ok, br.errors, gr.ok, gr.errors, dsum
        ));
        buggy_results.insert(t.to_string(), br);
        gold_results.insert(t.to_string(), gr);
    }
    summary.push_str(&bg_summary);
    summary.push('\n');

    // Phase 2: greedy 修復軌跡を rustc に通す
    let mut traj_summary = String::from("## Phase 2 — greedy steepest descent 修復軌跡 (per step)\n\n");
    traj_summary.push_str(
        "各ステップで buggy のチャンク 1 つを gold で置換し、その時点のバイト列を rustc にかける。\n",
    );
    traj_summary.push_str("step=0 は buggy 原本, step=16 は全 16 チャンク適用後。\n\n");

    let mut step_csv = String::from(
        "target\tstep\tchunk\tL1_spec_e80\tcompile_ok\trustc_errors\tbytes\thash_xor\n",
    );

    for &t in TARGETS {
        let bbytes = read_required(&format!("{DATASET}/{t}.rs"));
        let gbytes = read_required(&format!("{GOLD}/{t}.rs"));
        let bw = to_u64_words(&bbytes);
        let gw = to_u64_words(&gbytes);
        let (order, traj) = greedy_steepest_descent(&bw, &gw, CHUNKS, KMAX);
        let e80_steps = e80_traj.get(t).cloned().unwrap_or_default();

        traj_summary.push_str(&format!("\n### {t}\n\n"));
        traj_summary.push_str("| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |\n");
        traj_summary.push_str("|---|---|---|---|---|---|---|\n");

        // step 0: buggy 原本
        let mut current = bw.clone();
        let mut byte_len = bbytes.len();
        let cur_bytes = words_to_bytes(&current, byte_len);
        let step_path = format!("{STEPS_DIR}/{t}_step00.rs");
        fs::write(&step_path, &cur_bytes).unwrap();
        let cr = rustc_compile(
            &step_path,
            &format!("{RUSTC_LOG}/step_{t}_00.log"),
            &format!("step_{t}_00"),
        );
        let l1_e80 = e80_steps.first().map(|x| x.0).unwrap_or(0);
        let hash_xor = current.iter().fold(0u64, |a, &x| a ^ x);
        traj_summary.push_str(&format!(
            "| 0 | (init) | {} | {} | {} | {} | {} |\n",
            traj[0],
            l1_e80,
            cr.ok,
            cr.errors,
            cur_bytes.len()
        ));
        step_csv.push_str(&format!(
            "{t}\t0\t-1\t{}\t{}\t{}\t{}\t{:016x}\n",
            l1_e80,
            cr.ok,
            cr.errors,
            cur_bytes.len(),
            hash_xor
        ));

        for (rank, &c) in order.iter().enumerate() {
            apply_one_chunk(&mut current, &gw, c, CHUNKS);
            // bytes len は buggy 側を維持 (gold 側の長さは異なるため)
            let cur_bytes = words_to_bytes(&current, byte_len);
            byte_len = cur_bytes.len();
            let step_no = rank + 1;
            let step_path = format!("{STEPS_DIR}/{t}_step{step_no:02}.rs");
            fs::write(&step_path, &cur_bytes).unwrap();
            let cr = rustc_compile(
                &step_path,
                &format!("{RUSTC_LOG}/step_{t}_{step_no:02}.log"),
                &format!("step_{t}_{step_no:02}"),
            );
            let l1_re = traj[step_no];
            let l1_e80 = e80_steps.get(step_no).map(|x| x.0).unwrap_or(0);
            let hash_xor = current.iter().fold(0u64, |a, &x| a ^ x);
            traj_summary.push_str(&format!(
                "| {step_no} | c{c} | {l1_re} | {l1_e80} | {} | {} | {} |\n",
                cr.ok,
                cr.errors,
                cur_bytes.len()
            ));
            step_csv.push_str(&format!(
                "{t}\t{step_no}\t{c}\t{l1_e80}\t{}\t{}\t{}\t{:016x}\n",
                cr.ok,
                cr.errors,
                cur_bytes.len(),
                hash_xor
            ));
        }
    }

    summary.push_str(&traj_summary);

    // Phase 3: 最終比較表 (delta vs rustc 修復成功ステップ)
    let mut phase3 = String::from("\n## Phase 3 — 突合サマリ\n\n");
    phase3.push_str(
        "| target | Σ\\|ΔA[k]\\| | buggy_compile | gold_compile | first_step_compile_ok | final_step_compile_ok |\n",
    );
    phase3.push_str("|---|---|---|---|---|---|\n");

    for &t in TARGETS {
        let dsum = delta_sums.get(t).copied().unwrap_or(0);
        let buggy_ok = buggy_results.get(t).map(|r| r.ok).unwrap_or(false);
        let gold_ok = gold_results.get(t).map(|r| r.ok).unwrap_or(false);

        // 各 step を再走査して、最初に rustc_ok=true となった step を探す
        let mut first_ok: Option<usize> = None;
        let mut last_ok: Option<usize> = None;
        for step in 0..=CHUNKS {
            let log = fs::read_to_string(format!("{RUSTC_LOG}/step_{t}_{step:02}.log")).unwrap();
            let ok_line = log
                .lines()
                .find(|l| l.starts_with("# exit="))
                .unwrap_or("");
            // exit= の後ろを判定
            let ok = ok_line.contains("exit code: 0") || ok_line.contains("exit status: 0");
            if ok {
                if first_ok.is_none() {
                    first_ok = Some(step);
                }
                last_ok = Some(step);
            }
        }
        phase3.push_str(&format!(
            "| {t} | {dsum} | {buggy_ok} | {gold_ok} | {} | {} |\n",
            first_ok
                .map(|s| s.to_string())
                .unwrap_or_else(|| "(never)".to_string()),
            last_ok
                .map(|s| s.to_string())
                .unwrap_or_else(|| "(never)".to_string()),
        ));
    }
    summary.push_str(&phase3);

    fs::write(format!("{OUT}/comparison.md"), &summary).unwrap();
    fs::write(format!("{OUT}/step_results.tsv"), &step_csv).unwrap();

    // 標準出力に概要を出して気付きやすく
    println!("E83 done.");
    println!("artifacts: {OUT}/comparison.md, {OUT}/step_results.tsv");
    println!("steps:    {STEPS_DIR}/*.rs");
    println!("logs:     {RUSTC_LOG}/*.log");
    let _ = Path::new(STEPS_DIR);
}
