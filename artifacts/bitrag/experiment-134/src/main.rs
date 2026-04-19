// E134: ローカル保存則の定式化と測定
//
// E110-E111 で「グローバル保存則は集合和でしか成立しない」と判明。
// 本実験では「連続の式」アナロジーで 3 つの局所保存則候補を定式化し測定:
//
//   Part A: 編集 cluster 局在性
//     - buggy と gold の共通 prefix/suffix を抽出 → 編集領域を特定
//     - 編集領域長 / file 長 = 局在化率
//     - 編集領域外の bit gram 一致 = 完全保存則成立確認
//
//   Part B: 窓内連続の式 (W-local conservation)
//     - 任意 W について sliding window で buggy/gold bit gram 集合差を測定
//     - residual = 0 の窓比率 = W-局所性成立率
//     - 「99% 局所性成立する最小 W*」を抽出 → 編集の局所性スケール
//
//   Part C: nibble 偶奇保存
//     - replit.md「削除は左、挿入は右、ビットが抱き合って保存する何か」
//     - 削除 byte と挿入 byte の MBS/LBS 偶奇分布が交換則を満たすか
//
// 使用 corpus: E59 gold (5 file, LLM 解決済み正解) + E38 buggy (元の壊れた状態)

use std::io::Write as IoWr;

fn read(p: &str) -> Vec<u8> { std::fs::read(p).unwrap_or_default() }

// ==================== 共通 prefix/suffix ====================
fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}
fn common_suffix(a: &[u8], b: &[u8], cap: usize) -> usize {
    let max = a.len().min(b.len()).min(cap);
    let mut k = 0;
    while k < max && a[a.len() - 1 - k] == b[b.len() - 1 - k] { k += 1; }
    k
}

// ==================== bit gram 集合 (bloom) ====================
fn bloom256_bigram(data: &[u8]) -> [u64; 4] {
    let mut b = [0u64; 4];
    if data.len() < 2 { return b; }
    for w in data.windows(2) {
        let h = ((w[0] as u16) << 8) | (w[1] as u16);
        let hi = (((h >> 8) as u8) ^ w[0]) as usize;
        let lo = (((h & 0xFF) as u8) ^ w[1]) as usize;
        b[hi / 64] |= 1u64 << (hi % 64);
        b[lo / 64] |= 1u64 << (lo % 64);
    }
    b
}
fn xor_popcount(a: &[u64; 4], b: &[u64; 4]) -> u32 {
    (0..4).map(|i| (a[i] ^ b[i]).count_ones()).sum()
}

// ==================== LCS edit script (Myers light) ====================
// 1 byte ずつの insert/delete sequence を返す
// 戻り: Vec<(op, pos_in_current, byte)>  op: 0=del, 1=ins
fn edit_script(a: &[u8], b: &[u8]) -> Vec<(u8, usize, u8)> {
    let n = a.len(); let m = b.len();
    if n.min(m) > 8000 {
        // 大きすぎたら粗い差分 (pre/suf を切り取って中央のみ DP)
        let pre = common_prefix(a, b);
        let suf = common_suffix(&a[pre..], &b[pre..], n.min(m) - pre);
        let aa = &a[pre..n - suf];
        let bb = &b[pre..m - suf];
        let mut ops = edit_script_dp(aa, bb);
        for o in &mut ops { o.1 += pre; }
        return ops;
    }
    edit_script_dp(a, b)
}

fn edit_script_dp(a: &[u8], b: &[u8]) -> Vec<(u8, usize, u8)> {
    let n = a.len(); let m = b.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in 0..=n { dp[i][0] = i as u32; }
    for j in 0..=m { dp[0][j] = j as u32; }
    for i in 1..=n {
        for j in 1..=m {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1];
            } else {
                dp[i][j] = 1 + dp[i - 1][j].min(dp[i][j - 1]);
            }
        }
    }
    let mut ops = Vec::new();
    let mut i = n; let mut j = m;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            i -= 1; j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j - 1] + 1 == dp[i][j]) {
            ops.push((1u8, i, b[j - 1])); j -= 1;
        } else {
            ops.push((0u8, i - 1, a[i - 1])); i -= 1;
        }
    }
    ops.reverse();
    ops
}

// ==================== 主処理 ====================
fn main() {
    println!("=== E134-OUT-START ===");
    println!("# E134: ローカル保存則の定式化と測定");
    println!();
    println!("E110-E111 のグローバル保存則 (集合和でしか成立しない) を");
    println!("「連続の式」アナロジーで局所化:");
    println!("  Part A: 編集 cluster 局在性 (prefix/suffix で編集領域抽出)");
    println!("  Part B: 窓内連続の式 (W-local conservation)");
    println!("  Part C: nibble 偶奇保存 (削除 vs 挿入の MBS/LBS 鏡像性)");
    println!();
    println!("Corpus: E59 gold (LLM 解決済み正解) × E38 buggy");
    println!();

    let names = ["type-ascription", "type-check-defaults", "type-unsatisfiable",
                 "typeid-consistency", "verbose"];

    // ---------- Part A: cluster 局在性 ----------
    println!("## Part A: 編集 cluster 局在性");
    println!();
    println!("| ファイル | buggy bytes | gold bytes | prefix | suffix | edit cluster | 局在化率 | 外側 gram 一致 |");
    println!("|----------|------:|------:|------:|------:|------:|------:|:---:|");

    let mut sum_buggy = 0; let mut sum_cluster = 0;
    let mut all_pass = true;
    for &name in &names {
        let buggy = read(&format!("artifacts/bitrag/experiment-38/rust_ui_dataset/{}.rs", name));
        let gold = read(&format!("artifacts/bitrag/experiment-59/gold/{}.rs", name));
        if buggy.is_empty() || gold.is_empty() {
            println!("| {} | (load fail) | | | | | | |", name); continue;
        }
        let pre = common_prefix(&buggy, &gold);
        let suf = common_suffix(&buggy[pre..], &gold[pre..], buggy.len().min(gold.len()) - pre);
        let bc_len = buggy.len() - pre - suf;
        let gc_len = gold.len() - pre - suf;
        let cluster_max = bc_len.max(gc_len);
        let local_ratio = cluster_max as f64 / buggy.len().max(gold.len()) as f64;
        let outside_b = [&buggy[..pre], &buggy[buggy.len() - suf..]].concat();
        let outside_g = [&gold[..pre], &gold[gold.len() - suf..]].concat();
        let outside_match = outside_b == outside_g;
        if !outside_match { all_pass = false; }
        sum_buggy += buggy.len(); sum_cluster += cluster_max;
        println!("| {} | {} | {} | {} | {} | b={}/g={} | {:.3} | {} |",
            name, buggy.len(), gold.len(), pre, suf, bc_len, gc_len,
            local_ratio, if outside_match { "✓" } else { "✗" });
    }
    println!();
    println!("- **完全保存則 (cluster 外 byte 単位完全一致)**: {} ✓", if all_pass { "5/5 全成立" } else { "成立せず" });
    println!("- **平均局在化率**: cluster_total / buggy_total = {:.3}", sum_cluster as f64 / sum_buggy as f64);
    println!("  → 編集は file 全体の {:.1}% に局在化", 100.0 * sum_cluster as f64 / sum_buggy as f64);
    println!();

    // ---------- Part B: 窓内連続の式 ----------
    println!("## Part B: 窓内連続の式 (W-local conservation)");
    println!();
    println!("各 W について file を sliding window で走査、両者の bit gram 集合差を測定。");
    println!("「同位置の窓で diff = 0」 = その窓内では保存則完全成立。");
    println!();
    println!("| W | type-asc | type-check | type-unsat | typeid | verbose | 平均 0-residual 率 |");
    println!("|--:|---:|---:|---:|---:|---:|---:|");

    let ws = [16usize, 32, 64, 128, 256, 512, 1024];
    let mut wstar: Option<usize> = None;
    for &w in &ws {
        let mut row = format!("| {} |", w);
        let mut sum_zero_ratio = 0.0;
        let mut count = 0;
        for &name in &names {
            let buggy = read(&format!("artifacts/bitrag/experiment-38/rust_ui_dataset/{}.rs", name));
            let gold = read(&format!("artifacts/bitrag/experiment-59/gold/{}.rs", name));
            if buggy.is_empty() { continue; }
            let pre = common_prefix(&buggy, &gold);
            let suf = common_suffix(&buggy[pre..], &gold[pre..], buggy.len().min(gold.len()) - pre);
            // buggy と gold で同じ「論理位置」を取るため、
            // [0, pre) と [end-suf, end) は完全一致なので、その範囲で sliding window
            // 編集領域を跨ぐ窓は除外して純粋に「外側」の保存則を測る
            let max_outside_pos = pre.saturating_sub(w);
            let mut zero = 0; let mut total = 0;
            // 前方領域
            let mut s = 0;
            while s + w <= pre {
                let bb = &buggy[s..s + w];
                let gg = &gold[s..s + w];
                let bf = bloom256_bigram(bb);
                let gf = bloom256_bigram(gg);
                if xor_popcount(&bf, &gf) == 0 { zero += 1; }
                total += 1;
                s += w / 2;
                if s > max_outside_pos { break; }
            }
            // 後方領域
            let b_end = buggy.len() - suf;
            let g_end = gold.len() - suf;
            let mut s = 0;
            while s + w <= suf {
                let bb = &buggy[b_end + s..b_end + s + w];
                let gg = &gold[g_end + s..g_end + s + w];
                let bf = bloom256_bigram(bb);
                let gf = bloom256_bigram(gg);
                if xor_popcount(&bf, &gf) == 0 { zero += 1; }
                total += 1;
                s += w / 2;
            }
            // 編集領域を跨ぐ窓: buggy と gold で同 byte index で取って差を測る
            let edit_zone_b = (pre, buggy.len() - suf);
            let zone_len = (edit_zone_b.1 - edit_zone_b.0).max(gold.len() - suf - pre);
            let scan_lo = pre.saturating_sub(w);
            let scan_hi = (edit_zone_b.1 + w).min(buggy.len()).min(gold.len());
            let mut s = scan_lo;
            while s + w <= scan_hi {
                let bf = bloom256_bigram(&buggy[s..s + w]);
                let gf = bloom256_bigram(&gold[s..s + w]);
                if xor_popcount(&bf, &gf) == 0 { zero += 1; }
                total += 1;
                s += w / 2;
            }
            let _ = zone_len;
            let r = if total > 0 { zero as f64 / total as f64 } else { 0.0 };
            row.push_str(&format!(" {:.2} |", r));
            sum_zero_ratio += r; count += 1;
        }
        let avg = sum_zero_ratio / count as f64;
        row.push_str(&format!(" **{:.3}** |", avg));
        println!("{}", row);
        if wstar.is_none() && avg >= 0.99 { wstar = Some(w); }
    }
    println!();
    if let Some(w) = wstar {
        println!("- **W* = {}**: 99% 局所性成立する最小窓 (= 編集の局所性スケール)", w);
    } else {
        println!("- W* (99% 局所性) 未到達 (試行 W ∈ {:?})", ws);
    }
    println!();

    // ---------- Part C: nibble 偶奇保存 ----------
    println!("## Part C: nibble 偶奇保存 (削除 vs 挿入 鏡像性)");
    println!();
    println!("削除された byte と挿入された byte について、MBS (上 4bit) と LBS (下 4bit) の");
    println!("偶奇 (parity = popcount mod 2) を集計。");
    println!("「削除と挿入で偶奇分布が鏡像的に交換」されれば nibble 保存則成立。");
    println!();
    println!("| ファイル | 削除 byte | 挿入 byte | del MBS偶 | del LBS偶 | ins MBS偶 | ins LBS偶 | 鏡像性スコア |");
    println!("|----------|------:|------:|------:|------:|------:|------:|------:|");

    let mut sum_del = 0usize; let mut sum_ins = 0usize;
    let mut g_dme = 0; let mut g_dle = 0; let mut g_ime = 0; let mut g_ile = 0;
    for &name in &names {
        let buggy = read(&format!("artifacts/bitrag/experiment-38/rust_ui_dataset/{}.rs", name));
        let gold = read(&format!("artifacts/bitrag/experiment-59/gold/{}.rs", name));
        if buggy.is_empty() { continue; }
        let ops = edit_script(&buggy, &gold);
        let mut n_del = 0; let mut n_ins = 0;
        let mut dme = 0; let mut dle = 0; let mut ime = 0; let mut ile = 0;
        for &(op, _, b) in &ops {
            let mbs = (b >> 4) & 0xF;
            let lbs = b & 0xF;
            let mp = (mbs.count_ones() % 2) == 0;
            let lp = (lbs.count_ones() % 2) == 0;
            if op == 0 {
                n_del += 1;
                if mp { dme += 1; }
                if lp { dle += 1; }
            } else {
                n_ins += 1;
                if mp { ime += 1; }
                if lp { ile += 1; }
            }
        }
        sum_del += n_del; sum_ins += n_ins;
        g_dme += dme; g_dle += dle; g_ime += ime; g_ile += ile;
        // 鏡像性スコア = del MBS 偶率 と ins LBS 偶率 + del LBS 偶率 と ins MBS 偶率
        // が鏡像 (= 交換則) を満たすほど 1 に近い
        let f = |x: u32, n: usize| if n == 0 { 0.0 } else { x as f64 / n as f64 };
        let dme_r = f(dme, n_del); let dle_r = f(dle, n_del);
        let ime_r = f(ime, n_ins); let ile_r = f(ile, n_ins);
        let mirror = 1.0 - 0.5 * ((dme_r - ile_r).abs() + (dle_r - ime_r).abs());
        println!("| {} | {} | {} | {:.2} | {:.2} | {:.2} | {:.2} | {:.3} |",
            name, n_del, n_ins, dme_r, dle_r, ime_r, ile_r, mirror);
    }
    println!();
    let f = |x: u32, n: usize| if n == 0 { 0.0 } else { x as f64 / n as f64 };
    let dme_r = f(g_dme, sum_del); let dle_r = f(g_dle, sum_del);
    let ime_r = f(g_ime, sum_ins); let ile_r = f(g_ile, sum_ins);
    let mirror_global = 1.0 - 0.5 * ((dme_r - ile_r).abs() + (dle_r - ime_r).abs());
    println!("- **集計**: 削除 {} byte / 挿入 {} byte", sum_del, sum_ins);
    println!("- **del MBS偶率**: {:.3}, **del LBS偶率**: {:.3}", dme_r, dle_r);
    println!("- **ins MBS偶率**: {:.3}, **ins LBS偶率**: {:.3}", ime_r, ile_r);
    println!("- **大域鏡像性スコア**: {:.3} (1.000 = 完全交換則, 0.500 = ランダム)", mirror_global);
    println!();
    println!("- 比較: 自明な対称性 (del/ins MBS 偶率の差が小さい) との対比");
    let same_sym = 1.0 - 0.5 * ((dme_r - ime_r).abs() + (dle_r - ile_r).abs());
    println!("- **同位対称性スコア (del MBS↔ins MBS, del LBS↔ins LBS)**: {:.3}", same_sym);
    println!("  → 鏡像性 vs 同位対称性で大きい方が支配的構造");
    println!();
    println!("=== E134-OUT-END ===");
    let _ = std::io::stdout().flush();
}
