// ---- E126: 4 方向統合 (2 channel / token 種別 / rolling NHM / 修復タスク) ----
//
// 1. 2 channel: scale 1 + Merkle scale 4 を独立 fp として持つ (XOR 干渉回避)
// 2. token 種別 channel: ident / number / punct / string で別 bloom
// 3. rolling NHM: scale 1 hash 列を rolling chain (h_i ^= rotl(h_{i-1}, k))
// 4. 修復タスク: brace span を damage → 最近傍 file の同 path span で復元、rustc verify

use std::process::Command as Cmd;
use std::io::Write as IoWr;
use std::time::Instant;

// ============ NHM ============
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

// ============ tokenizer ============
// kind: 0=ident 1=number 2=punct 3=string
#[derive(Clone, Copy, Debug)]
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
                if src[i] == q { i += 1; break; }
                i += 1;
            }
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
        out.push(Tok { kind: 2, hash: b as u16 });
        i += 1;
    }
    out
}

// ============ window hash ============

fn tok_to_bytes(toks: &[Tok]) -> Vec<u8> {
    let mut b = Vec::with_capacity(toks.len() * 4);
    for t in toks {
        b.push(t.kind);
        b.push(0);
        b.push(((t.hash >> 8) & 0xFF) as u8);
        b.push((t.hash & 0xFF) as u8);
    }
    b
}

// scale 1 hash 列 (window=2 token, skip=1)
fn scale1_hashes(toks: &[Tok]) -> Vec<u16> {
    if toks.len() < 2 { return Vec::new(); }
    let mut out = Vec::with_capacity(toks.len() - 1);
    for i in 0..toks.len() - 1 {
        let buf = tok_to_bytes(&toks[i..i + 2]);
        out.push(nhm_u16(&buf));
    }
    out
}

// rolling NHM 版 scale 1 (h_i ^= rotl(h_{i-1}, 7))
fn scale1_rolling(toks: &[Tok]) -> Vec<u16> {
    let raw = scale1_hashes(toks);
    let mut out = Vec::with_capacity(raw.len());
    let mut prev: u16 = 0;
    for h in raw {
        let mixed = h ^ prev.rotate_left(7);
        out.push(mixed);
        prev = mixed;
    }
    out
}

// Merkle 二分木: scale 1 hash 列 → 隣接 2 つ → scale 2 → ... → scale n
fn merkle_at(scale1: &[u16], target_scale: u32) -> Vec<u16> {
    if target_scale == 1 { return scale1.to_vec(); }
    let mut cur = scale1.to_vec();
    for _ in 2..=target_scale {
        if cur.len() < 2 { return Vec::new(); }
        let mut next = Vec::with_capacity(cur.len() - 1);
        for i in 0..cur.len() - 1 {
            let a = cur[i].to_le_bytes(); let b = cur[i + 1].to_le_bytes();
            next.push(nhm_u16(&[a[0], a[1], b[0], b[1]]));
        }
        cur = next;
    }
    cur
}

// bloom (256bit)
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

// 2 channel score: 各 fp の独立 score を合算
fn score_2ch(a1: &[u64;4], b1: &[u64;4], a2: &[u64;4], b2: &[u64;4]) -> u32 {
    score256(a1, b1) + score256(a2, b2)
}

// 4 channel score (token 種別)
fn score_4ch(a: &[[u64;4]; 4], b: &[[u64;4]; 4]) -> u32 {
    let mut s = 0u32;
    for k in 0..4 { s += score256(&a[k], &b[k]); }
    s
}

// ============ token 種別別 fp ============
fn fp_per_kind(toks: &[Tok]) -> [[u64;4]; 4] {
    let mut out = [[0u64;4]; 4];
    for k in 0..4u8 {
        let sub: Vec<Tok> = toks.iter().filter(|t| t.kind == k).copied().collect();
        let h = scale1_hashes(&sub);
        out[k as usize] = bloom_of(&h);
    }
    out
}

// ============ 修復用: brace span 抽出 ============
#[derive(Clone, Debug)]
struct BraceSpan {
    file_id: usize,
    lo: usize,        // '{' の直後
    hi: usize,        // '}' の直前
    depth: u32,
    path: String,
}

fn extract_braces(src: &[u8], file_id: usize) -> Vec<BraceSpan> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, u32, String)> = Vec::new();
    let mut i = 0;
    let mut in_str: Option<u8> = None;
    let mut in_lc = false; let mut in_bc = false;
    let mut path = String::new();
    while i < src.len() {
        let b = src[i];
        if in_lc { if b == b'\n' { in_lc = false; } i += 1; continue; }
        if in_bc { if b == b'*' && i + 1 < src.len() && src[i + 1] == b'/' { in_bc = false; i += 2; continue; } i += 1; continue; }
        if let Some(q) = in_str {
            if b == b'\\' && i + 1 < src.len() { i += 2; continue; }
            if b == q { in_str = None; }
            i += 1; continue;
        }
        if b == b'"' || b == b'\'' { in_str = Some(b); i += 1; continue; }
        if b == b'/' && i + 1 < src.len() {
            if src[i + 1] == b'/' { in_lc = true; i += 2; continue; }
            if src[i + 1] == b'*' { in_bc = true; i += 2; continue; }
        }
        if b == b'{' {
            let depth = stack.len() as u32;
            stack.push((i + 1, depth, path.clone()));
            path.push('B');
            i += 1; continue;
        }
        if b == b'}' && !stack.is_empty() {
            let (lo, depth, p) = stack.pop().unwrap();
            path.pop();
            out.push(BraceSpan { file_id, lo, hi: i, depth, path: p });
            i += 1; continue;
        }
        if b == b'(' || b == b'[' { i += 1; continue; }
        if b == b')' || b == b']' { i += 1; continue; }
        i += 1;
    }
    out
}

fn rustc_ok(work: &str, file: &str) -> bool {
    let out = format!("{}/_c.rmeta", work);
    let r = Cmd::new("rustc").args(&[
        "--edition","2021","--crate-type","lib","--emit=metadata","-A","warnings","-o",&out,file
    ]).output();
    let _ = std::fs::remove_file(&out);
    matches!(r, Ok(o) if o.status.success())
}

fn splice(src: &[u8], lo: usize, hi: usize, rep: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(src.len() + rep.len());
    o.extend_from_slice(&src[..lo]); o.extend_from_slice(rep); o.extend_from_slice(&src[hi..]);
    o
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

fn rng(s: &mut u64) -> u64 {
    *s ^= *s >> 12; *s ^= *s << 25; *s ^= *s >> 27;
    s.wrapping_mul(0x2545F4914F6CDD1D)
}

fn main() {
    println!("=== E126-CHANNELS-OUT-START ===");
    println!("# E126: 4 方向統合 (2 channel + 種別 channel + rolling NHM + 修復)");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let work = "artifacts/bitrag/experiment-126/work";
    std::fs::create_dir_all(work).ok();
    let files = list_rs(dir, 200);
    let mut sources: Vec<Vec<u8>> = Vec::new();
    let mut tokens_per: Vec<Vec<Tok>> = Vec::new();
    let mut braces: Vec<BraceSpan> = Vec::new();
    for (fid, p) in files.iter().enumerate() {
        let b = std::fs::read(p).unwrap_or_default();
        tokens_per.push(tokenize(&b));
        braces.extend(extract_braces(&b, fid));
        sources.push(b);
    }
    println!("コーパス: {} files, brace span: {}", files.len(), braces.len());
    println!();

    // ============ Part A: 自己マッチ (前半→後半 top-1) で 6 方式比較 ============
    println!("## Part A: 自己マッチ (前半 → 後半 top-1)");
    println!();

    // 各方式の前半/後半 fp を計算
    let halves_pp: Vec<(usize, &[Tok], &[Tok])> = tokens_per.iter().enumerate()
        .map(|(i, t)| { let m = t.len() / 2; (i, &t[..m], &t[m..]) }).collect();

    // 方式 1: scale 1 単独 (E125 ベスト)
    // 方式 2: Merkle scale 4 単独
    // 方式 3: scale 1 + Merkle scale 4 (XOR 1ch)
    // 方式 4: scale 1 + Merkle scale 4 (2 channel 独立 score)
    // 方式 5: rolling NHM scale 1
    // 方式 6: 種別 4 channel (kind 別 scale 1)
    // 方式 7: 全部入り 2ch+rolling+種別 (実験的)

    fn eval_method<F>(
        halves: &Vec<(usize, &[Tok], &[Tok])>,
        compute_fp: F,
    ) -> (f64, f64, f64) where F: Fn(&[Tok]) -> Vec<[u64;4]> {
        let pre: Vec<(Vec<[u64;4]>, Vec<[u64;4]>)> = halves.iter()
            .map(|(_, a, b)| (compute_fp(a), compute_fp(b))).collect();
        let mut hit1 = 0; let mut hit5 = 0; let mut tot = 0;
        for (qi, (qfp, _)) in pre.iter().enumerate() {
            if halves[qi].1.len() < 4 { continue; }
            let mut scs: Vec<(u32, usize)> = pre.iter().enumerate()
                .filter(|(ci, _)| halves[*ci].2.len() >= 4)
                .map(|(ci, (_, cfp))| {
                    let mut s = 0u32;
                    for k in 0..qfp.len() { s += score256(&qfp[k], &cfp[k]); }
                    (s, ci)
                }).collect();
            scs.sort_by(|a, b| b.0.cmp(&a.0));
            tot += 1;
            if !scs.is_empty() && scs[0].1 == qi { hit1 += 1; }
            if scs.iter().take(5).any(|x| x.1 == qi) { hit5 += 1; }
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        (f(hit1), f(hit5), tot as f64)
    }

    let methods: Vec<(&str, Box<dyn Fn(&[Tok]) -> Vec<[u64;4]>>)> = vec![
        ("M1: scale 1 単独 (E125 best)",
            Box::new(|t: &[Tok]| vec![bloom_of(&scale1_hashes(t))])),
        ("M2: Merkle scale 4 単独",
            Box::new(|t: &[Tok]| vec![bloom_of(&merkle_at(&scale1_hashes(t), 4))])),
        ("M3: scale1 + Merkle4 (XOR 1ch)",
            Box::new(|t: &[Tok]| {
                let s1 = bloom_of(&scale1_hashes(t));
                let m4 = bloom_of(&merkle_at(&scale1_hashes(t), 4));
                let mut x = [0u64;4]; for k in 0..4 { x[k] = s1[k] ^ m4[k]; }
                vec![x]
            })),
        ("★M4: scale1 + Merkle4 (2ch 独立)",
            Box::new(|t: &[Tok]| {
                let s1 = scale1_hashes(t);
                vec![bloom_of(&s1), bloom_of(&merkle_at(&s1, 4))]
            })),
        ("M5: rolling NHM scale 1",
            Box::new(|t: &[Tok]| vec![bloom_of(&scale1_rolling(t))])),
        ("★M6: 種別 4 channel (kind 別)",
            Box::new(|t: &[Tok]| {
                let p = fp_per_kind(t);
                vec![p[0], p[1], p[2], p[3]]
            })),
        ("★M7: 全部入り 2ch+rolling+種別",
            Box::new(|t: &[Tok]| {
                let s1 = scale1_hashes(t);
                let r1 = scale1_rolling(t);
                let m4 = merkle_at(&s1, 4);
                let p = fp_per_kind(t);
                vec![bloom_of(&s1), bloom_of(&m4), bloom_of(&r1),
                     p[0], p[1], p[2], p[3]]
            })),
    ];

    println!("| 方式 | top-1 | top-5 | n |");
    println!("|------|------:|------:|--:|");
    for (label, f) in &methods {
        let (h1, h5, n) = eval_method(&halves_pp, |t| f(t));
        println!("| {} | {:.3} | {:.3} | {} |", label, h1, h5, n as usize);
    }
    println!();

    // ============ Part B: rolling NHM の効果 (scale 1 直接 vs rolling) ============
    println!("## Part B: rolling NHM 単独効果 (scale 1 直接 vs rolling)");
    println!();
    let s1 = scale1_hashes(&tokens_per[0]);
    let r1 = scale1_rolling(&tokens_per[0]);
    use std::collections::HashSet;
    // 全 file の hash 列を結合してユニーク数を比較
    let mut s_all: HashSet<u16> = HashSet::new();
    let mut r_all: HashSet<u16> = HashSet::new();
    let mut s_total = 0; let mut r_total = 0;
    for t in &tokens_per {
        let s = scale1_hashes(t); let r = scale1_rolling(t);
        s_total += s.len(); r_total += r.len();
        for h in s { s_all.insert(h); }
        for h in r { r_all.insert(h); }
    }
    println!("(file 0 で長さ確認: scale1={}, rolling={})", s1.len(), r1.len());
    println!();
    println!("| 方式 | 総 hash | distinct | distinct率 |");
    println!("|------|--------:|---------:|----------:|");
    println!("| scale 1 直接 | {} | {} | {:.4} |", s_total, s_all.len(), s_all.len() as f64 / s_total as f64);
    println!("| rolling NHM  | {} | {} | {:.4} |", r_total, r_all.len(), r_all.len() as f64 / r_total as f64);
    println!();

    // ============ Part C: 種別 channel 個別評価 ============
    println!("## Part C: 種別 4 channel の個別寄与");
    println!();
    let kind_label = ["ident", "number", "punct", "string"];
    println!("| kind | top-1 (単独) | 平均 token/file | distinct rate |");
    println!("|------|------:|----:|------:|");
    for k in 0..4u8 {
        let halves: Vec<(Vec<[u64;4]>, Vec<[u64;4]>)> = tokens_per.iter().map(|t| {
            let m = t.len() / 2;
            let a: Vec<Tok> = t[..m].iter().filter(|x| x.kind == k).copied().collect();
            let b: Vec<Tok> = t[m..].iter().filter(|x| x.kind == k).copied().collect();
            (vec![bloom_of(&scale1_hashes(&a))], vec![bloom_of(&scale1_hashes(&b))])
        }).collect();
        let mut hit = 0; let mut tot = 0;
        for (qi, (qfp, _)) in halves.iter().enumerate() {
            if tokens_per[qi].iter().filter(|x| x.kind == k).count() < 4 { continue; }
            let mut best: Option<(u32, usize)> = None;
            for (ci, (_, cfp)) in halves.iter().enumerate() {
                if tokens_per[ci].iter().filter(|x| x.kind == k).count() < 4 { continue; }
                let s = score256(&qfp[0], &cfp[0]);
                if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
            }
            if let Some((_, ci)) = best { tot += 1; if ci == qi { hit += 1; } }
        }
        let r = if tot == 0 { 0.0 } else { hit as f64 / tot as f64 };
        let avg_tok: f64 = tokens_per.iter().map(|t| t.iter().filter(|x| x.kind == k).count() as f64).sum::<f64>() / files.len() as f64;
        let mut all_h: HashSet<u16> = HashSet::new(); let mut tot_h = 0;
        for t in &tokens_per {
            for x in t { if x.kind == k { all_h.insert(x.hash); tot_h += 1; } }
        }
        let dr = if tot_h == 0 { 0.0 } else { all_h.len() as f64 / tot_h as f64 };
        println!("| {} | {:.3} | {:.1} | {:.3} |", kind_label[k as usize], r, avg_tok, dr);
    }
    println!();

    // ============ Part D: 修復タスク (brace span damage → 最近傍 file から復元 → rustc) ============
    println!("## Part D: 修復タスク (brace span damage → 最近傍 file の同 path span で復元)");
    println!();
    println!("E118-E124 と公平比較するため rustc verify 込み。");
    println!("方式: file 全体の fp で最近傍 file を求め、その file の同 path brace span を借用");
    println!();

    // 各 file の fp 計算 (3 方式)
    let fp_m1: Vec<Vec<[u64;4]>> = tokens_per.iter().map(|t| vec![bloom_of(&scale1_hashes(t))]).collect();
    let fp_m4: Vec<Vec<[u64;4]>> = tokens_per.iter().map(|t| {
        let s1 = scale1_hashes(t);
        vec![bloom_of(&s1), bloom_of(&merkle_at(&s1, 4))]
    }).collect();
    let fp_m7: Vec<Vec<[u64;4]>> = tokens_per.iter().map(|t| {
        let s1 = scale1_hashes(t);
        let r1 = scale1_rolling(t);
        let m4 = merkle_at(&s1, 4);
        let p = fp_per_kind(t);
        vec![bloom_of(&s1), bloom_of(&m4), bloom_of(&r1),
             p[0], p[1], p[2], p[3]]
    }).collect();

    // 各 file から brace span を path で indexed
    use std::collections::HashMap;
    let mut by_file_path: Vec<HashMap<String, Vec<usize>>> = vec![HashMap::new(); files.len()];
    for (i, bs) in braces.iter().enumerate() {
        by_file_path[bs.file_id].entry(bs.path.clone()).or_default().push(i);
    }

    let n_trials = 30usize;
    let damage = b" INVALID_TOKEN_XYZ ".to_vec();

    println!("| 方式 | n | orig | broken | **repaired** |");
    println!("|------|---|------|--------|--------------|");

    let try_repair = |label: &str, fps: &Vec<Vec<[u64;4]>>| {
        let mut tot=0; let mut op=0; let mut bp=0; let mut rp=0;
        for t in 0..n_trials {
            let fi = (t * (files.len() / n_trials.max(1))) % files.len();
            let src = &sources[fi];
            if src.is_empty() { continue; }
            // damage: 適度な深さの brace span をランダムに
            let cands: Vec<usize> = (0..braces.len())
                .filter(|&i| braces[i].file_id == fi && braces[i].depth >= 1
                    && braces[i].hi - braces[i].lo >= 8 && braces[i].hi - braces[i].lo <= 200).collect();
            if cands.is_empty() { continue; }
            let mut s = 0xC0FFEE_u64.wrapping_add(t as u64);
            let target = &braces[cands[(rng(&mut s) as usize) % cands.len()]];
            // orig
            let op_p = format!("{}/o_{}.rs", work, t);
            std::fs::write(&op_p, src).ok();
            let opass = rustc_ok(work, &op_p);
            let _ = std::fs::remove_file(&op_p);
            // broken
            let broken = splice(src, target.lo, target.hi, &damage);
            let bp_p = format!("{}/b_{}.rs", work, t);
            std::fs::write(&bp_p, &broken).ok();
            let bpass = rustc_ok(work, &bp_p);
            let _ = std::fs::remove_file(&bp_p);
            // 最近傍 file (file 全体の fp で)
            let qfp = &fps[fi];
            let mut best: Option<(u32, usize)> = None;
            for ci in 0..files.len() {
                if ci == fi { continue; }
                let cfp = &fps[ci];
                let mut sc = 0u32;
                for k in 0..qfp.len() { sc += score256(&qfp[k], &cfp[k]); }
                if best.map_or(true, |(b, _)| sc > b) { best = Some((sc, ci)); }
            }
            let rpass = if let Some((_, ci)) = best {
                // ci の同 path brace span を取得
                if let Some(idxs) = by_file_path[ci].get(&target.path) {
                    if let Some(&bi) = idxs.first() {
                        let cs = &braces[bi];
                        let csrc = &sources[ci];
                        let content = &csrc[cs.lo..cs.hi.min(csrc.len())];
                        let mut padded = Vec::with_capacity(content.len() + 2);
                        padded.push(b' '); padded.extend_from_slice(content); padded.push(b' ');
                        let repaired = splice(src, target.lo, target.hi, &padded);
                        let rp_p = format!("{}/r_{}.rs", work, t);
                        std::fs::write(&rp_p, &repaired).ok();
                        let p = rustc_ok(work, &rp_p);
                        let _ = std::fs::remove_file(&rp_p);
                        p
                    } else { false }
                } else { false }
            } else { false };
            tot += 1;
            if opass { op += 1; }
            if bpass { bp += 1; }
            if rpass { rp += 1; }
        }
        let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
        println!("| {} | {} | {:.3} | {:.3} | **{:.3}** |", label, tot, f(op), f(bp), f(rp));
    };

    try_repair("M1: scale1 単独", &fp_m1);
    try_repair("★M4: scale1 + Merkle4 (2ch)", &fp_m4);
    try_repair("★M7: 全部入り (7 ch)", &fp_m7);
    println!();

    // E118-E124 系統との比較表 (参考値)
    println!("## 参考: 系譜の修復精度 (n=6-30)");
    println!();
    println!("| Exp | 方式 | repaired |");
    println!("|-----|------|---------:|");
    println!("| E118 | leaf-bracket 整合 | 0.625 |");
    println!("| E122 | RecHash + u4×4 | 0.667 |");
    println!("| E123 | NHM bloom + u4×4 (best) | 0.667 |");
    println!("| E124 | bottom-up Merkle | 0.500 |");
    println!();

    println!("=== E126-CHANNELS-OUT-END ===");
    let _ = std::fs::remove_dir_all(work); std::fs::create_dir_all(work).ok();
    let _ = std::io::stdout().flush();
}
