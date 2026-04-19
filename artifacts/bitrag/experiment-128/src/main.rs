// ---- E128: string × dyadic + DAG 親子拡張 (統合版) ----
//
// 2 つの提案を 1 実験に統合:
//   (1) string token を内部 byte 列で dyadic 展開 (E126 string 0.214 の深掘り)
//        - 1 string → 複数 hash で bloom を密に
//        - scale {1}, {1,2,3}, {1..4} 各種 + 独立 channel / XOR 1ch を比較
//   (2) Merkle 木 → DAG 拡張 (親に祖父 skip-edge / 多重 stride union / cross-scale XOR)
//        - E125 二分木: scale n+1[i] = NHM(scale_n[i] || scale_n[i+1])
//        - DAG (D1):    scale n+1[i] = NHM(child[i] || child[i+1] || grand[2i])
//        - 多重 stride: scale n を stride 1, 2, 4 で union
//
// 評価: 200 file 自己マッチ (前半→後半 top-1/top-5)
// 補助: string 長さ分布 / 文字種統計 / hash 統計 / DAG vs Tree 直接対決 / 確認用 ident 内部

use std::io::Write as IoWr;
use std::time::Instant;
use std::collections::HashSet;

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

// ============ tokenizer (string 内部 bytes も保持) ============
#[derive(Clone, Debug)]
struct Tok {
    kind: u8,           // 0=ident 1=number 2=punct 3=string
    hash: u16,          // E126 互換: 全体の NHM16
    inner: Vec<u8>,     // string の内部 bytes (引用符除く), 他は空
}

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
            if i < src.len() { i += 1; } // skip closing quote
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

// ============ string 内部 dyadic ============
// 各 string の内部 byte 列に対して scale n=1..K で window=2^n, skip=2^(n-1)
// で hash 列を生成。短い string (len < window) は内部全体で 1 hash。
fn string_inner_dyadic(inner: &[u8], scales: &[u32]) -> Vec<u16> {
    // E128 v3 (ユーザ要求): skip=1 固定 (完全 overlap)
    //   旧 skip=2^(n-1) → 新 skip=1
    //   inner.len() >= win なら window 展開 (1 byte ずつスライド)
    //   inner.len() <  win なら inner 全体を 1 hash として寄与
    let mut out = Vec::new();
    if inner.is_empty() { return out; }
    for &n in scales {
        let win = 1usize << n;
        if inner.len() < win {
            out.push(nhm_u16(inner));
            continue;
        }
        let mut i = 0;
        while i + win <= inner.len() {
            out.push(nhm_u16(&inner[i..i + win]));
            i += 1; // ★ skip=1 固定
        }
    }
    out
}

// ファイル内全 string token から指定 scale (単独) の hash 列を集約
fn file_string_hashes(toks: &[Tok], scale: u32) -> Vec<u16> {
    let mut out = Vec::new();
    for t in toks.iter().filter(|t| t.kind == 3) {
        out.extend(string_inner_dyadic(&t.inner, &[scale]));
    }
    out
}

// ============ token 列 dyadic (E128 v3: skip=1 固定) ============
fn tokens_window(toks: &[Tok], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    if toks.len() < win { return Vec::new(); }
    let mut out = Vec::new();
    let mut i = 0;
    while i + win <= toks.len() {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win { buf.extend_from_slice(&tok4(&toks[i + k])); }
        out.push(nhm_u16(&buf));
        i += 1; // ★ skip=1 固定 (旧 skip=2^(n-1))
    }
    out
}

// ============ E128 v5: gold 配列 padding ============
//
// ユーザ要求: padding に gold 配列
// 黄金比 constant 0x9e3779b97f4a7c15 (Knuth Φ⁻¹ × 2^64) で Weyl 列を生成
// 低不一致 (low-discrepancy) で「自分自身 cycle」より多様な padding になる
//
// gold_seq(i) は決定論的・整数のみ・float 無し
const GOLD64: u64 = 0x9e37_79b9_7f4a_7c15;

fn gold_tok(i: usize) -> Tok {
    let v = ((i as u64).wrapping_add(1)).wrapping_mul(GOLD64);
    let h = ((v ^ (v >> 32) ^ (v >> 16)) & 0xFFFF) as u16;
    Tok { kind: 2, hash: h, inner: Vec::new() }
}

// gold padding 付きの token window: N < win のとき gold で win 個埋める
// N >= win では通常の skip=1 線形 window
fn tokens_window_goldpad(toks: &[Tok], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    let nlen = toks.len();
    if nlen == 0 { return Vec::new(); }
    let mut out = Vec::new();
    if nlen < win {
        // file 全体 + gold で win 個確保 (1 hash のみ生成)
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win {
            if k < nlen { buf.extend_from_slice(&tok4(&toks[k])); }
            else { buf.extend_from_slice(&tok4(&gold_tok(k - nlen))); }
        }
        out.push(nhm_u16(&buf));
        return out;
    }
    // N >= win: 通常 + 末尾も gold padding でカバー (skip=1 全位置)
    let mut i = 0;
    while i + win <= nlen {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win { buf.extend_from_slice(&tok4(&toks[i + k])); }
        out.push(nhm_u16(&buf));
        i += 1;
    }
    // 末尾 padding: i = nlen-win+1 .. nlen-1 まで gold で延長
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

// gold padding 付きの string 内部 byte window
fn string_inner_goldpad(inner: &[u8], scales: &[u32]) -> Vec<u16> {
    if inner.is_empty() { return Vec::new(); }
    let nlen = inner.len();
    let mut out = Vec::new();
    for &n in scales {
        let win = 1usize << n;
        if nlen < win {
            let mut buf = Vec::with_capacity(win);
            for k in 0..win {
                if k < nlen { buf.push(inner[k]); }
                else {
                    let v = ((k - nlen) as u64).wrapping_add(1).wrapping_mul(GOLD64);
                    buf.push((v >> 56) as u8);
                }
            }
            out.push(nhm_u16(&buf));
            continue;
        }
        let mut i = 0;
        while i + win <= nlen {
            out.push(nhm_u16(&inner[i..i + win]));
            i += 1;
        }
        // 末尾 gold padding (skip=1 全位置)
        for s in (nlen - win + 1)..nlen {
            let mut buf = Vec::with_capacity(win);
            for k in 0..win {
                let pos = s + k;
                if pos < nlen { buf.push(inner[pos]); }
                else {
                    let v = ((pos - nlen) as u64).wrapping_add(1).wrapping_mul(GOLD64);
                    buf.push((v >> 56) as u8);
                }
            }
            out.push(nhm_u16(&buf));
        }
    }
    out
}

// ============ E128 v4: 環状 (cyclic) token window ============
//
// ユーザ要求: 環状トークンウィンドウサイズ 2..32, skip=1
//   末尾 → 先頭に wrap、全 token が同じ回数 window に含まれる
//   出力長は常に N (toks.len()), N < win でも循環で win 個取れる
fn tokens_cyclic_window(toks: &[Tok], win: usize) -> Vec<u16> {
    if toks.is_empty() { return Vec::new(); }
    let n = toks.len();
    let mut out = Vec::with_capacity(n);
    for start in 0..n {
        let mut buf = Vec::with_capacity(win * 4);
        for k in 0..win {
            let idx = (start + k) % n; // wrap-around
            buf.extend_from_slice(&tok4(&toks[idx]));
        }
        out.push(nhm_u16(&buf));
    }
    out
}

// 環状 u16 配列 window (親配列を再 hash する用)
fn u16_cyclic_window(arr: &[u16], win: usize) -> Vec<u16> {
    if arr.is_empty() { return Vec::new(); }
    let n = arr.len();
    let mut out = Vec::with_capacity(n);
    for start in 0..n {
        let mut buf = Vec::with_capacity(win * 2);
        for k in 0..win {
            let idx = (start + k) % n;
            let b = arr[idx].to_le_bytes();
            buf.push(b[0]); buf.push(b[1]);
        }
        out.push(nhm_u16(&buf));
    }
    out
}

// ============ DAG 集約 (本実験の中核) ============
//
// scale 1 hash 列 → 各 scale を生成 (3 方式)

// 方式 T (Tree, baseline E125): 二分木 Merkle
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

// 方式 D1: 祖父 skip-edge (修正版 / architect 指摘反映)
//
// 修正点:
//   - sc=2 では祖父が存在しないので Tree と同じ 2 項マージのみ
//   - sc>=3 でのみ祖父 edge を追加
//   - g_idx は範囲外なら祖父 edge を入れない (clamping 重複を避ける)
//
//   sc>=3: scale n+1[i] = NHM(child[i] || child[i+1] || grand[2*i+1])
//          祖父 (= scale n-1) の中央寄り位置 2*i+1 を使用、範囲外なら skip
fn merkle_dag_skip(s1: &[u16], target: u32) -> Vec<u16> {
    if target == 1 { return s1.to_vec(); }
    let mut layers: Vec<Vec<u16>> = vec![s1.to_vec()];
    for sc in 2..=target {
        let prev = &layers[layers.len() - 1];
        if prev.len() < 2 { layers.push(Vec::new()); continue; }
        let mut next = Vec::with_capacity(prev.len() - 1);
        if sc == 2 || layers.len() < 2 {
            // 祖父が無い: Tree と同じ 2 項マージ
            for i in 0..prev.len() - 1 {
                let a = prev[i].to_le_bytes(); let b = prev[i + 1].to_le_bytes();
                next.push(nhm_u16(&[a[0], a[1], b[0], b[1]]));
            }
        } else {
            let grand = &layers[layers.len() - 2];
            for i in 0..prev.len() - 1 {
                let a = prev[i].to_le_bytes(); let b = prev[i + 1].to_le_bytes();
                let g_idx = 2 * i + 1;
                if g_idx < grand.len() {
                    let g = grand[g_idx].to_le_bytes();
                    next.push(nhm_u16(&[a[0], a[1], b[0], b[1], g[0], g[1]]));
                } else {
                    // 範囲外は祖父 edge 無しの Tree マージ (clamping せず)
                    next.push(nhm_u16(&[a[0], a[1], b[0], b[1]]));
                }
            }
        }
        layers.push(next);
    }
    layers.into_iter().last().unwrap_or_default()
}

// ============ 方式 DFP: 全ペア DAG (完全グラフ) ============
//
// ユーザ要求: 1→2→3→4 (鎖) でなく {1:2, 1:3, 1:4, 2:3, 2:4, 3:4} (全ペア)
//
// scale 1..K の Merkle hash 列を {S_1, S_2, ..., S_K} として、
// 全 i<j ペアについて pair_combine(S_i, S_j) を生成し union。
// 線形鎖 (k → k+1) のみだった E125 系を完全グラフに拡張。
//
// pair_combine(S_i, S_j):
//   位置揃えのため、両方の長さの最小値 L = min(|S_i|, |S_j|) を取り、
//   k=0..L-1 について NHM(S_i[k] || S_j[k]) を生成。
//   さらに k=0..L-1 について NHM(S_i[k] || S_j[L-1-k]) も生成 (反転 zip)
//   → 1 ペアあたり 2L 個の cross-scale hash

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

// 全ペア DAG: scale 1..K の Merkle 列を全部生成、全 C(K,2) ペアで union
fn merkle_full_pair_dag(s1: &[u16], k_max: u32) -> Vec<u16> {
    // 各 scale の hash 列を生成
    let mut layers: Vec<Vec<u16>> = Vec::with_capacity(k_max as usize);
    for sc in 1..=k_max { layers.push(merkle_tree(s1, sc)); }
    let mut out: Vec<u16> = Vec::new();
    // 線形鎖 self も入れる (各 scale 単独の hash 列)
    for layer in &layers { out.extend_from_slice(layer); }
    // 全 i<j ペア
    for i in 0..layers.len() {
        for j in (i + 1)..layers.len() {
            if layers[i].is_empty() || layers[j].is_empty() { continue; }
            out.extend(pair_combine(&layers[i], &layers[j]));
        }
    }
    out
}

// 方式 D2: 多重 stride union (scale n を stride 1, 2, 4 で全部生成して union)
// Merkle 木とは別に、scale 1 を作るときに stride を変えて多経路 hash 列を作る
fn tokens_window_multi_stride(toks: &[Tok], n: u32) -> Vec<u16> {
    let win = 1usize << n;
    if toks.len() < win { return Vec::new(); }
    let mut out = Vec::new();
    let strides: Vec<usize> = vec![1, (win / 2).max(1), (win / 4).max(1)];
    let mut seen: HashSet<usize> = HashSet::new();
    for &step in &strides {
        if !seen.insert(step) { continue; }
        let mut i = 0;
        while i + win <= toks.len() {
            let mut buf = Vec::with_capacity(win * 4);
            for k in 0..win { buf.extend_from_slice(&tok4(&toks[i + k])); }
            out.push(nhm_u16(&buf));
            i += step;
        }
    }
    out
}

// ============ bloom & score ============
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

// kind 別 fp (E126 M6 baseline)
fn fp_per_kind(toks: &[Tok]) -> [[u64; 4]; 4] {
    let mut out = [[0u64; 4]; 4];
    for k in 0..4u8 {
        let sub: Vec<Tok> = toks.iter().filter(|t| t.kind == k).cloned().collect();
        out[k as usize] = bloom_of(&tokens_window(&sub, 1));
    }
    out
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

fn eval_method<F>(halves: &Vec<(usize, &[Tok], &[Tok])>, fp: F) -> (f64, f64, usize)
where F: Fn(&[Tok]) -> Vec<[u64; 4]> {
    let pre: Vec<(Vec<[u64; 4]>, Vec<[u64; 4]>)> = halves.iter()
        .map(|(_, a, b)| (fp(a), fp(b))).collect();
    let mut h1 = 0; let mut h5 = 0; let mut tot = 0;
    for (qi, (qfp, _)) in pre.iter().enumerate() {
        if halves[qi].1.len() < 2 { continue; }
        let mut scs: Vec<(u32, usize)> = pre.iter().enumerate()
            .filter(|(ci, _)| halves[*ci].2.len() >= 2)
            .map(|(ci, (_, cfp))| {
                let mut s = 0u32;
                for k in 0..qfp.len() { s += score256(&qfp[k], &cfp[k]); }
                (s, ci)
            }).collect();
        scs.sort_by(|a, b| b.0.cmp(&a.0));
        tot += 1;
        if !scs.is_empty() && scs[0].1 == qi { h1 += 1; }
        if scs.iter().take(5).any(|x| x.1 == qi) { h5 += 1; }
    }
    let f = |x: usize| if tot == 0 { 0.0 } else { x as f64 / tot as f64 };
    (f(h1), f(h5), tot)
}

// hash 統計 (distinct 率 / 平均 hash/file)
fn hash_stats<F>(tokens_per: &[Vec<Tok>], gen_hashes: F) -> (f64, f64)
where F: Fn(&[Tok]) -> Vec<u16> {
    let mut all: HashSet<u16> = HashSet::new();
    let mut total = 0usize;
    for t in tokens_per {
        let h = gen_hashes(t);
        total += h.len();
        for x in h { all.insert(x); }
    }
    let avg = if tokens_per.is_empty() { 0.0 } else { total as f64 / tokens_per.len() as f64 };
    let distinct_rate = if total == 0 { 0.0 } else { all.len() as f64 / total as f64 };
    (distinct_rate, avg)
}

fn main() {
    println!("=== E128-STRING-DAG-OUT-START ===");
    println!("# E128: string × dyadic + DAG 親子拡張 (統合版)");
    println!();
    println!("2 つの提案を統合:");
    println!("  (1) string token の内部 byte 列 dyadic で 1 string → 多特徴");
    println!("  (2) Merkle 木 → DAG (親に祖父 skip-edge / 多重 stride union)");
    println!();

    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs(dir, 200);
    let mut tokens_per: Vec<Vec<Tok>> = Vec::new();
    for p in &files {
        let b = std::fs::read(p).unwrap_or_default();
        tokens_per.push(tokenize(&b));
    }
    let total_tok: usize = tokens_per.iter().map(|t| t.len()).sum();
    let total_str: usize = tokens_per.iter().map(|t| t.iter().filter(|x| x.kind == 3).count()).sum();
    println!("コーパス: {} files, 平均 token/file: {:.1}, 平均 string/file: {:.2}",
        files.len(),
        total_tok as f64 / files.len() as f64,
        total_str as f64 / files.len() as f64);
    println!();

    // ---------- Part S: string 統計 (長さ分布 + percentile + scale 適用率) ----------
    println!("## Part S: string token の長さ分布と内部構造");
    println!();
    let mut all_strings: Vec<Vec<u8>> = Vec::new();
    for t in &tokens_per {
        for x in t { if x.kind == 3 { all_strings.push(x.inner.clone()); } }
    }
    let mut lens: Vec<usize> = all_strings.iter().map(|s| s.len()).collect();
    lens.sort();
    let pct = |p: f64| -> usize { if lens.is_empty() { 0 } else { lens[((lens.len() - 1) as f64 * p) as usize] } };
    let mean = if lens.is_empty() { 0.0 } else { lens.iter().sum::<usize>() as f64 / lens.len() as f64 };
    println!("string 総数 {}: mean={:.1} byte, p50={}, p90={}, p99={}, max={}",
        lens.len(), mean, pct(0.5), pct(0.9), pct(0.99), lens.last().copied().unwrap_or(0));
    println!();

    let mut buckets = [0usize; 7]; // 0, 1-3, 4-7, 8-15, 16-31, 32-63, 64+
    for s in &all_strings {
        let l = s.len();
        let b = if l == 0 { 0 } else if l <= 3 { 1 } else if l <= 7 { 2 }
                else if l <= 15 { 3 } else if l <= 31 { 4 } else if l <= 63 { 5 } else { 6 };
        buckets[b] += 1;
    }
    let labels = ["0", "1-3", "4-7", "8-15", "16-31", "32-63", "64+"];
    println!("| 長さ | 数 | 割合 |");
    println!("|------|---:|----:|");
    for (i, &c) in buckets.iter().enumerate() {
        let r = c as f64 / all_strings.len().max(1) as f64;
        println!("| {} | {} | {:.3} |", labels[i], c, r);
    }
    println!();
    let unique: HashSet<&Vec<u8>> = all_strings.iter().collect();
    println!("ユニーク string: {} ({:.3})", unique.len(), unique.len() as f64 / all_strings.len().max(1) as f64);
    println!();
    println!("| scale n | window | inner.len ≥ window の string | 割合 |");
    println!("|---------|--------|--------------------------------|------|");
    for n in 1u32..=6 {
        let win = 1usize << n;
        let app = all_strings.iter().filter(|s| s.len() >= win).count();
        let r = app as f64 / all_strings.len().max(1) as f64;
        println!("| {} | {} | {} | {:.3} |", n, win, app, r);
    }
    println!();

    // ---------- Part T: string 文字種統計 ----------
    println!("## Part T: string 内部 byte の文字種統計 (定型文 vs 真ユニーク 切り分け)");
    println!();
    let mut ascii_print = 0usize;
    let mut has_digit = 0usize;
    let mut has_escape = 0usize;
    let mut all_alpha_space_punct = 0usize;
    for s in &all_strings {
        if s.is_empty() { continue; }
        let body = s.as_slice();
        let all_ap = body.iter().all(|&b| (32..=126).contains(&b));
        if all_ap { ascii_print += 1; }
        if body.iter().any(|&b| b.is_ascii_digit()) { has_digit += 1; }
        if body.iter().any(|&b| b == b'\\') { has_escape += 1; }
        let textlike = body.iter().all(|&b| b.is_ascii_alphabetic() || b == b' ' || b == b'.' || b == b',' || b == b'\'' || b == b'!' || b == b'?');
        if textlike && body.len() >= 4 { all_alpha_space_punct += 1; }
    }
    let ns = all_strings.len().max(1);
    println!("| 属性 | 個数 | 比率 |");
    println!("|------|-----:|-----:|");
    println!("| ASCII printable のみ | {} | {:.3} |", ascii_print, ascii_print as f64 / ns as f64);
    println!("| 数字含む | {} | {:.3} |", has_digit, has_digit as f64 / ns as f64);
    println!("| escape sequence (\\) 含む | {} | {:.3} |", has_escape, has_escape as f64 / ns as f64);
    println!("| 文章っぽい (alpha + space + 句読点, len≥4) | {} | {:.3} |", all_alpha_space_punct, all_alpha_space_punct as f64 / ns as f64);
    println!();

    // ---------- Part H: hash 統計 ----------
    println!("## Part H: 各 string-internal scale の hash 統計");
    println!();
    println!("| 方式 | 平均 hash/file | distinct 率 |");
    println!("|------|---------------:|------------:|");
    for n in 1u32..=4 {
        let (dr, avg) = hash_stats(&tokens_per, |t| file_string_hashes(t, n));
        println!("| string scale {{{}}} | {:.2} | {:.3} |", n, avg, dr);
    }
    let (dr, avg) = hash_stats(&tokens_per, |t| {
        let mut h = file_string_hashes(t, 1);
        h.extend(file_string_hashes(t, 2));
        h.extend(file_string_hashes(t, 3));
        h
    });
    println!("| string scale {{1,2,3}} 集約 | {:.2} | {:.3} |", avg, dr);
    let (dr, avg) = hash_stats(&tokens_per, |t| tokens_window(t, 1));
    println!("| token-level scale 1 (E126 比較用) | {:.2} | {:.3} |", avg, dr);
    let (dr, avg) = hash_stats(&tokens_per, |t| {
        let sub: Vec<Tok> = t.iter().filter(|x| x.kind == 3).cloned().collect();
        tokens_window(&sub, 1)
    });
    println!("| string-only token-level (E126 M6 string ch) | {:.2} | {:.3} |", avg, dr);
    println!();

    // ---------- Part A: 自己マッチ (前半→後半 top-1) で全方式比較 ----------
    println!("## Part A: 自己マッチ (前半 → 後半 top-1 / top-5)");
    println!();
    let halves: Vec<(usize, &[Tok], &[Tok])> = tokens_per.iter().enumerate()
        .map(|(i, t)| { let m = t.len() / 2; (i, &t[..m], &t[m..]) }).collect();

    let methods: Vec<(&str, Box<dyn Fn(&[Tok]) -> Vec<[u64; 4]>>)> = vec![
        // baseline (E125-E127 から)
        ("B0: token scale 1 単独 (E125 best)",
            Box::new(|t: &[Tok]| vec![bloom_of(&tokens_window(t, 1))])),
        ("B1: token Merkle 木 scale {1..4}",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let mut all: Vec<u16> = s1.clone();
                for n in 2..=4 { all.extend(merkle_tree(&s1, n)); }
                vec![bloom_of(&all)]
            })),
        ("BD: E126 M6 (kind 別 4ch token-level) baseline",
            Box::new(|t: &[Tok]| {
                let p = fp_per_kind(t);
                vec![p[0], p[1], p[2], p[3]]
            })),
        // string 内部 dyadic 系 (single-bloom 集約)
        ("S0: string 内部 全体 1 hash (E126 互換)",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.push(nhm_u16(&x.inner)); } }
                vec![bloom_of(&hs)]
            })),
        ("S1: string 内部 dyadic scale {1}",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1])); } }
                vec![bloom_of(&hs)]
            })),
        ("S2: string 内部 dyadic scale {1,2,3}",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&hs)]
            })),
        ("S3: string 内部 dyadic scale {1,2,3,4}",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3, 4])); } }
                vec![bloom_of(&hs)]
            })),
        // string 内部 dyadic: 独立 channel
        ("S2-3ch: string 内部 scale {1,2,3} 独立 3ch",
            Box::new(|t: &[Tok]| {
                (1..=3u32).map(|s| bloom_of(&file_string_hashes(t, s))).collect()
            })),
        ("S3-4ch: string 内部 scale {1..4} 独立 4ch",
            Box::new(|t: &[Tok]| {
                (1..=4u32).map(|s| bloom_of(&file_string_hashes(t, s))).collect()
            })),
        ("S2-XOR: string 内部 scale {1,2,3} XOR 1ch",
            Box::new(|t: &[Tok]| {
                let mut acc = [0u64; 4];
                for s in 1..=3u32 {
                    let b = bloom_of(&file_string_hashes(t, s));
                    for k in 0..4 { acc[k] ^= b[k]; }
                }
                vec![acc]
            })),
        ("S3-XOR: string 内部 scale {1..4} XOR 1ch",
            Box::new(|t: &[Tok]| {
                let mut acc = [0u64; 4];
                for s in 1..=4u32 {
                    let b = bloom_of(&file_string_hashes(t, s));
                    for k in 0..4 { acc[k] ^= b[k]; }
                }
                vec![acc]
            })),
        // DAG 拡張 (token level)
        ("D1: token Merkle DAG (祖父 skip-edge) scale {1..4}",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let mut all: Vec<u16> = s1.clone();
                for n in 2..=4 { all.extend(merkle_dag_skip(&s1, n)); }
                vec![bloom_of(&all)]
            })),
        ("D2: token 多重 stride scale 1 (stride 1,2,4)",
            Box::new(|t: &[Tok]| vec![bloom_of(&tokens_window_multi_stride(t, 1))])),
        ("D2b: token 多重 stride scale {1,2,3}",
            Box::new(|t: &[Tok]| {
                let mut all = Vec::new();
                for n in 1..=3 { all.extend(tokens_window_multi_stride(t, n)); }
                vec![bloom_of(&all)]
            })),
        ("D3: scale 1 cross-XOR + Merkle scale {2,3,4}",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let mut acc = bloom_of(&s1);
                for n in 2..=4 {
                    let m = merkle_tree(&s1, n);
                    let b = bloom_of(&m);
                    for k in 0..4 { acc[k] ^= b[k]; }
                }
                vec![acc]
            })),
        // 統合 (string × DAG)
        ("★C1: token scale 1 + string 内部 dyadic {1,2,3} (2ch 独立)",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&tokens_window(t, 1)), bloom_of(&hs)]
            })),
        ("★C2: token DAG (D1) + string 内部 dyadic {1,2,3} (2ch 独立)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let mut all: Vec<u16> = s1.clone();
                for n in 2..=4 { all.extend(merkle_dag_skip(&s1, n)); }
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&all), bloom_of(&hs)]
            })),
        ("★C3: 3ch (token scale 1, token DAG, string 内部 dyadic)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let mut dag: Vec<u16> = s1.clone();
                for n in 2..=4 { dag.extend(merkle_dag_skip(&s1, n)); }
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&s1), bloom_of(&dag), bloom_of(&hs)]
            })),
        // 全ペア DAG (完全グラフ) - ユーザ要求
        ("◆DFP-3: token 全ペア DAG scale {1,2,3} (3 pairs)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                vec![bloom_of(&merkle_full_pair_dag(&s1, 3))]
            })),
        ("◆DFP-4: token 全ペア DAG scale {1..4} (6 pairs)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                vec![bloom_of(&merkle_full_pair_dag(&s1, 4))]
            })),
        ("◆DFP-5: token 全ペア DAG scale {1..5} (10 pairs)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                vec![bloom_of(&merkle_full_pair_dag(&s1, 5))]
            })),
        ("◆DFP-2ch: 全ペア DAG scale {1..4} + scale 1 単独 (2ch)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                vec![bloom_of(&s1), bloom_of(&merkle_full_pair_dag(&s1, 4))]
            })),
        ("★★C4: 3ch (token scale 1, 全ペア DAG {1..4}, string 内部 dyadic)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let dfp = merkle_full_pair_dag(&s1, 4);
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_dyadic(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&s1), bloom_of(&dfp), bloom_of(&hs)]
            })),
        // ============ E128 v4: ユーザ提案統合 ============
        // リーフ完全グラフ + 環状 window {2,4,8,16,32} + skip=1 + 親配列→ハッシュ(小配列)
        ("◇LFP-cyc: リーフ層を環状 window {2,4,8,16,32} の完全グラフ (10 pairs)",
            Box::new(|t: &[Tok]| {
                let wins = [2usize, 4, 8, 16, 32];
                let layers: Vec<Vec<u16>> = wins.iter().map(|&w| tokens_cyclic_window(t, w)).collect();
                let mut all: Vec<u16> = Vec::new();
                for l in &layers { all.extend_from_slice(l); }
                for i in 0..layers.len() {
                    for j in (i + 1)..layers.len() {
                        if layers[i].is_empty() || layers[j].is_empty() { continue; }
                        all.extend(pair_combine(&layers[i], &layers[j]));
                    }
                }
                vec![bloom_of(&all)]
            })),
        ("◇LFP-cyc-2ch: リーフ完全グラフ + scale 1 (2ch)",
            Box::new(|t: &[Tok]| {
                let wins = [2usize, 4, 8, 16, 32];
                let layers: Vec<Vec<u16>> = wins.iter().map(|&w| tokens_cyclic_window(t, w)).collect();
                let mut all: Vec<u16> = Vec::new();
                for l in &layers { all.extend_from_slice(l); }
                for i in 0..layers.len() {
                    for j in (i + 1)..layers.len() {
                        if layers[i].is_empty() || layers[j].is_empty() { continue; }
                        all.extend(pair_combine(&layers[i], &layers[j]));
                    }
                }
                vec![bloom_of(&tokens_window(t, 1)), bloom_of(&all)]
            })),
        // 親階層: 親配列 (= リーフ層 hash 列) → ハッシュ (小配列 win=4) で再 hash
        // → 親 hash 列を生成 → 親同士もリーフ完全グラフ
        ("◇LFP-2層: リーフ完全グラフ + 親 (環状 win=4 で hash) 完全グラフ",
            Box::new(|t: &[Tok]| {
                let wins = [2usize, 4, 8, 16, 32];
                let leaf_layers: Vec<Vec<u16>> = wins.iter().map(|&w| tokens_cyclic_window(t, w)).collect();
                // 親層: 各リーフ層を環状 win=4 で再 hash 化
                let parent_layers: Vec<Vec<u16>> = leaf_layers.iter()
                    .map(|l| u16_cyclic_window(l, 4)).collect();
                let mut all: Vec<u16> = Vec::new();
                // リーフ単独
                for l in &leaf_layers { all.extend_from_slice(l); }
                // リーフ完全グラフ
                for i in 0..leaf_layers.len() {
                    for j in (i + 1)..leaf_layers.len() {
                        if leaf_layers[i].is_empty() || leaf_layers[j].is_empty() { continue; }
                        all.extend(pair_combine(&leaf_layers[i], &leaf_layers[j]));
                    }
                }
                // 親単独
                for p in &parent_layers { all.extend_from_slice(p); }
                // 親完全グラフ
                for i in 0..parent_layers.len() {
                    for j in (i + 1)..parent_layers.len() {
                        if parent_layers[i].is_empty() || parent_layers[j].is_empty() { continue; }
                        all.extend(pair_combine(&parent_layers[i], &parent_layers[j]));
                    }
                }
                vec![bloom_of(&all)]
            })),
        // ============ E128 v5: gold padding ============
        ("✦GP-B0: token scale 1 + gold padding (末尾も hash)",
            Box::new(|t: &[Tok]| vec![bloom_of(&tokens_window_goldpad(t, 1))])),
        ("✦GP-DFP: 全ペア DAG (gold padding scale 1 から構築) + scale 1 (2ch)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window_goldpad(t, 1);
                vec![bloom_of(&s1), bloom_of(&merkle_full_pair_dag(&s1, 4))]
            })),
        ("✦GP-string: string 内部 gold padding scale {1,2,3}",
            Box::new(|t: &[Tok]| {
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_goldpad(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&hs)]
            })),
        ("✦✦GP-C: 3ch (gold scale 1 + gold DFP + gold string 内部)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window_goldpad(t, 1);
                let dfp = merkle_full_pair_dag(&s1, 4);
                let mut hs: Vec<u16> = Vec::new();
                for x in t { if x.kind == 3 { hs.extend(string_inner_goldpad(&x.inner, &[1, 2, 3])); } }
                vec![bloom_of(&s1), bloom_of(&dfp), bloom_of(&hs)]
            })),
        ("★★★C5: 3ch (scale 1 + リーフ完全グラフ + 親完全グラフ)",
            Box::new(|t: &[Tok]| {
                let s1 = tokens_window(t, 1);
                let wins = [2usize, 4, 8, 16, 32];
                let leaf_layers: Vec<Vec<u16>> = wins.iter().map(|&w| tokens_cyclic_window(t, w)).collect();
                let parent_layers: Vec<Vec<u16>> = leaf_layers.iter()
                    .map(|l| u16_cyclic_window(l, 4)).collect();
                let mut leaf_all: Vec<u16> = Vec::new();
                for l in &leaf_layers { leaf_all.extend_from_slice(l); }
                for i in 0..leaf_layers.len() {
                    for j in (i + 1)..leaf_layers.len() {
                        if leaf_layers[i].is_empty() || leaf_layers[j].is_empty() { continue; }
                        leaf_all.extend(pair_combine(&leaf_layers[i], &leaf_layers[j]));
                    }
                }
                let mut parent_all: Vec<u16> = Vec::new();
                for p in &parent_layers { parent_all.extend_from_slice(p); }
                for i in 0..parent_layers.len() {
                    for j in (i + 1)..parent_layers.len() {
                        if parent_layers[i].is_empty() || parent_layers[j].is_empty() { continue; }
                        parent_all.extend(pair_combine(&parent_layers[i], &parent_layers[j]));
                    }
                }
                vec![bloom_of(&s1), bloom_of(&leaf_all), bloom_of(&parent_all)]
            })),
        ("★C6: M6 4ch + string 内部 s1 (5ch)",
            Box::new(|t: &[Tok]| {
                let p = fp_per_kind(t);
                vec![p[0], p[1], p[2], p[3], bloom_of(&file_string_hashes(t, 1))]
            })),
        ("★C7: S2-3ch + token-level scale 1 (4ch)",
            Box::new(|t: &[Tok]| {
                let mut v: Vec<[u64; 4]> = (1..=3u32).map(|s| bloom_of(&file_string_hashes(t, s))).collect();
                v.push(bloom_of(&tokens_window(t, 1)));
                v
            })),
    ];

    println!("| 方式 | top-1 | top-5 | n | hash 計算量 |");
    println!("|------|------:|------:|--:|-----:|");
    for (label, f) in &methods {
        let t0 = Instant::now();
        let (h1, h5, n) = eval_method(&halves, |t| f(t));
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let avg_h: f64 = tokens_per.iter().map(|t| {
            let v = f(t);
            v.iter().map(|fp| fp.iter().map(|x| x.count_ones() as f64).sum::<f64>()).sum::<f64>()
        }).sum::<f64>() / tokens_per.len() as f64;
        println!("| {} | {:.3} | {:.3} | {} | {:.0} ms (avg {:.0} bit) |",
            label, h1, h5, n, ms, avg_h);
    }
    println!();

    // ---------- Part B: DAG vs Tree 直接対決 ----------
    println!("## Part B: DAG vs Tree 直接対決 (scale 集約数を増やしたとき)");
    println!();
    println!("scale {{1..K}} で K=1..5 と変えて Merkle 木 vs DAG (祖父 skip-edge) を対決");
    println!();
    println!("| K (scale 上限) | Tree top-1 | DAG top-1 | Δ |");
    println!("|---------|-----:|-----:|----:|");
    for max_k in 1u32..=5 {
        let (tree_h, _, _) = eval_method(&halves, |t| {
            let s1 = tokens_window(t, 1);
            let mut all: Vec<u16> = s1.clone();
            for n in 2..=max_k { all.extend(merkle_tree(&s1, n)); }
            vec![bloom_of(&all)]
        });
        let (dag_h, _, _) = eval_method(&halves, |t| {
            let s1 = tokens_window(t, 1);
            let mut all: Vec<u16> = s1.clone();
            for n in 2..=max_k { all.extend(merkle_dag_skip(&s1, n)); }
            vec![bloom_of(&all)]
        });
        let mark = if dag_h - tree_h > 0.01 { " ★" } else { "" };
        println!("| {} | {:.3} | {:.3}{} | {:+.3} |", max_k, tree_h, dag_h, mark, dag_h - tree_h);
    }
    println!();

    // ---------- Part C: string 内部 dyadic 単独で scale 効果 ----------
    println!("## Part C: string 内部 dyadic の scale 効果 (1 string → 何 hash 抽出?)");
    println!();
    let mut total_hashes_per_scale = vec![(0usize, 0usize); 6];
    for s in &all_strings {
        if s.is_empty() { continue; }
        for (idx, &n) in [1u32, 2, 3, 4, 5, 6].iter().enumerate() {
            let h = string_inner_dyadic(s, &[n]);
            total_hashes_per_scale[idx].0 += h.len();
            total_hashes_per_scale[idx].1 += 1;
        }
    }
    println!("| scale | window | 平均 hash/string | 総 hash |");
    println!("|-------|--------|------------------:|--------:|");
    for (idx, (sum, cnt)) in total_hashes_per_scale.iter().enumerate() {
        let n = idx + 1;
        let avg = *sum as f64 / (*cnt).max(1) as f64;
        println!("| {} | {} | {:.2} | {} |", n, 1 << n, avg, sum);
    }
    println!();

    // ---------- Part X: 確認用 ident にも内部 byte dyadic (本筋外) ----------
    println!("## Part X: 確認用: ident token にも内部 byte dyadic を試す (本筋外)");
    println!();
    fn file_ident_internal_hashes(toks: &[Tok], scale: u32) -> Vec<u16> {
        let bytes: Vec<u8> = toks.iter().filter(|t| t.kind == 0)
            .flat_map(|t| vec![((t.hash >> 8) & 0xFF) as u8, (t.hash & 0xFF) as u8])
            .collect();
        let win = 1usize << scale;
        let step = (1usize << (scale - 1)).max(1);
        if bytes.len() < win { return Vec::new(); }
        let mut out = Vec::new();
        let mut i = 0;
        while i + win <= bytes.len() {
            out.push(nhm_u16(&bytes[i..i + win]));
            i += step;
        }
        out
    }
    let (h1, h5, n) = eval_method(&halves, |t| {
        vec![bloom_of(&file_ident_internal_hashes(t, 2))]
    });
    println!("| ident hash-byte dyadic scale 2 | top-1 {:.3} | top-5 {:.3} | n {} |", h1, h5, n);
    println!();

    println!("## 総括");
    println!();
    println!("- E125/E127 token scale 1 単独: top-1 ~0.225");
    println!("- E126 M6 (kind 別 4ch baseline): top-1 ~0.34 (報告値)");
    println!("- 本実験は string × dyadic と DAG 拡張を 1 frame で比較");
    println!("- 上の Part A 表で C1/C2/C3 の統合 ensemble が天井 0.25 を超えるか確認");
    println!();
    println!("=== E128-STRING-DAG-OUT-END ===");
    let _ = std::io::stdout().flush();
}
