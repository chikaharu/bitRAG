// graft 置換 hill climb
// エラーコード → プール選択:
//   E0432, E0433        → use 文プール (unresolved import / failed to resolve)
//   E0425, E0599, E0277 → fn プール (unresolved name / no method / trait not satisfied)
//   E0412, E0107, E0405 → type プール (cannot find type / wrong number of args)
//   その他               → 全プールから順に試行
// 操作:
//   - エラー行を pool 由来 graft で置換、もしくは末尾追加
//   - 再 rustc → エラー数が整数で減少すれば受理
// 最大 N 反復、A0 整数受理

use crate::rustc_gate::{rustc_check, RustcErr};
use crate::graft_pool::GraftPool;

const MAX_TRIALS_PER_ERR: usize = 30; // candidates per error per outer iter

pub fn repair(src: &str, pool: &GraftPool, max_iter: u32) -> (String, u32, Vec<u32>) {
    let mut current = src.to_string();
    let mut hist: Vec<u32> = Vec::new();
    let init = rustc_check(&current);
    hist.push(init.n_errors);
    if init.n_errors == 0 || (pool.uses.is_empty() && pool.fns.is_empty() && pool.types.is_empty()) {
        return (current, 0, hist);
    }

    let mut best_err = init.n_errors;
    let mut iter = 0u32;

    while iter < max_iter && best_err > 0 {
        let cur_check = rustc_check(&current);
        if cur_check.n_errors == 0 { break; }

        let mut accepted = false;
        // エラーごとに優先候補を絞り込んで全試行
        for err in cur_check.errs.iter().take(8) {
            let candidates = build_candidates(err, pool);

            for graft in candidates.iter().take(MAX_TRIALS_PER_ERR) {
                // 試行 1: use 文系 → 先頭に追加 (impl/use はトップレベル)
                let trial1 = if graft.starts_with("use ") || graft.starts_with("pub use ") {
                    format!("{}\n{}", graft, current)
                } else {
                    format!("{}\n\n{}", current, graft)
                };
                let r1 = rustc_check(&trial1);
                if r1.n_errors < best_err {
                    current = trial1;
                    best_err = r1.n_errors;
                    hist.push(best_err);
                    accepted = true;
                    iter += 1;
                    break;
                }

                // 試行 2: エラー行を graft で置換 (use/fn/type で意味のある場合のみ)
                if !graft.starts_with("use ") && !graft.starts_with("pub use ") {
                    let trial2 = replace_line(&current, err.line as usize, graft);
                    let r2 = rustc_check(&trial2);
                    if r2.n_errors < best_err {
                        current = trial2;
                        best_err = r2.n_errors;
                        hist.push(best_err);
                        accepted = true;
                        iter += 1;
                        break;
                    }
                }
            }
            if accepted { break; }
        }
        if !accepted { break; }
    }
    (current, iter, hist)
}

/// エラー情報から graft 候補リストを優先順に構築する。
/// 1. エラーメッセージから ` で囲まれた未解決名を抽出 (例: `NodeRef`, `io`, `Result`)
/// 2. エラーコード → 該当プール選択
/// 3. プール内で「未解決名を含む」候補を先頭、それ以外を後ろに配置
fn build_candidates(err: &RustcErr, pool: &GraftPool) -> Vec<String> {
    let primary = select_pool(err, pool);
    let secondary = select_secondary(err, pool);
    let names = extract_backticked_names(&err.msg_head);

    let mut head: Vec<String> = Vec::new();
    let mut tail: Vec<String> = Vec::new();
    for s in primary.iter() {
        if names.iter().any(|n| s.contains(n.as_str())) {
            head.push(s.clone());
        } else {
            tail.push(s.clone());
        }
    }
    // secondary も name match のみ追加
    for s in secondary.iter() {
        if names.iter().any(|n| s.contains(n.as_str())) {
            head.push(s.clone());
        }
    }
    head.dedup();
    tail.shuffle_simple();
    head.extend(tail);
    head
}

trait ShuffleSimple {
    fn shuffle_simple(&mut self);
}
impl ShuffleSimple for Vec<String> {
    fn shuffle_simple(&mut self) {
        // 軽量擬似シャッフル: 偶数 idx と奇数 idx を後半・前半に振分け
        let n = self.len();
        if n < 2 { return; }
        let mut new: Vec<String> = Vec::with_capacity(n);
        for i in (0..n).step_by(2) { new.push(self[i].clone()); }
        for i in (1..n).step_by(2) { new.push(self[i].clone()); }
        *self = new;
    }
}

fn select_pool<'a>(err: &RustcErr, pool: &'a GraftPool) -> &'a Vec<String> {
    let code = err.code.as_deref().unwrap_or("");
    match code {
        "E0432" | "E0433" => &pool.uses,
        "E0425" | "E0599" | "E0277" | "E0061" => &pool.fns,
        "E0412" | "E0107" | "E0405" | "E0422" | "E0531" => &pool.types,
        _ => {
            let m = err.msg_head.to_lowercase();
            if m.contains("import") || (m.contains("unresolved") && m.contains("crate")) {
                &pool.uses
            } else if m.contains("type") || m.contains("trait") {
                &pool.types
            } else {
                &pool.fns
            }
        }
    }
}

fn select_secondary<'a>(err: &RustcErr, pool: &'a GraftPool) -> &'a Vec<String> {
    // primary が解決しなかった場合の二次プール (常に use 文を試したい)
    let code = err.code.as_deref().unwrap_or("");
    if matches!(code, "E0432" | "E0433") { &pool.types } else { &pool.uses }
}

fn extract_backticked_names(msg: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let bytes = msg.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b'`' { j += 1; }
            if j < bytes.len() && j > start {
                let s = &msg[start..j];
                if !s.is_empty() && s.len() <= 40 {
                    out.push(s.to_string());
                }
                i = j + 1;
            } else { i += 1; }
        } else { i += 1; }
    }
    out
}

fn replace_line(src: &str, line_1based: usize, replacement: &str) -> String {
    let lines: Vec<&str> = src.lines().collect();
    if line_1based == 0 || line_1based > lines.len() {
        return src.to_string();
    }
    let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    out[line_1based - 1] = replacement.to_string();
    out.join("\n")
}


