/// E111: 大域視点での提案 — チャンク bitmask を greedy 探索
///
/// 提案 (E110 の知見からの帰結):
///   - 大域保存則は集合和でしか成立しない (個別 chunk の信頼度は無意味)
///   - したがって最適なチャンク部分集合は『bitmask 上の探索』で決まる
///   - 探索アルゴリズム: 全採用から始めて 1 bit ずつ倒し、err が下がれば採択
///
/// 戦略 3 比較:
///   S1. ALL          : 全チャンク採用 (E78 baseline, 3/5 PASS)
///   S2. ABLATE_DOWN  : ALL から開始、err を下げる方向に bit を倒す
///   S3. ABLATE_UP    : 空集合から開始、err を下げる方向に bit を立てる (E78 と類似だが err 駆動)
///
/// チャンク bitmask は u64 1 個で表現可能 (全チャンク数 ≤ 13)。
/// 整数 bit 操作のみで状態管理。

use std::collections::BTreeSet;
use std::fs;
use std::process::Command;
use std::time::Instant;

const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-111/results";
const TMP_RS:   &str = "/tmp/e111_probe.rs";

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults", "type-unsatisfiable",
    "typeid-consistency", "verbose",
];

// ── rustc oracle ──────────────────────────────────────────────────────────────

fn rustc_errors(src: &str) -> i32 {
    fs::write(TMP_RS, src).unwrap();
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output().expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    stderr.lines().find_map(|l| {
        l.strip_prefix("error: aborting due to ")
            .and_then(|r| r.split_whitespace().next())
            .and_then(|t| t.parse::<i32>().ok())
    }).unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as i32)
}

// ── line-diff (E108 簡易版) ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Chunk {
    del_lines: Vec<usize>,
    ins_lines: Vec<String>,
}

fn line_diff(buggy_lines: &[&str], gold_lines: &[&str]) -> Vec<Chunk> {
    let n = buggy_lines.len(); let m = gold_lines.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if buggy_lines[i] == gold_lines[j] { dp[i+1][j+1] + 1 }
                       else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let mut bi = 0; let mut gi = 0;
    let mut ops: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    while bi < n || gi < m {
        if bi < n && gi < m && buggy_lines[bi] == gold_lines[gi] {
            ops.push((Some(bi), Some(gi))); bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi+1] >= dp[bi+1][gi]) {
            ops.push((None, Some(gi))); gi += 1;
        } else { ops.push((Some(bi), None)); bi += 1; }
    }
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut da: Vec<usize> = Vec::new();
    let mut ia: Vec<String> = Vec::new();
    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => {
                if !da.is_empty() || !ia.is_empty() {
                    chunks.push(Chunk { del_lines: da.clone(), ins_lines: ia.clone() });
                    da.clear(); ia.clear();
                }
            }
            (Some(bi), None) => da.push(*bi),
            (None, Some(gi)) => ia.push(gold_lines[*gi].to_string()),
            _ => {}
        }
    }
    if !da.is_empty() || !ia.is_empty() {
        chunks.push(Chunk { del_lines: da, ins_lines: ia });
    }
    chunks
}

/// bitmask に従ってチャンク群を適用
fn apply_mask(buggy_lines: &[&str], chunks: &[Chunk], mask: u64) -> String {
    let mut del_set: BTreeSet<usize> = BTreeSet::new();
    let mut inserts: std::collections::HashMap<usize, Vec<String>> = std::collections::HashMap::new();
    for (i, c) in chunks.iter().enumerate() {
        if (mask >> i) & 1 == 0 { continue; }
        for &l in &c.del_lines { del_set.insert(l); }
        let pos = c.del_lines.first().copied().unwrap_or(buggy_lines.len());
        inserts.entry(pos).or_default().extend(c.ins_lines.iter().cloned());
    }
    let mut out: Vec<String> = Vec::new();
    for (i, &line) in buggy_lines.iter().enumerate() {
        if let Some(ins) = inserts.get(&i) { out.extend(ins.iter().cloned()); }
        if !del_set.contains(&i) { out.push(line.to_string()); }
    }
    if let Some(ins) = inserts.get(&buggy_lines.len()) { out.extend(ins.iter().cloned()); }
    out.join("\n")
}

// ── 戦略 ──────────────────────────────────────────────────────────────────────

/// (mask, err, calls) を返す
fn strategy_all(buggy_lines: &[&str], chunks: &[Chunk]) -> (u64, i32, u32) {
    let n = chunks.len();
    let mask = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
    let err = rustc_errors(&apply_mask(buggy_lines, chunks, mask));
    (mask, err, 1)
}

/// 全採用から始めて、bit を倒し続ける (greedy hill-climb)
fn strategy_ablate_down(buggy_lines: &[&str], chunks: &[Chunk]) -> (u64, i32, u32) {
    let n = chunks.len();
    let mut mask = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
    let mut err = rustc_errors(&apply_mask(buggy_lines, chunks, mask));
    let mut calls = 1u32;
    loop {
        let mut best_bit: Option<usize> = None;
        let mut best_err = err;
        let mut best_mask = mask;
        for i in 0..n {
            if (mask >> i) & 1 == 0 { continue; }
            let m2 = mask & !(1u64 << i);
            let e2 = rustc_errors(&apply_mask(buggy_lines, chunks, m2));
            calls += 1;
            if e2 < best_err {
                best_err = e2; best_bit = Some(i); best_mask = m2;
            }
        }
        if let Some(_) = best_bit {
            mask = best_mask; err = best_err;
            if err == 0 { break; }
        } else { break; }
    }
    (mask, err, calls)
}

/// 空から始めて、bit を立て続ける (err 駆動)
fn strategy_ablate_up(buggy_lines: &[&str], chunks: &[Chunk]) -> (u64, i32, u32) {
    let n = chunks.len();
    let mut mask = 0u64;
    let mut err = rustc_errors(&apply_mask(buggy_lines, chunks, mask));
    let mut calls = 1u32;
    loop {
        let mut best_bit: Option<usize> = None;
        let mut best_err = err;
        let mut best_mask = mask;
        for i in 0..n {
            if (mask >> i) & 1 == 1 { continue; }
            let m2 = mask | (1u64 << i);
            let e2 = rustc_errors(&apply_mask(buggy_lines, chunks, m2));
            calls += 1;
            if e2 < best_err {
                best_err = e2; best_bit = Some(i); best_mask = m2;
            }
        }
        if let Some(_) = best_bit {
            mask = best_mask; err = best_err;
            if err == 0 { break; }
        } else { break; }
    }
    (mask, err, calls)
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E111-OUT-START ===");
    println!("# E111: 大域視点 — チャンク bitmask greedy 探索\n");

    let mut md = String::new();
    md.push_str("# E111: 大域視点 — チャンク bitmask greedy 探索\n\n");
    md.push_str("**提案**: E110 の大域保存則 (集合和で 91-99% 被覆) より、\n");
    md.push_str("最適な修正は『チャンク bitmask 上の探索問題』に帰着する。\n");
    md.push_str("3 戦略で PASS 率と rustc 呼出回数を比較する。\n\n");

    let mut tot = vec![(0u32, 0u128, 0u32, 0u32); 3]; // (calls, ms, pass, err_sum)

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        let bl: Vec<&str> = buggy_src.lines().collect();
        let gl: Vec<&str> = gold_src.lines().collect();
        let chunks = line_diff(&bl, &gl);
        let n = chunks.len();
        if n > 64 { eprintln!("チャンク数 > 64, skip {}", name); continue; }

        let buggy_err = rustc_errors(&buggy_src);
        let gold_err  = rustc_errors(&gold_src);
        println!("## {} (chunks={}, err(buggy)={}, err(gold)={})", name, n, buggy_err, gold_err);
        md.push_str(&format!("## {}\n\n", name));
        md.push_str(&format!("チャンク数 {}, err(buggy)={}, err(gold)={}\n\n", n, buggy_err, gold_err));
        md.push_str("| 戦略 | mask (popcount) | err | calls | 時間ms | PASS |\n");
        md.push_str("|------|-----------------|-----|-------|--------|------|\n");

        let strategies: [(&str, fn(&[&str], &[Chunk]) -> (u64, i32, u32)); 3] = [
            ("S1. ALL",          strategy_all),
            ("S2. ABLATE_DOWN",  strategy_ablate_down),
            ("S3. ABLATE_UP",    strategy_ablate_up),
        ];

        for (si, (label, f)) in strategies.iter().enumerate() {
            let t = Instant::now();
            let (mask, err, calls) = f(&bl, &chunks);
            let ms = t.elapsed().as_millis();
            let popc = mask.count_ones();
            let p = if err == 0 { "✓" } else { "✗" };
            println!("  {:18}  mask={:013b} pop={:>2}  err={}  calls={:>3}  {}ms  {}",
                label, mask & ((1u64<<n)-1).max(1), popc, err, calls, ms, p);
            md.push_str(&format!("| {} | {:013b} ({}) | {} | {} | {} | {} |\n",
                label, mask & ((1u64<<n)-1).max(1), popc, err, calls, ms, p));
            tot[si].0 += calls;
            tot[si].1 += ms;
            if err == 0 { tot[si].2 += 1; }
            tot[si].3 += err.max(0) as u32;

            // gold が compile しないファイルは「err == buggy 以下なら見なし達成」も追加情報として
            if err > 0 && err <= gold_err && err < buggy_err {
                md.push_str(&format!("  - 注: err={} は gold の err={} 以下、buggy={} 未満で改善\n", err, gold_err, buggy_err));
            }
        }
        md.push_str("\n");
    }

    // 全体総括
    println!("\n## 全体総括 (5 ファイル合計)");
    println!("| 戦略 | rustc合計 | 時間合計ms | PASS数 | err合計 |");
    println!("|------|-----------|-----------|--------|---------|");
    md.push_str("## 全体総括 (5 ファイル合計)\n\n");
    md.push_str("| 戦略 | rustc合計 | 時間合計ms | PASS数 | err合計 |\n");
    md.push_str("|------|-----------|------------|--------|---------|\n");
    let labels = ["S1. ALL", "S2. ABLATE_DOWN", "S3. ABLATE_UP"];
    for (si, l) in labels.iter().enumerate() {
        println!("| {} | {} | {} | {}/5 | {} |", l, tot[si].0, tot[si].1, tot[si].2, tot[si].3);
        md.push_str(&format!("| {} | {} | {} | {}/5 | {} |\n", l, tot[si].0, tot[si].1, tot[si].2, tot[si].3));
    }

    md.push_str("\n## 提案のまとめ\n\n");
    md.push_str("E110 で『大域保存則は集合和でのみ成立』が示されたため、\n");
    md.push_str("最適なチャンク選択は組合せ問題 (bitmask 探索) として定式化される。\n");
    md.push_str("greedy hill-climb は局所最適だが、整数 bit 操作のみで実装可能であり、\n");
    md.push_str("bitRAG の哲学 (no float, no LLM) に完全準拠する。\n\n");
    md.push_str("将来候補: メタヒューリスティクス (simulated annealing, tabu search) の bit-shift 実装。\n");

    let p = format!("{OUT_DIR}/result.md");
    fs::write(&p, &md).unwrap();
    println!("\n=== 保存: {} ===", p);
    println!("=== E111-OUT-END ===");
}
