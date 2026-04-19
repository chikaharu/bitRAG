// ---- E127: window=2^n, skip=2^(n/2), padding=cycle ----
//
// E125 の問題: skip=2^(n-1) は scale 5-6 で win 数 7.3, 4.2 まで枯渇
//              scale 7 適用 file 64/200, scale 8 は 21/200
//
// ユーザ提案:
//   skip = 2^(n/2)  ← √window のオーダ。win 数枯渇を緩和
//   padding = cycle ← 短い file も全 scale 適用可能に
//
// scale n の win 数:
//   E125: N / 2^(n-1)         scale 6: N/32  ≈ 4 win
//   E127: N / 2^(n/2)         scale 6: N/8   ≈ 16 win  (4× 増)
//
// padding=cycle: 末尾余りや全体不足を tokens を循環させて埋める

use std::io::Write as IoWr;
use std::time::Instant;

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

fn tokenize(src: &[u8]) -> Vec<u32> {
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
                if src[i] == q { i += 1; break; }
                i += 1;
            }
            out.push((3u32 << 16) | (nhm_u16(&src[s..i]) as u32)); continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'_') { i += 1; }
            out.push((0u32 << 16) | (nhm_u16(&src[s..i]) as u32)); continue;
        }
        if b.is_ascii_digit() {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'.' || src[i] == b'_') { i += 1; }
            out.push((1u32 << 16) | (nhm_u16(&src[s..i]) as u32)); continue;
        }
        out.push((2u32 << 16) | (b as u32)); i += 1;
    }
    out
}

fn tok4(t: u32) -> [u8; 4] {
    [((t >> 24) & 0xFF) as u8, ((t >> 16) & 0xFF) as u8, ((t >> 8) & 0xFF) as u8, (t & 0xFF) as u8]
}

// ============ window 列 ============
// padding mode
#[derive(Clone, Copy, Debug)]
enum Pad { None, Cycle }

// E127 流: window=2^n, skip=2^(n/2)
fn windows_sqrt_skip(tokens: &[u32], n: u32, pad: Pad) -> Vec<u16> {
    let win = 1usize << n;
    let step = 1usize << (n / 2);
    let len = tokens.len();
    if len == 0 { return Vec::new(); }

    let mut out = Vec::new();
    let get = |i: usize| -> u32 {
        match pad {
            Pad::None => tokens[i],
            Pad::Cycle => tokens[i % len],
        }
    };

    let last_start = match pad {
        Pad::None => if len < win { return Vec::new(); } else { len - win },
        // cycle: 全 token を起点にできる (ただし step ごと)
        Pad::Cycle => len.saturating_sub(1),
    };

    let mut i = 0usize;
    loop {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win {
            let idx = i + k;
            // None かつ範囲外なら break
            if matches!(pad, Pad::None) && idx >= len { break; }
            buf.extend_from_slice(&tok4(get(idx)));
        }
        if buf.len() == win * 4 {
            out.push(nhm_u16(&buf));
        }
        if i >= last_start { break; }
        i += step;
    }
    out
}

// 比較対象: E125 流 (skip=2^(n-1), pad=None)
fn windows_e125(tokens: &[u32], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    let step = (1usize << (n - 1)).max(1);
    if tokens.len() < win { return Vec::new(); }
    let mut out = Vec::new();
    let mut i = 0;
    while i + win <= tokens.len() {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win { buf.extend_from_slice(&tok4(tokens[i + k])); }
        out.push(nhm_u16(&buf));
        i += step;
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

fn list_rs(dir: &str, limit: usize) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") { v.push(p); }
        }
    }
    v.sort(); v.truncate(limit); v
}

fn main() {
    println!("=== E127-SQRT-SKIP-OUT-START ===");
    println!("# E127: window=2^n, skip=2^(n/2), padding=cycle");
    println!();
    println!("E125 で scale 5-6 が win 数枯渇 (7.3, 4.2 win/file) → 適用 file が激減");
    println!("対策: skip を √window のオーダにして win 数を維持 + cycle padding で全 file 適用");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs(dir, 200);
    let mut tokens_per: Vec<Vec<u32>> = Vec::new();
    for p in &files {
        let b = std::fs::read(p).unwrap_or_default();
        tokens_per.push(tokenize(&b));
    }
    println!("コーパス: {} files, 平均 token/file: {:.1}",
        files.len(), tokens_per.iter().map(|t| t.len()).sum::<usize>() as f64 / files.len() as f64);
    println!();

    // ---------- Part S: scale 別 win 数比較 (E125 vs E127 vs E127+cycle) ----------
    println!("## Part S: scale 別 window 数 (適用可能 file 数 / 平均 win/file)");
    println!();
    println!("| scale n | win | E125 skip | E127 skip | E125 適用/win | E127 適用/win | E127+cycle 適用/win |");
    println!("|---------|----:|----------:|----------:|-----:|-----:|-----:|");
    for n in 1u32..=10 {
        let win = 1usize << n;
        let s_e125 = (1usize << (n - 1)).max(1);
        let s_e127 = 1usize << (n / 2);

        let mut e125_app = 0; let mut e125_tot = 0;
        let mut e127_app = 0; let mut e127_tot = 0;
        let mut cyc_app = 0; let mut cyc_tot = 0;
        for t in &tokens_per {
            let a = windows_e125(t, n);
            if !a.is_empty() { e125_app += 1; e125_tot += a.len(); }
            let b = windows_sqrt_skip(t, n, Pad::None);
            if !b.is_empty() { e127_app += 1; e127_tot += b.len(); }
            let c = windows_sqrt_skip(t, n, Pad::Cycle);
            if !c.is_empty() { cyc_app += 1; cyc_tot += c.len(); }
        }
        let f = |app: usize, tot: usize| if app == 0 { 0.0 } else { tot as f64 / app as f64 };
        println!("| {} | {} | {} | {} | {}/{:.1} | {}/{:.1} | {}/{:.1} |",
            n, win, s_e125, s_e127,
            e125_app, f(e125_app, e125_tot),
            e127_app, f(e127_app, e127_tot),
            cyc_app,  f(cyc_app, cyc_tot));
    }
    println!();

    // ---------- Part A: 自己マッチ (前半→後半 top-1) ----------
    println!("## Part A: 自己マッチ (前半 → 後半 top-1)");
    println!();
    println!("各方式の単一 scale で評価。E125 (skip=2^(n-1)) と E127 (skip=2^(n/2)) を直接対決");
    println!();

    let halves: Vec<(usize, &[u32], &[u32])> = tokens_per.iter().enumerate()
        .map(|(i, t)| { let m = t.len() / 2; (i, &t[..m], &t[m..]) }).collect();

    fn eval<F: Fn(&[u32]) -> [u64;4]>(halves: &Vec<(usize, &[u32], &[u32])>, fp: F) -> (f64, f64, usize) {
        let pre: Vec<([u64;4], [u64;4])> = halves.iter().map(|(_, a, b)| (fp(a), fp(b))).collect();
        let mut h1 = 0; let mut h5 = 0; let mut tot = 0;
        for (qi, (qfp, _)) in pre.iter().enumerate() {
            if halves[qi].1.len() < 2 { continue; }
            let mut scs: Vec<(u32, usize)> = pre.iter().enumerate()
                .filter(|(ci, _)| halves[*ci].2.len() >= 2)
                .map(|(ci, (_, cfp))| (score256(qfp, cfp), ci)).collect();
            scs.sort_by(|a, b| b.0.cmp(&a.0));
            tot += 1;
            if !scs.is_empty() && scs[0].1 == qi { h1 += 1; }
            if scs.iter().take(5).any(|x| x.1 == qi) { h5 += 1; }
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        (f(h1), f(h5), tot)
    }

    println!("| scale | E125 (skip 2^(n-1)) | E127 (skip 2^(n/2)) | E127+cycle | Δ vs E125 |");
    println!("|-------|--------------------:|--------------------:|-----------:|----------:|");
    for n in 1u32..=8 {
        let t0 = Instant::now();
        let (e125_h, _, _) = eval(&halves, |t| bloom_of(&windows_e125(t, n)));
        let (e127_h, _, _) = eval(&halves, |t| bloom_of(&windows_sqrt_skip(t, n, Pad::None)));
        let (cyc_h, _, _) = eval(&halves, |t| bloom_of(&windows_sqrt_skip(t, n, Pad::Cycle)));
        let _ms = t0.elapsed().as_secs_f64() * 1000.0;
        let delta = cyc_h - e125_h;
        let mark = if delta > 0.02 { " ★" } else { "" };
        println!("| {} | {:.3} | {:.3} | {:.3}{} | {:+.3} |", n, e125_h, e127_h, cyc_h, mark, delta);
    }
    println!();

    // ---------- Part B: マルチスケール集約 (E127+cycle で win 数増えても干渉するか?) ----------
    println!("## Part B: E127+cycle のマルチスケール集約 (win 数増加で干渉が緩和されるか?)");
    println!();
    let scale_sets: Vec<(&str, Vec<u32>)> = vec![
        ("scale {1}",            vec![1]),
        ("scale {1,2}",          vec![1, 2]),
        ("scale {1,2,3}",        vec![1, 2, 3]),
        ("scale {1..4}",         vec![1, 2, 3, 4]),
        ("scale {1..6}",         vec![1, 2, 3, 4, 5, 6]),
        ("scale {1..8}",         vec![1, 2, 3, 4, 5, 6, 7, 8]),
        ("scale {2..6}",         vec![2, 3, 4, 5, 6]),
        ("scale {3..8}",         vec![3, 4, 5, 6, 7, 8]),
    ];
    let fp_multi = |t: &[u32], scales: &[u32], pad: Pad| -> [u64; 4] {
        let mut acc = [0u64; 4];
        for &n in scales {
            let h = windows_sqrt_skip(t, n, pad);
            let b = bloom_of(&h);
            for k in 0..4 { acc[k] ^= b[k]; }
        }
        acc
    };
    println!("| 集約 scales | E125 (XOR) | E127+cycle (XOR) | Δ |");
    println!("|-------------|-----------:|-----------------:|--:|");
    for (lab, scales) in &scale_sets {
        let (e125_h, _, _) = eval(&halves, |t| {
            let mut acc = [0u64;4];
            for &n in scales {
                let h = windows_e125(t, n);
                let b = bloom_of(&h);
                for k in 0..4 { acc[k] ^= b[k]; }
            }
            acc
        });
        let (e127_h, _, _) = eval(&halves, |t| fp_multi(t, scales, Pad::Cycle));
        let delta = e127_h - e125_h;
        let mark = if delta > 0.02 { " ★" } else { "" };
        println!("| {} | {:.3} | {:.3}{} | {:+.3} |", lab, e125_h, e127_h, mark, delta);
    }
    println!();

    // ---------- Part C: 多 channel 独立 score (干渉回避) ----------
    println!("## Part C: 多 channel 独立 score (E127+cycle で各 scale を独立 fp として score 合算)");
    println!();
    let fp_channels = |t: &[u32], scales: &[u32]| -> Vec<[u64; 4]> {
        scales.iter().map(|&n| bloom_of(&windows_sqrt_skip(t, n, Pad::Cycle))).collect()
    };
    fn eval_multi<F: Fn(&[u32]) -> Vec<[u64;4]>>(halves: &Vec<(usize, &[u32], &[u32])>, fp: F) -> f64 {
        let pre: Vec<(Vec<[u64;4]>, Vec<[u64;4]>)> = halves.iter().map(|(_, a, b)| (fp(a), fp(b))).collect();
        let mut h1 = 0; let mut tot = 0;
        for (qi, (qfp, _)) in pre.iter().enumerate() {
            if halves[qi].1.len() < 2 { continue; }
            let mut scs: Vec<(u32, usize)> = pre.iter().enumerate()
                .filter(|(ci, _)| halves[*ci].2.len() >= 2)
                .map(|(ci, (_, cfp))| {
                    let mut s = 0u32; for k in 0..qfp.len() { s += score256(&qfp[k], &cfp[k]); }
                    (s, ci)
                }).collect();
            scs.sort_by(|a, b| b.0.cmp(&a.0));
            tot += 1;
            if !scs.is_empty() && scs[0].1 == qi { h1 += 1; }
        }
        if tot == 0 { 0.0 } else { h1 as f64 / tot as f64 }
    }
    println!("| 集約 scales | XOR 合成 | 独立 channel score |");
    println!("|-------------|---------:|-------------------:|");
    for (lab, scales) in &scale_sets {
        let xor_h = eval_multi(&halves, |t| vec![{
            let mut acc = [0u64;4];
            for &n in scales {
                let h = windows_sqrt_skip(t, n, Pad::Cycle);
                let b = bloom_of(&h);
                for k in 0..4 { acc[k] ^= b[k]; }
            }
            acc
        }]);
        let ch_h = eval_multi(&halves, |t| fp_channels(t, scales));
        println!("| {} | {:.3} | {:.3} |", lab, xor_h, ch_h);
    }
    println!();

    println!("=== E127-SQRT-SKIP-OUT-END ===");
    let _ = std::io::stdout().flush();
}
