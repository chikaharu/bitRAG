// ---- E125: dyadic token window (leaf 概念廃止) ----
//
// ユーザ提案: leaf パース不要、トークン列に
//   scale n: window = 2^n, skip = 2^(n-1)  (50% overlap)
// で滑らせる
//
// → scale n+1 の window はちょうど scale n の連続 2 window を含む
//   = 二分木 Merkle 構造が **パース無し** で得られる
//
// 各 scale の window から NHM16 hash を取り、それらを bloom に投入。
// scale 1..K の bloom を 256bit fp に集約する。
//
// 評価: ファイル全体 fp + 「ファイル前半 vs 後半」の自己マッチで識別力測定。
// + scale ablation でどの scale が効くかを切り分け。

use std::io::Write as IoWr;
use std::time::Instant;

// ============ NHM (E56-E57 公式) ============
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

fn nhm_u16(data: &[u8]) -> u16 {
    let (h, l) = nhm(data);
    ((h as u16) << 8) | (l as u16)
}

// ============ tokenizer (簡易) ============
// kind: 0=ident/keyword, 1=number, 2=punct (1-byte), 3=string (短縮)
// trick: token は (kind, hash16) の 4 byte として扱う

fn tokenize(src: &[u8]) -> Vec<u32> {
    let mut out = Vec::with_capacity(src.len() / 3);
    let mut i = 0;
    while i < src.len() {
        let b = src[i];
        if b.is_ascii_whitespace() { i += 1; continue; }
        // line comment
        if b == b'/' && i + 1 < src.len() && src[i + 1] == b'/' {
            while i < src.len() && src[i] != b'\n' { i += 1; }
            continue;
        }
        // block comment
        if b == b'/' && i + 1 < src.len() && src[i + 1] == b'*' {
            i += 2;
            while i + 1 < src.len() && !(src[i] == b'*' && src[i + 1] == b'/') { i += 1; }
            i = (i + 2).min(src.len());
            continue;
        }
        // string
        if b == b'"' || b == b'\'' {
            let q = b;
            let s = i;
            i += 1;
            while i < src.len() {
                if src[i] == b'\\' && i + 1 < src.len() { i += 2; continue; }
                if src[i] == q { i += 1; break; }
                i += 1;
            }
            let slice = &src[s..i];
            out.push(((3u32) << 16) | (nhm_u16(slice) as u32));
            continue;
        }
        // identifier / keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'_') { i += 1; }
            out.push(((0u32) << 16) | (nhm_u16(&src[s..i]) as u32));
            continue;
        }
        // number
        if b.is_ascii_digit() {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'.' || src[i] == b'_') { i += 1; }
            out.push(((1u32) << 16) | (nhm_u16(&src[s..i]) as u32));
            continue;
        }
        // punct (1-byte ascii)
        out.push(((2u32) << 16) | (b as u32));
        i += 1;
    }
    out
}

// token 列を byte stream に展開 (NHM 入力用)
fn tokens_to_bytes(tokens: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(tokens.len() * 4);
    for &t in tokens {
        out.push(((t >> 24) & 0xFF) as u8);
        out.push(((t >> 16) & 0xFF) as u8);
        out.push(((t >> 8) & 0xFF) as u8);
        out.push((t & 0xFF) as u8);
    }
    out
}

// ============ dyadic windows ============
// scale n: window = 2^n tokens, skip = 2^(n-1) tokens

fn windows_at_scale(tokens: &[u32], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    let step = (1usize << (n - 1)).max(1);
    if tokens.len() < win { return Vec::new(); }
    let mut out = Vec::with_capacity((tokens.len() - win) / step + 1);
    let mut i = 0;
    while i + win <= tokens.len() {
        // window 内 token を bytes 化して NHM
        let mut buf = Vec::with_capacity(win * 4);
        for &t in &tokens[i..i + win] {
            buf.push(((t >> 24) & 0xFF) as u8);
            buf.push(((t >> 16) & 0xFF) as u8);
            buf.push(((t >> 8) & 0xFF) as u8);
            buf.push((t & 0xFF) as u8);
        }
        out.push(nhm_u16(&buf));
        i += step;
    }
    out
}

// scale n の hash 列 → 256bit bloom (各 hash の (hi,lo) 2 つを bit 位置に)
fn bloom_of_hashes(hashes: &[u16]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    for &h in hashes {
        let hi = (h >> 8) as usize;
        let lo = (h & 0xFF) as usize;
        bits[hi / 64] |= 1u64 << (hi % 64);
        bits[lo / 64] |= 1u64 << (lo % 64);
        // さらに nibble cross-bit (E123 流)
        let n0 = ((h >> 12) & 0xF) as u64;
        let n1 = ((h >> 8)  & 0xF) as u64;
        let n2 = ((h >> 4)  & 0xF) as u64;
        let n3 = ( h        & 0xF) as u64;
        for n in [n0, n1, n2, n3] {
            let bit = (n.wrapping_mul(0x9e37) & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// scale 1..K の bloom を 1 つの 256bit に集約 (XOR で合成)
fn fp_multiscale(tokens: &[u32], scales: &[u32]) -> [u64; 4] {
    let mut acc = [0u64; 4];
    for &n in scales {
        let h = windows_at_scale(tokens, n);
        let b = bloom_of_hashes(&h);
        for k in 0..4 { acc[k] ^= b[k]; }
    }
    acc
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
    println!("=== E125-DYADIC-OUT-START ===");
    println!("# E125: dyadic token window (leaf パース廃止)");
    println!();
    println!("構造: tokenize → 各 scale n で window=2^n / skip=2^(n-1) (50% overlap)");
    println!("  scale n+1 window = scale n の連続 2 window を完全に含む = 二分木構造");
    println!("  各 window の NHM16 を bloom に投入、scale 1..K を XOR 合成で 256bit fp");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs(dir, 200);
    let mut sources: Vec<Vec<u8>> = Vec::new();
    let mut tokens_per: Vec<Vec<u32>> = Vec::new();
    for p in &files {
        let b = std::fs::read(p).unwrap_or_default();
        sources.push(b.clone());
        tokens_per.push(tokenize(&b));
    }
    println!("コーパス: {} files", files.len());
    let total_tok: usize = tokens_per.iter().map(|t| t.len()).sum();
    let avg_tok = total_tok as f64 / files.len() as f64;
    println!("token 数: 合計 {}, 平均/file {:.1}", total_tok, avg_tok);
    let max_tok = tokens_per.iter().map(|t| t.len()).max().unwrap_or(0);
    let min_tok = tokens_per.iter().map(|t| t.len()).min().unwrap_or(0);
    println!("token: max {}, min {}", max_tok, min_tok);
    println!();

    // ---------- Part S: scale 別 window 数分布 ----------
    println!("## Part S: scale 別 window 数分布");
    println!();
    println!("| scale n | window=2^n | skip=2^(n-1) | 平均 win/file | 適用可能 file 数 |");
    println!("|---------|------------|---------------|----------------|-------------------|");
    for n in 1u32..=8 {
        let win = 1usize << n;
        let step = 1usize << (n - 1);
        let mut total = 0usize; let mut applicable = 0usize;
        for t in &tokens_per {
            if t.len() >= win {
                applicable += 1;
                total += (t.len() - win) / step + 1;
            }
        }
        let avg = if applicable == 0 { 0.0 } else { total as f64 / applicable as f64 };
        println!("| {} | {} | {} | {:.1} | {} |", n, win, step, avg, applicable);
    }
    println!();

    // ---------- Part A: マルチスケール集約 fp で同 file 検索 ----------
    // 各 file を前半/後半に分割。前半 fp でクエリして、自分の後半が top-1 か?
    println!("## Part A: 同 file 自己マッチ (前半 → 後半 top-1)");
    println!();
    println!("各 file の token 列を前半/後半に二分。前半の fp をクエリにして、");
    println!("全 file の後半 fp 集合から最近傍を取り、自分の後半が top-1 か測定。");
    println!("→ 「同じファイル由来コード片を識別できるか」のクラスタリング能力");
    println!();

    let scale_sets: Vec<(&str, Vec<u32>)> = vec![
        ("scale {1}",            vec![1]),
        ("scale {2}",            vec![2]),
        ("scale {3}",            vec![3]),
        ("scale {4}",            vec![4]),
        ("scale {5}",            vec![5]),
        ("scale {6}",            vec![6]),
        ("scale {1,2,3}",        vec![1, 2, 3]),
        ("scale {2,3,4}",        vec![2, 3, 4]),
        ("scale {3,4,5}",        vec![3, 4, 5]),
        ("scale {1..6} all",     vec![1, 2, 3, 4, 5, 6]),
        ("scale {2..7} all",     vec![2, 3, 4, 5, 6, 7]),
    ];

    println!("| 名前 | top-1 自己一致率 | top-1 同 file 率 (vs 単純) | ms |");
    println!("|------|-------------------|------------------------------|----|");
    for (label, scales) in &scale_sets {
        let t0 = Instant::now();
        // 前半 / 後半 fp
        let halves: Vec<([u64;4], [u64;4])> = tokens_per.iter().map(|t| {
            let mid = t.len() / 2;
            (fp_multiscale(&t[..mid], scales), fp_multiscale(&t[mid..], scales))
        }).collect();
        let mut hit = 0; let mut tot = 0;
        for (qi, (qfp, _)) in halves.iter().enumerate() {
            // skip if too short
            if tokens_per[qi].len() < 4 { continue; }
            let mut best: Option<(u32, usize)> = None;
            for (ci, (_, cfp)) in halves.iter().enumerate() {
                if tokens_per[ci].len() < 4 { continue; }
                let s = score256(qfp, cfp);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
            }
            if let Some((_, ci)) = best { tot += 1; if ci == qi { hit += 1; } }
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let r = if tot == 0 { 0.0 } else { hit as f64 / tot as f64 };
        // baseline: 全 fp が同じ場合 1/tot, ランダム = 1/n
        let baseline = 1.0 / tot.max(1) as f64;
        let ratio = r / baseline.max(1e-9);
        println!("| {} | {:.3} | {:.0}× ランダム | {:.0} |", label, r, ratio, ms);
    }
    println!();

    // ---------- Part B: 二分木再帰 (scale n hash 列を並べて scale n+1 の hash に) ----------
    println!("## Part B: 真の二分木 Merkle (scale n hash 列を 2 つずつ取って scale n+1 の hash)");
    println!();
    println!("通常: 各 scale でトークン列を直接走査 → window hash");
    println!("Merkle: scale 1 hash 列を 2 個ずつ束ねて scale 2 hash → 再帰");
    println!("        計算量を log で抑えつつ深い階層情報を圧縮内包");
    println!();

    fn merkle_hashes(tokens: &[u32], max_scale: u32) -> Vec<Vec<u16>> {
        let mut out: Vec<Vec<u16>> = Vec::new();
        let h1 = windows_at_scale(tokens, 1);
        out.push(h1);
        for _ in 2..=max_scale {
            let prev = out.last().unwrap();
            // 隣接 hash 2 つ (50% overlap = step 1) を結合して NHM
            if prev.len() < 2 { out.push(Vec::new()); continue; }
            let mut next = Vec::with_capacity(prev.len() - 1);
            for i in 0..prev.len() - 1 {
                let a = prev[i].to_le_bytes();
                let b = prev[i + 1].to_le_bytes();
                let buf = [a[0], a[1], b[0], b[1]];
                next.push(nhm_u16(&buf));
            }
            out.push(next);
        }
        out
    }

    fn fp_merkle(tokens: &[u32], scales: &[u32], max: u32) -> [u64; 4] {
        let layers = merkle_hashes(tokens, max);
        let mut acc = [0u64; 4];
        for &n in scales {
            let idx = (n as usize).saturating_sub(1);
            if idx < layers.len() {
                let b = bloom_of_hashes(&layers[idx]);
                for k in 0..4 { acc[k] ^= b[k]; }
            }
        }
        acc
    }

    println!("| 名前 | top-1 自己一致率 | ms | window 計算量 |");
    println!("|------|-------------------|----|-----------------|");
    for (label, scales) in &scale_sets {
        let max_s = *scales.iter().max().unwrap_or(&1);
        let t0 = Instant::now();
        let halves: Vec<([u64;4], [u64;4])> = tokens_per.iter().map(|t| {
            let mid = t.len() / 2;
            (fp_merkle(&t[..mid], scales, max_s), fp_merkle(&t[mid..], scales, max_s))
        }).collect();
        let mut hit = 0; let mut tot = 0;
        for (qi, (qfp, _)) in halves.iter().enumerate() {
            if tokens_per[qi].len() < 4 { continue; }
            let mut best: Option<(u32, usize)> = None;
            for (ci, (_, cfp)) in halves.iter().enumerate() {
                if tokens_per[ci].len() < 4 { continue; }
                let s = score256(qfp, cfp);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
            }
            if let Some((_, ci)) = best { tot += 1; if ci == qi { hit += 1; } }
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let r = if tot == 0 { 0.0 } else { hit as f64 / tot as f64 };
        println!("| {} | {:.3} | {:.0} | O(N + N/2 + N/4 + ...) ≈ O(N) |", label, r, ms);
    }
    println!();

    // ---------- Part C: 直接走査 vs Merkle 二分木 (同条件比較) ----------
    println!("## Part C: 直接走査 vs Merkle 二分木 (scale {{2,3,4,5}} で対決)");
    println!();
    let scales_cmp = vec![2u32, 3, 4, 5];
    let max_s = 5u32;
    // 直接
    let halves_d: Vec<([u64;4], [u64;4])> = tokens_per.iter().map(|t| {
        let mid = t.len() / 2;
        (fp_multiscale(&t[..mid], &scales_cmp), fp_multiscale(&t[mid..], &scales_cmp))
    }).collect();
    // Merkle
    let halves_m: Vec<([u64;4], [u64;4])> = tokens_per.iter().map(|t| {
        let mid = t.len() / 2;
        (fp_merkle(&t[..mid], &scales_cmp, max_s), fp_merkle(&t[mid..], &scales_cmp, max_s))
    }).collect();
    let eval = |halves: &Vec<([u64;4], [u64;4])>| -> (f64, f64) {
        let mut hit = 0; let mut top5 = 0; let mut tot = 0;
        for (qi, (qfp, _)) in halves.iter().enumerate() {
            if tokens_per[qi].len() < 4 { continue; }
            let mut scs: Vec<(u32, usize)> = halves.iter().enumerate()
                .filter(|(ci, _)| tokens_per[*ci].len() >= 4)
                .map(|(ci, (_, cfp))| (score256(qfp, cfp), ci)).collect();
            scs.sort_by(|a, b| b.0.cmp(&a.0));
            tot += 1;
            if !scs.is_empty() && scs[0].1 == qi { hit += 1; }
            if scs.iter().take(5).any(|x| x.1 == qi) { top5 += 1; }
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        (f(hit), f(top5))
    };
    let (d1, d5) = eval(&halves_d);
    let (m1, m5) = eval(&halves_m);
    println!("| 方式 | top-1 | top-5 |");
    println!("|------|------:|------:|");
    println!("| 直接走査 (各 scale で window 列を作る) | {:.3} | {:.3} |", d1, d5);
    println!("| Merkle 二分木 (scale 1 から再帰結合)   | {:.3} | {:.3} |", m1, m5);
    println!();

    println!("=== E125-DYADIC-OUT-END ===");
    let _ = std::io::stdout().flush();
}
