// E132: 大規模修復タスク (1000 GitHub 由来 Rust file)
//
// パイプライン:
//   1. cargo dataset から 1000 .rs file ロード (file size 200B..150KB)
//   2. 各 file のランダム位置に 1 deletion (長さ 5..15, 平均 10 char)
//   3. 修復タスク: corrupted file の指紋 → 1000 candidates から top-K 検索
//      正解 (= 削除前の自分自身) を見つけられるか
//
// 指紋: E128 v2 王者 ◆DFP-2ch (token scale 1 + 全ペア DAG {1..4})
//       + E128 v5 ✦✦GP-C (top-5 王者 0.465) も比較
//
// 評価: top-1, top-5, top-10 一致率
//       + Phase 2: 修復文字列生成と類似度

use std::io::Write as IoWr;
use std::time::Instant;

// ==================== NHM ====================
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

// ==================== tokenizer ====================
#[derive(Clone, Debug)]
struct Tok { kind: u8, hash: u16, inner: Vec<u8> }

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
            let inner_lo = i;
            while i < src.len() {
                if src[i] == b'\\' && i + 1 < src.len() { i += 2; continue; }
                if src[i] == q { break; }
                i += 1;
            }
            let inner_hi = i;
            if i < src.len() { i += 1; }
            let whole = &src[s..i];
            let inner = src[inner_lo..inner_hi].to_vec();
            out.push(Tok { kind: 3, hash: nhm_u16(whole), inner }); continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'_') { i += 1; }
            out.push(Tok { kind: 0, hash: nhm_u16(&src[s..i]), inner: Vec::new() }); continue;
        }
        if b.is_ascii_digit() {
            let s = i;
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'.' || src[i] == b'_') { i += 1; }
            out.push(Tok { kind: 1, hash: nhm_u16(&src[s..i]), inner: Vec::new() }); continue;
        }
        out.push(Tok { kind: 2, hash: b as u16, inner: Vec::new() }); i += 1;
    }
    out
}

fn tok4(t: &Tok) -> [u8; 4] {
    [t.kind, 0, ((t.hash >> 8) & 0xFF) as u8, (t.hash & 0xFF) as u8]
}

// ==================== window / Merkle / DFP ====================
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

fn merkle_tree(s1: &[u16], target: u32) -> Vec<u16> {
    if target == 1 { return s1.to_vec(); }
    let mut cur = s1.to_vec();
    for _ in 2..=target {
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

fn pair_combine(si: &[u16], sj: &[u16]) -> Vec<u16> {
    let l = si.len().min(sj.len());
    let mut out = Vec::with_capacity(l * 2);
    for k in 0..l {
        let a = si[k].to_le_bytes();
        let b = sj[k].to_le_bytes();
        out.push(nhm_u16(&[a[0], a[1], b[0], b[1]]));
        let br = sj[l - 1 - k].to_le_bytes();
        out.push(nhm_u16(&[a[0], a[1], br[0], br[1]]));
    }
    out
}

fn merkle_full_pair_dag(s1: &[u16], k_max: u32) -> Vec<u16> {
    let mut layers: Vec<Vec<u16>> = Vec::with_capacity(k_max as usize);
    for sc in 1..=k_max { layers.push(merkle_tree(s1, sc)); }
    let mut out: Vec<u16> = Vec::new();
    for layer in &layers { out.extend_from_slice(layer); }
    for i in 0..layers.len() {
        for j in (i + 1)..layers.len() {
            if layers[i].is_empty() || layers[j].is_empty() { continue; }
            out.extend(pair_combine(&layers[i], &layers[j]));
        }
    }
    out
}

// ==================== bloom & score ====================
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

// ==================== fingerprint methods ====================
fn fp_dfp_2ch(t: &[Tok]) -> Vec<[u64; 4]> {
    let s1 = tokens_window(t, 1);
    vec![bloom_of(&s1), bloom_of(&merkle_full_pair_dag(&s1, 4))]
}

fn fp_b0(t: &[Tok]) -> Vec<[u64; 4]> {
    vec![bloom_of(&tokens_window(t, 1))]
}

// gold padding 版 (E128 v5 王者 top-5)
const GOLD64: u64 = 0x9e37_79b9_7f4a_7c15;
fn gold_tok(i: usize) -> Tok {
    let v = ((i as u64).wrapping_add(1)).wrapping_mul(GOLD64);
    let h = ((v ^ (v >> 32) ^ (v >> 16)) & 0xFFFF) as u16;
    Tok { kind: 2, hash: h, inner: Vec::new() }
}
fn tokens_window_goldpad(toks: &[Tok], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    let nlen = toks.len();
    if nlen == 0 { return Vec::new(); }
    let mut out = Vec::new();
    if nlen < win {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win {
            if k < nlen { buf.extend_from_slice(&tok4(&toks[k])); }
            else { buf.extend_from_slice(&tok4(&gold_tok(k - nlen))); }
        }
        out.push(nhm_u16(&buf));
        return out;
    }
    let mut i = 0;
    while i + win <= nlen {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win { buf.extend_from_slice(&tok4(&toks[i + k])); }
        out.push(nhm_u16(&buf));
        i += 1;
    }
    for s in (nlen - win + 1)..nlen {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win {
            let pos = s + k;
            if pos < nlen { buf.extend_from_slice(&tok4(&toks[pos])); }
            else { buf.extend_from_slice(&tok4(&gold_tok(pos - nlen))); }
        }
        out.push(nhm_u16(&buf));
    }
    out
}
fn fp_gp_c(t: &[Tok]) -> Vec<[u64; 4]> {
    let s1 = tokens_window_goldpad(t, 1);
    let dfp = merkle_full_pair_dag(&s1, 4);
    vec![bloom_of(&s1), bloom_of(&dfp)]
}

// ==================== corruption (deletion) ====================
// LCG 決定論的乱数 (seed 固定で再現性)
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self { Self(seed) }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize { // [lo, hi)
        if hi <= lo { return lo; }
        lo + ((self.next() as usize) % (hi - lo))
    }
}

// 1 file から 1 deletion を行う。返り値: (corrupted_bytes, deletion_pos, deleted_str)
fn make_deletion(src: &[u8], rng: &mut Rng) -> (Vec<u8>, usize, Vec<u8>) {
    if src.len() < 30 { return (src.to_vec(), 0, Vec::new()); }
    let len = rng.range(5, 16); // 5..15, 平均 10
    let max_pos = src.len() - len - 1;
    let pos = rng.range(1, max_pos);
    let deleted = src[pos..pos + len].to_vec();
    let mut out = Vec::with_capacity(src.len() - len);
    out.extend_from_slice(&src[..pos]);
    out.extend_from_slice(&src[pos + len..]);
    (out, pos, deleted)
}

// ==================== 評価本体 ====================
fn main() {
    println!("=== E132-OUT-START ===");
    println!("# E132: 大規模修復タスク (1000 GitHub Rust file)");
    println!();
    println!("コーパス: cargo (rust-lang/cargo) ソースコード");
    println!("corruption: 各 file ランダム 1 位置に 1 deletion (長さ 5..15, 平均 10)");
    println!();

    // ---------- 1. corpus ロード ----------
    let list_path = "/tmp/cargo_rs_candidates.txt";
    let list_str = std::fs::read_to_string(list_path).expect("候補リスト読み込み失敗");
    let paths: Vec<String> = list_str.lines().map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty()).take(1000).collect();
    let target_n = paths.len();
    println!("候補 file 数: {}", target_n);

    let t0 = Instant::now();
    let originals: Vec<Vec<u8>> = paths.iter()
        .map(|p| std::fs::read(p).unwrap_or_default()).collect();
    let originals: Vec<Vec<u8>> = originals.into_iter().filter(|b| b.len() >= 30).collect();
    let n = originals.len();
    println!("ロード完了: {} files ({:.0} ms)", n, t0.elapsed().as_secs_f64() * 1000.0);

    let total_bytes: usize = originals.iter().map(|b| b.len()).sum();
    println!("総 byte: {} ({:.1} MB), 平均: {} bytes/file", total_bytes, total_bytes as f64 / 1e6, total_bytes / n);
    println!();

    // ---------- 2. corruption 注入 ----------
    let mut rng = Rng::new(0xE132_2026_0419);
    let t1 = Instant::now();
    let corrupted: Vec<(Vec<u8>, usize, Vec<u8>)> = originals.iter()
        .map(|b| make_deletion(b, &mut rng)).collect();
    println!("corruption 完了 ({:.0} ms)", t1.elapsed().as_secs_f64() * 1000.0);
    let avg_del: f64 = corrupted.iter().map(|(_, _, d)| d.len()).sum::<usize>() as f64 / n as f64;
    println!("平均 deletion 長: {:.2} char (理論 10)", avg_del);
    println!();

    // ---------- 3. 指紋計算 (3 方式) ----------
    let methods: Vec<(&str, fn(&[Tok]) -> Vec<[u64;4]>)> = vec![
        ("B0 token scale 1 単独", fp_b0),
        ("◆DFP-2ch (E128 v2 王者)", fp_dfp_2ch),
        ("✦✦GP-C (E128 v5 top-5 王者)", fp_gp_c),
    ];

    println!("## 指紋計算 (各方式 × 1000 originals + 1000 corrupted)");
    println!();
    let orig_toks: Vec<Vec<Tok>> = originals.iter().map(|b| tokenize(b)).collect();
    let corr_toks: Vec<Vec<Tok>> = corrupted.iter().map(|(b, _, _)| tokenize(b)).collect();
    println!("平均 token/file (original): {:.0}",
        orig_toks.iter().map(|t| t.len()).sum::<usize>() as f64 / n as f64);
    println!("平均 token/file (corrupted): {:.0}",
        corr_toks.iter().map(|t| t.len()).sum::<usize>() as f64 / n as f64);
    println!();

    // ---------- 4. 修復タスク評価 ----------
    println!("## Part A: 修復タスク (corrupted → 1000 originals から top-K 検索)");
    println!();
    println!("| 方式 | top-1 | top-5 | top-10 | top-20 | 指紋計算 (ms) | 検索 (ms) |");
    println!("|------|------:|------:|-------:|-------:|------:|------:|");

    for (label, fp) in &methods {
        let tfp = Instant::now();
        let orig_fps: Vec<Vec<[u64; 4]>> = orig_toks.iter().map(|t| fp(t)).collect();
        let corr_fps: Vec<Vec<[u64; 4]>> = corr_toks.iter().map(|t| fp(t)).collect();
        let fp_ms = tfp.elapsed().as_secs_f64() * 1000.0;

        let tsr = Instant::now();
        let mut h1 = 0; let mut h5 = 0; let mut h10 = 0; let mut h20 = 0;
        for (qi, qfp) in corr_fps.iter().enumerate() {
            let mut scs: Vec<(u32, usize)> = orig_fps.iter().enumerate()
                .map(|(ci, cfp)| {
                    let mut s = 0u32;
                    for k in 0..qfp.len().min(cfp.len()) {
                        s += score256(&qfp[k], &cfp[k]);
                    }
                    (s, ci)
                }).collect();
            scs.sort_by(|a, b| b.0.cmp(&a.0));
            if !scs.is_empty() && scs[0].1 == qi { h1 += 1; }
            if scs.iter().take(5).any(|x| x.1 == qi) { h5 += 1; }
            if scs.iter().take(10).any(|x| x.1 == qi) { h10 += 1; }
            if scs.iter().take(20).any(|x| x.1 == qi) { h20 += 1; }
        }
        let sr_ms = tsr.elapsed().as_secs_f64() * 1000.0;
        let f = |x: usize| x as f64 / n as f64;
        println!("| {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.0} | {:.0} |",
            label, f(h1), f(h5), f(h10), f(h20), fp_ms, sr_ms);
    }
    println!();

    // ---------- 5. baseline: file size でランク ----------
    println!("## Part B: baseline (random 1000 から正解を引く確率の理論値)");
    println!();
    println!("- 完全ランダム top-1 = 1/{} = {:.4}", n, 1.0 / n as f64);
    println!("- 完全ランダム top-5 = 5/{} = {:.4}", n, 5.0 / n as f64);
    println!("- 完全ランダム top-10 = 10/{} = {:.4}", n, 10.0 / n as f64);
    println!();

    // ---------- 6. corruption 統計 ----------
    println!("## Part C: corruption 統計");
    println!();
    let mut len_buckets = [0usize; 12];
    for (_, _, d) in &corrupted {
        let l = d.len(); let b = if l < 11 { l } else { 11 };
        len_buckets[b] += 1;
    }
    println!("| 削除長 | 数 |");
    println!("|--------|---:|");
    for l in 5..=11 {
        let label = if l == 11 { ">10".to_string() } else { l.to_string() };
        println!("| {} | {} |", label, len_buckets[l]);
    }
    println!();

    println!("=== E132-OUT-END ===");
    let _ = std::io::stdout().flush();
}
