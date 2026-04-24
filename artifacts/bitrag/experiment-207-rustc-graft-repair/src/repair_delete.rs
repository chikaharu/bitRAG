// 削除 hill climb (ベースライン修復)
// 各 step で 1 行削除 → rustc → エラー数が整数で減少すれば受理 → 最大 N 反復
// 受理基準: 公理 A0 整数差分

use crate::rustc_gate::rustc_check;

pub fn repair(src: &str, max_iter: u32) -> (String, u32, Vec<u32>) {
    let mut current: Vec<String> = src.lines().map(|s| s.to_string()).collect();
    let mut hist: Vec<u32> = Vec::new();
    let init = rustc_check(&current.join("\n"));
    hist.push(init.n_errors);
    if init.n_errors == 0 {
        return (current.join("\n"), 0, hist);
    }

    let mut best_err = init.n_errors;
    let mut iter = 0u32;
    // フェーズ1: strict 減少 のみ受理 (構造維持を優先)
    let strict_budget = max_iter / 2;
    while iter < strict_budget && best_err > 0 && current.len() > 0 {
        let cur_check = rustc_check(&current.join("\n"));
        let mut priority: Vec<usize> = cur_check.errs.iter()
            .map(|e| (e.line as usize).saturating_sub(1))
            .filter(|&i| i < current.len())
            .collect();
        let mut seen = vec![false; current.len()];
        for &p in &priority { if p < seen.len() { seen[p] = true; } }
        for i in 0..current.len() {
            if !seen[i] { priority.push(i); }
        }

        let mut accepted = false;
        for &idx in priority.iter().take(40) {
            if idx >= current.len() { continue; }
            let removed = current.remove(idx);
            let r = rustc_check(&current.join("\n"));
            if r.n_errors < best_err {
                best_err = r.n_errors;
                hist.push(best_err);
                accepted = true;
                iter += 1;
                break;
            } else {
                current.insert(idx, removed);
            }
        }
        if !accepted { break; }
    }
    // フェーズ2: stationary も受理 (整数下限を保つ削除なら認める)
    // 公理 A0: errors の単調非増加 (整数差分 0 含む) を保てば受理
    while iter < max_iter && best_err > 0 && current.len() > 0 {
        let cur_check = rustc_check(&current.join("\n"));
        let mut priority: Vec<usize> = cur_check.errs.iter()
            .map(|e| (e.line as usize).saturating_sub(1))
            .filter(|&i| i < current.len())
            .collect();
        let mut seen = vec![false; current.len()];
        for &p in &priority { if p < seen.len() { seen[p] = true; } }
        for i in 0..current.len() {
            if !seen[i] { priority.push(i); }
        }

        let mut accepted = false;
        for &idx in priority.iter().take(40) {
            if idx >= current.len() { continue; }
            let removed = current.remove(idx);
            let r = rustc_check(&current.join("\n"));
            if r.n_errors <= best_err {
                best_err = r.n_errors;
                hist.push(best_err);
                accepted = true;
                iter += 1;
                break;
            } else {
                current.insert(idx, removed);
            }
        }
        if !accepted { break; }
    }
    (current.join("\n"), iter, hist)
}
