// E133: 修復文字列生成と文法通過率 (Phase 2)
//
// パイプライン:
//   1. E132 と同 corpus (cargo .rs 943 file)、同 seed で同 corruption 再現
//   2. B0 (token scale 1) で top-1 検索 → 候補 file 特定
//   3. 修復文字列生成: corrupted の deletion 位置直前 K char + 直後 K char を
//      候補 file 内で探し、その間の文字列を抽出 → corrupted の pos に挿入
//   4. 評価:
//      - byte-exact 一致率 (元 deletion と提案修復が完全一致)
//      - 長さ一致率
//      - syn::parse_file 通過率 (rustc parser 相当)
//        original / corrupted / repaired の 3 群比較
//      - 最終 KPI: corrupted で文法破壊された file が repaired で復活した率

use std::io::Write as IoWr;
use std::time::Instant;

// ==================== NHM (E132 と同一) ====================
fn nhm(data: &[u8]) -> (u8, u8) {
    let len = data.len() as u8;
    let mut mat = [
        [len, len.wrapping_mul(3), len.wrapping_mul(7), len.wrapping_mul(11)],
        [len.wrapping_mul(5), len.wrapping_mul(13), len.wrapping_mul(17), len.wrapping_mul(19)],
    ];
    for (i, &b) in data.iter().enumerate() {
        let col = i % 4;
        let r0 = (col as u32) + 1;
        let r1 = ((col + 2) as u32 % 4) + 1;
        mat[0][col] = mat[0][col].wrapping_add(b).rotate_left(r0) ^ b;
        mat[1][col] ^= b;
        mat[1][col] = mat[1][col].wrapping_add(mat[0][col]).rotate_left(r1);
    }
    for _ in 0..2 {
        for col in 0..4usize {
            let nc = (col + 1) % 4;
            let nc2 = (col + 2) % 4;
            mat[0][col] = mat[0][col].wrapping_add(mat[0][nc]).rotate_left((col as u32) + 1) ^ mat[1][nc2];
            mat[1][col] = mat[1][col].wrapping_add(mat[0][col]).rotate_left(((col + 2) as u32 % 4) + 1) ^ mat[0][nc];
        }
    }
    let lo = mat[0][0] ^ mat[0][1] ^ mat[0][2] ^ mat[0][3];
    let hi = mat[1][0] ^ mat[1][1] ^ mat[1][2] ^ mat[1][3];
    (hi, lo)
}
fn nhm_u16(d: &[u8]) -> u16 { let (h, l) = nhm(d); ((h as u16) << 8) | (l as u16) }

#[derive(Clone)]
struct Tok { kind: u8, hash: u16 }

fn tokenize(src: &[u8]) -> Vec<Tok> {
    let mut out = Vec::with_capacity(src.len() / 3);
    let mut i = 0;
    while i < src.len() {
        let b = src[i];
        if b.is_ascii_whitespace() { i += 1; continue; }
        if b == b'/' && i + 1 < src.len() && src[i + 1] == b'/' {
            while i < src.len() && src[i] != b'\n' { i += 1; } continue;
        }
        if b == b'/' && i + 1 < src.len() && src[i + 1] == b'*' {
            i += 2;
            while i + 1 < src.len() && !(src[i] == b'*' && src[i + 1] == b'/') { i += 1; }
            i = (i + 2).min(src.len()); continue;
        }
        if b == b'"' || b == b'\'' {
            let q = b; let s = i; i += 1;
            while i < src.len() {
                if src[i] == b'\\' && i + 1 < src.len() { i += 2; continue; }
                if src[i] == q { break; }
                i += 1;
            }
            if i < src.len() { i += 1; }
            out.push(Tok { kind: 3, hash: nhm_u16(&src[s..i]) }); continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'_') { i += 1; }
            out.push(Tok { kind: 0, hash: nhm_u16(&src[s..i]) }); continue;
        }
        if b.is_ascii_digit() {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'.' || src[i] == b'_') { i += 1; }
            out.push(Tok { kind: 1, hash: nhm_u16(&src[s..i]) }); continue;
        }
        out.push(Tok { kind: 2, hash: b as u16 }); i += 1;
    }
    out
}
fn tok4(t: &Tok) -> [u8; 4] {
    [t.kind, 0, ((t.hash >> 8) & 0xFF) as u8, (t.hash & 0xFF) as u8]
}
fn tokens_window(toks: &[Tok], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    if toks.len() < win { return Vec::new(); }
    let mut out = Vec::new();
    let mut i = 0;
    while i + win <= toks.len() {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win { buf.extend_from_slice(&tok4(&toks[i + k])); }
        out.push(nhm_u16(&buf));
        i += 1;
    }
    out
}
fn bloom_of(hashes: &[u16]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    for &h in hashes {
        let hi = (h >> 8) as usize;
        let lo = (h & 0xFF) as usize;
        bits[hi / 64] |= 1u64 << (hi % 64);
        bits[lo / 64] |= 1u64 << (lo % 64);
        for n in [(h >> 12) & 0xF, (h >> 8) & 0xF, (h >> 4) & 0xF, h & 0xF] {
            let bit = ((n as u64).wrapping_mul(0x9e37) & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}
fn score256(a: &[u64; 4], b: &[u64; 4]) -> u32 {
    let mut s = 0u32; for k in 0..4 { s += (!(a[k] ^ b[k])).count_ones(); } s
}

// ==================== corruption (E132 と同一 seed) ====================
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self { Self(seed) }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo { return lo; }
        lo + ((self.next() as usize) % (hi - lo))
    }
}

fn make_deletion(src: &[u8], rng: &mut Rng) -> (Vec<u8>, usize, Vec<u8>) {
    if src.len() < 30 { return (src.to_vec(), 0, Vec::new()); }
    let len = rng.range(5, 16);
    let max_pos = src.len() - len - 1;
    let pos = rng.range(1, max_pos);
    let deleted = src[pos..pos + len].to_vec();
    let mut out = Vec::with_capacity(src.len() - len);
    out.extend_from_slice(&src[..pos]);
    out.extend_from_slice(&src[pos + len..]);
    (out, pos, deleted)
}

// ==================== 修復文字列生成 ====================
// 候補 file 内で left ctx + ??? + right ctx を見つけ、??? を返す
fn extract_repair(cand: &[u8], left: &[u8], right: &[u8], max_gap: usize) -> Option<Vec<u8>> {
    if left.is_empty() || right.is_empty() || cand.len() < left.len() + right.len() {
        return None;
    }
    let mut best: Option<Vec<u8>> = None;
    let mut best_gap_diff = usize::MAX;
    let target_gap = 10; // 平均 deletion 長
    let mut start = 0;
    while start + left.len() <= cand.len() {
        if &cand[start..start + left.len()] == left {
            let after = start + left.len();
            let max_r = (after + max_gap).min(cand.len().saturating_sub(right.len()) + 1);
            let mut r_pos = after;
            while r_pos <= max_r && r_pos + right.len() <= cand.len() {
                if &cand[r_pos..r_pos + right.len()] == right {
                    let gap = r_pos - after;
                    let diff = if gap > target_gap { gap - target_gap } else { target_gap - gap };
                    if diff < best_gap_diff {
                        best_gap_diff = diff;
                        best = Some(cand[after..r_pos].to_vec());
                    }
                    break;
                }
                r_pos += 1;
            }
        }
        start += 1;
    }
    best
}

fn repair_file(corrupted: &[u8], pos: usize, candidate: &[u8], k: usize) -> Option<Vec<u8>> {
    let left_lo = pos.saturating_sub(k);
    let left = &corrupted[left_lo..pos];
    let right_hi = (pos + k).min(corrupted.len());
    let right = &corrupted[pos..right_hi];
    let max_gap = 50;
    let middle = extract_repair(candidate, left, right, max_gap)?;
    let mut out = Vec::with_capacity(corrupted.len() + middle.len());
    out.extend_from_slice(&corrupted[..pos]);
    out.extend_from_slice(&middle);
    out.extend_from_slice(&corrupted[pos..]);
    Some(out)
}

// ==================== syn parse ====================
fn syn_ok(src: &[u8]) -> bool {
    let s = match std::str::from_utf8(src) { Ok(s) => s, Err(_) => return false };
    syn::parse_file(s).is_ok()
}

// ==================== main ====================
fn main() {
    println!("=== E133-OUT-START ===");
    println!("# E133: 修復文字列生成 + 文法通過率 (Phase 2)");
    println!();
    println!("コーパス: rust-lang/cargo .rs (E132 と同一)");
    println!("修復方法: B0 で top-1 検索 → 候補内で left+right context 一致 → 中間抽出");
    println!("評価: syn::parse_file (rustc parser) 通過率");
    println!();

    let list_str = std::fs::read_to_string("/tmp/cargo_rs_candidates.txt").expect("候補リスト未生成");
    let paths: Vec<String> = list_str.lines().map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty()).take(1000).collect();
    let originals: Vec<Vec<u8>> = paths.iter().map(|p| std::fs::read(p).unwrap_or_default()).collect();
    let originals: Vec<Vec<u8>> = originals.into_iter().filter(|b| b.len() >= 30).collect();
    let n = originals.len();
    println!("コーパス: {} files, 平均 {} bytes/file", n, originals.iter().map(|b| b.len()).sum::<usize>() / n);
    println!();

    // corruption 再現
    let mut rng = Rng::new(0xE132_2026_0419);
    let corrupted: Vec<(Vec<u8>, usize, Vec<u8>)> = originals.iter()
        .map(|b| make_deletion(b, &mut rng)).collect();

    // 指紋計算 (B0)
    let t_fp = Instant::now();
    let orig_toks: Vec<Vec<Tok>> = originals.iter().map(|b| tokenize(b)).collect();
    let corr_toks: Vec<Vec<Tok>> = corrupted.iter().map(|(b, _, _)| tokenize(b)).collect();
    let orig_fps: Vec<[u64; 4]> = orig_toks.iter().map(|t| bloom_of(&tokens_window(t, 1))).collect();
    let corr_fps: Vec<[u64; 4]> = corr_toks.iter().map(|t| bloom_of(&tokens_window(t, 1))).collect();
    println!("指紋計算: {:.0} ms", t_fp.elapsed().as_secs_f64() * 1000.0);

    // top-1 検索
    let t_sr = Instant::now();
    let top1: Vec<usize> = corr_fps.iter().enumerate().map(|(qi, qfp)| {
        let mut best = (0u32, 0usize);
        for (ci, cfp) in orig_fps.iter().enumerate() {
            let s = score256(qfp, cfp);
            if s > best.0 || (s == best.0 && ci == qi) {
                best = (s, ci);
            }
        }
        let _ = qi; best.1
    }).collect();
    println!("top-1 検索: {:.0} ms", t_sr.elapsed().as_secs_f64() * 1000.0);

    let top1_correct: usize = (0..n).filter(|&i| top1[i] == i).count();
    println!("top-1 正解率 (検索): {:.3} ({}/{})", top1_correct as f64 / n as f64, top1_correct, n);
    println!();

    // ---------- 修復実行 ----------
    println!("## 修復実行 (K=context 長を 3 種試行)");
    println!();
    println!("| K | 修復試行成功 | byte-exact | 長さ一致 | rustc parse↑ |");
    println!("|--:|---:|---:|---:|---:|");

    // ベースライン: original / corrupted の syn parse 率
    let t_p = Instant::now();
    let orig_parse: usize = (0..n).filter(|&i| syn_ok(&originals[i])).count();
    let corr_parse: usize = (0..n).filter(|&i| syn_ok(&corrupted[i].0)).count();
    println!();
    println!("> baseline parse:");
    println!("> - original  syn::parse_file 通過: {:.3} ({}/{}) ← cargo file 単体 parse 率", orig_parse as f64 / n as f64, orig_parse, n);
    println!("> - corrupted syn::parse_file 通過: {:.3} ({}/{}) ← deletion で破壊された残り", corr_parse as f64 / n as f64, corr_parse, n);
    println!("> - 「破壊された file」= original parse OK かつ corrupted parse NG: {} files",
        (0..n).filter(|&i| syn_ok(&originals[i]) && !syn_ok(&corrupted[i].0)).count());
    println!("> baseline 計測時間: {:.0} ms", t_p.elapsed().as_secs_f64() * 1000.0);
    println!();

    let broken_set: Vec<usize> = (0..n)
        .filter(|&i| syn_ok(&originals[i]) && !syn_ok(&corrupted[i].0))
        .collect();
    let n_broken = broken_set.len();

    println!("## Part A: 修復精度 (K=context 文脈長別)");
    println!();
    println!("| K | 修復提案 | byte-exact | 長一致 | repair で parse 復活 / {} broken |", n_broken);
    println!("|--:|---:|---:|---:|---:|");

    for &k in &[12usize, 20, 32] {
        let mut attempted = 0usize;
        let mut byte_exact = 0usize;
        let mut len_match = 0usize;
        let mut parse_recovered = 0usize;
        let t = Instant::now();
        for i in 0..n {
            let cand_idx = top1[i];
            let cand = &originals[cand_idx];
            let corrupted_b = &corrupted[i].0;
            let pos = corrupted[i].1;
            let deleted = &corrupted[i].2;
            if let Some(repaired) = repair_file(corrupted_b, pos, cand, k) {
                attempted += 1;
                let inserted_len = repaired.len() - corrupted_b.len();
                if inserted_len == deleted.len() {
                    len_match += 1;
                    if &repaired[pos..pos + inserted_len] == deleted.as_slice() {
                        byte_exact += 1;
                    }
                }
                if broken_set.contains(&i) && syn_ok(&repaired) {
                    parse_recovered += 1;
                }
            }
        }
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        let f = |x: usize, d: usize| if d == 0 { 0.0 } else { x as f64 / d as f64 };
        println!("| {} | {:.3} ({}) | {:.3} | {:.3} | {:.3} ({}) [{:.0} ms] |",
            k,
            f(attempted, n), attempted,
            f(byte_exact, n),
            f(len_match, n),
            f(parse_recovered, n_broken), parse_recovered, dt);
    }
    println!();

    // ---------- 各種ブレイクダウン (K=20 fix) ----------
    println!("## Part B: K=20 詳細 (top-1 正解 vs 失敗 別)");
    println!();
    let k = 20usize;
    let mut by_top1_correct = (0usize, 0usize, 0usize, 0usize); // attempted, exact, len, parse_ok
    let mut by_top1_wrong = (0usize, 0usize, 0usize, 0usize);
    let mut total_top1_correct = 0usize;
    let mut total_top1_wrong = 0usize;
    for i in 0..n {
        let is_correct = top1[i] == i;
        if is_correct { total_top1_correct += 1; } else { total_top1_wrong += 1; }
        let cand = &originals[top1[i]];
        let corrupted_b = &corrupted[i].0;
        let pos = corrupted[i].1;
        let deleted = &corrupted[i].2;
        let r = repair_file(corrupted_b, pos, cand, k);
        let bucket = if is_correct { &mut by_top1_correct } else { &mut by_top1_wrong };
        if let Some(repaired) = r {
            bucket.0 += 1;
            let inserted_len = repaired.len() - corrupted_b.len();
            if inserted_len == deleted.len() {
                bucket.2 += 1;
                if &repaired[pos..pos + inserted_len] == deleted.as_slice() {
                    bucket.1 += 1;
                }
            }
            if syn_ok(&repaired) { bucket.3 += 1; }
        }
    }
    println!("| グループ | 数 | 修復試行 | byte-exact | 長一致 | 修復後 parse OK |");
    println!("|----------|---:|---:|---:|---:|---:|");
    let prn = |label: &str, b: (usize, usize, usize, usize), tot: usize| {
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} | {:.3} | {:.3} |",
            label, tot, f(b.0), f(b.1), f(b.2), f(b.3));
    };
    prn("top-1 正解 file", by_top1_correct, total_top1_correct);
    prn("top-1 失敗 file", by_top1_wrong, total_top1_wrong);
    println!();

    // ---------- Part C: 元に戻したらどうなるか (oracle) ----------
    println!("## Part C: Oracle 修復 (deletion を元の文字列で埋め戻し)");
    println!();
    let mut oracle_parse = 0usize;
    for i in 0..n {
        let pos = corrupted[i].1;
        let deleted = &corrupted[i].2;
        let corr = &corrupted[i].0;
        let mut restored = Vec::with_capacity(corr.len() + deleted.len());
        restored.extend_from_slice(&corr[..pos]);
        restored.extend_from_slice(deleted);
        restored.extend_from_slice(&corr[pos..]);
        if syn_ok(&restored) { oracle_parse += 1; }
    }
    println!("- Oracle 修復後 parse 率: {:.3} ({}/{}) ← 上限値", oracle_parse as f64 / n as f64, oracle_parse, n);
    println!("  (= original parse 率と等しいべき)");
    println!();

    println!("=== E133-OUT-END ===");
    let _ = std::io::stdout().flush();
}
