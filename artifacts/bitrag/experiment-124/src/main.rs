// ---- E124: リーフの無限再帰的埋込 (bottom-up Merkle hash 木 + 不動点反復) ----
//
// 目的: E122/E123 は深さ 2 限定 (Brace 親 / Stmt 子)。
//       ここでは bracket-balanced で **任意深さ** の階層 tree を作り、
//       葉から再帰的に hash を計算 → 親に hex 埋込 → さらに上の親に bottom-up
//       で集約していく。「無限再帰」を実装する。
//
// アプローチ:
//   1. {} () [] のネストで階層 Node tree を構築 (深さ無制限)
//   2. 葉 (子なし node) → hash = NHM_or_FNV(content)
//   3. 内部 node → 子の content を [Hxxxx] 表記に置換 → rebuild → hash 計算
//   4. 親 fp = bloom(rebuilt) を NHM bloom or u4×4 bloom で
//   5. 全 node を「leaf として」検索評価 (kind = depth bin、path = ancestor chain)
//   6. 不動点反復: hash 埋込を 1, 2, 3 回適用して content/hash の安定性測定
//
// 系譜: E117 (band1 子 fp XOR) → E119 (Merkle rotate-XOR) → E122 (テキスト再投入 d=2)
//       → E123 (NHM 再導入 d=2) → ★E124 任意深さ + 不動点

use std::process::Command as Cmd;
use std::io::Write as IoWr;
use std::time::Instant;

const FNV_OFF: u64 = 0xcbf29ce484222325;
const FNV_PR:  u64 = 0x100000001b3;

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

fn nh(n: u8) -> u8 { if n < 10 { b'0' + n } else { b'a' + (n - 10) } }

// 16bit NHM hash → 4 nibble hex (短い方が再帰深さに耐える)
fn hex_nhm16(c: &[u8]) -> [u8; 4] {
    let (hi, lo) = nhm(c);
    [nh(hi >> 4), nh(hi & 0xF), nh(lo >> 4), nh(lo & 0xF)]
}

// 32bit NHM (前後半 2 分割) → 8 nibble hex
fn hex_nhm32(c: &[u8]) -> Vec<u8> {
    if c.len() < 2 {
        let h = hex_nhm16(c);
        return vec![h[0], h[1], h[2], h[3], h[0], h[1], h[2], h[3]];
    }
    let mid = c.len() / 2;
    let (h1, l1) = nhm(&c[..mid]);
    let (h2, l2) = nhm(&c[mid..]);
    let mut s = Vec::with_capacity(8);
    for &b in &[h1, l1, h2, l2] { s.push(nh(b >> 4)); s.push(nh(b & 0xF)); }
    s
}

// ============ bloom 関数 ============

// 純 NHM bloom (E123 で path 0.758 最強)
fn bloom_nhm(c: &[u8]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    if c.len() < 4 { return bits; }
    for w in c.windows(4) {
        let (hi, lo) = nhm(w);
        for &b in &[hi, lo] {
            let bit = b as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
        for &n in &[hi >> 4, hi & 0xF, lo >> 4, lo & 0xF] {
            let bit = ((n as u64).wrapping_mul(0x9e37) & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// FNV NGRAM=4 byte bloom (E116 基準)
fn bloom_fnv_n4(c: &[u8]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    if c.len() < 4 { return bits; }
    for w in c.windows(4) {
        let mut h1: u64 = FNV_OFF;
        for &b in w { h1 ^= b as u64; h1 = h1.wrapping_mul(FNV_PR); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

// u4×4 nibble window bloom (E122 で修復 0.667 最強)
fn bloom_nib4(c: &[u8]) -> [u64; 4] {
    let mut bits = [0u64; 4];
    let total = c.len() * 2;
    if total < 4 { return bits; }
    let nib = |i: usize| -> u8 { let b = c[i / 2]; if i % 2 == 0 { b >> 4 } else { b & 0x0F } };
    for start in 0..=(total - 4) {
        let mut h1: u64 = FNV_OFF;
        for k in 0..4 { h1 ^= nib(start + k) as u64; h1 = h1.wrapping_mul(FNV_PR); }
        let h2 = h1.rotate_left(17).wrapping_mul(0x9e3779b97f4a7c15);
        for &h in &[h1, h2] {
            let bit = (h & 255) as usize;
            bits[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    bits
}

fn score256(a: &[u64; 4], b: &[u64; 4]) -> u32 {
    let mut s = 0u32; for k in 0..4 { s += (!(a[k] ^ b[k])).count_ones(); } s
}

// ============ 階層 tree (bracket-balanced) ============

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bracket { None, Brace, Paren, Bracket }

#[derive(Clone, Debug)]
struct Node {
    file_id: usize,
    bracket: Bracket,    // この node を囲む種類
    lo: usize,           // 中身 (括弧の内側) の開始
    hi: usize,           // 中身の終了
    depth: usize,
    children: Vec<usize>, // インデックス (ノード配列上)
    parent: Option<usize>,
}

// ファイル単位で再帰的に node を抽出 (string/comment は安全のため簡易対応のみ)
fn parse_tree(file_id: usize, src: &[u8], all_nodes: &mut Vec<Node>) -> usize {
    // root node = ファイル全体
    let root_idx = all_nodes.len();
    all_nodes.push(Node {
        file_id, bracket: Bracket::None, lo: 0, hi: src.len(),
        depth: 0, children: Vec::new(), parent: None,
    });

    // stack: (node_idx, opener byte)
    let mut stack: Vec<(usize, u8)> = vec![(root_idx, 0)];
    let mut i = 0usize;
    let mut in_str: Option<u8> = None;
    let mut in_lc = false; let mut in_bc = false;
    while i < src.len() {
        let b = src[i];
        if in_lc {
            if b == b'\n' { in_lc = false; }
            i += 1; continue;
        }
        if in_bc {
            if b == b'*' && i + 1 < src.len() && src[i + 1] == b'/' { in_bc = false; i += 2; continue; }
            i += 1; continue;
        }
        if let Some(q) = in_str {
            if b == b'\\' && i + 1 < src.len() { i += 2; continue; }
            if b == q { in_str = None; }
            i += 1; continue;
        }
        // start string/comment
        if b == b'"' || b == b'\'' { in_str = Some(b); i += 1; continue; }
        if b == b'/' && i + 1 < src.len() {
            if src[i + 1] == b'/' { in_lc = true; i += 2; continue; }
            if src[i + 1] == b'*' { in_bc = true; i += 2; continue; }
        }
        let bracket = match b {
            b'{' => Some(Bracket::Brace),
            b'(' => Some(Bracket::Paren),
            b'[' => Some(Bracket::Bracket),
            _ => None,
        };
        if let Some(bk) = bracket {
            let parent_idx = stack.last().unwrap().0;
            let depth = all_nodes[parent_idx].depth + 1;
            let new_idx = all_nodes.len();
            all_nodes.push(Node {
                file_id, bracket: bk, lo: i + 1, hi: i + 1,
                depth, children: Vec::new(), parent: Some(parent_idx),
            });
            all_nodes[parent_idx].children.push(new_idx);
            stack.push((new_idx, b));
            i += 1; continue;
        }
        let close = matches!(b, b'}' | b')' | b']');
        if close && stack.len() > 1 {
            let (top_idx, _) = stack.pop().unwrap();
            all_nodes[top_idx].hi = i; // 閉じ括弧の直前まで
            i += 1; continue;
        }
        i += 1;
    }
    // root.hi はすでに src.len()
    root_idx
}

// path 表現: 親方向に bracket 種類を辿って文字列化
fn path_of(idx: usize, nodes: &[Node]) -> String {
    let mut s = String::new();
    let mut cur = nodes[idx].parent;
    while let Some(p) = cur {
        let c = match nodes[p].bracket {
            Bracket::None    => 'R', Bracket::Brace => 'B',
            Bracket::Paren   => 'P', Bracket::Bracket => 'K',
        };
        s.insert(0, c);
        cur = nodes[p].parent;
    }
    s
}

// rebuild: node 内部の content から、子 node の span 範囲を hex マーカに置換
// child_hash は事前計算済の hex を返す closure で渡す
fn rebuild<F: Fn(usize) -> Vec<u8>>(node_idx: usize, src: &[u8], nodes: &[Node], get_child_hex: F) -> Vec<u8> {
    let n = &nodes[node_idx];
    let lo = n.lo; let hi = n.hi.min(src.len());
    if lo >= hi { return Vec::new(); }
    let mut spans: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut cur = lo;
    let mut sorted_children: Vec<usize> = n.children.iter().copied().collect();
    sorted_children.sort_by_key(|&ci| nodes[ci].lo);
    for ci in sorted_children {
        // 子の括弧含む範囲: lo-1 (opener) .. hi+1 (closer 直後の手前 = hi の closer 自身は外側)
        let child = &nodes[ci];
        let c_open = child.lo.saturating_sub(1);
        let c_close = (child.hi + 1).min(hi);
        if c_open >= cur {
            spans.push((cur, c_open, None));
            spans.push((c_open, c_close, Some(ci)));
            cur = c_close;
        }
    }
    if cur < hi { spans.push((cur, hi, None)); }
    let mut out = Vec::with_capacity(hi - lo);
    for (s, e, child) in spans {
        match child {
            None => out.extend_from_slice(&src[s..e.min(src.len())]),
            Some(ci) => {
                out.push(b'[');
                let bk = match nodes[ci].bracket {
                    Bracket::Brace => b'B', Bracket::Paren => b'P',
                    Bracket::Bracket => b'K', Bracket::None => b'R',
                };
                out.push(bk);
                out.extend_from_slice(&get_child_hex(ci));
                out.push(b']');
            }
        }
    }
    out
}

// ============ bottom-up hash 計算 ============

#[derive(Clone, Copy, Debug)]
enum HashChoice { NHM16, NHM32 }
#[derive(Clone, Copy, Debug)]
enum BloomChoice { Nhm, FnvN4, Nib4 }

fn compute_bottom_up(
    nodes: &[Node],
    sources: &[Vec<u8>],
    hashc: HashChoice,
    bloomc: BloomChoice,
) -> (Vec<Vec<u8>>, Vec<[u64; 4]>) {
    let n = nodes.len();
    // 深さ降順で処理 (葉から根へ)
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| nodes[b].depth.cmp(&nodes[a].depth));
    let mut child_hex: Vec<Vec<u8>> = vec![Vec::new(); n];
    let mut fp: Vec<[u64; 4]> = vec![[0u64; 4]; n];
    for &idx in &order {
        let src = &sources[nodes[idx].file_id];
        // rebuild from already-computed children
        let rebuilt = rebuild(idx, src, nodes, |ci| child_hex[ci].clone());
        // hash for this node (will be embedded into parent)
        child_hex[idx] = match hashc {
            HashChoice::NHM16 => hex_nhm16(&rebuilt).to_vec(),
            HashChoice::NHM32 => hex_nhm32(&rebuilt),
        };
        // fp = bloom(rebuilt)
        fp[idx] = match bloomc {
            BloomChoice::Nhm    => bloom_nhm(&rebuilt),
            BloomChoice::FnvN4  => bloom_fnv_n4(&rebuilt),
            BloomChoice::Nib4   => bloom_nib4(&rebuilt),
        };
    }
    (child_hex, fp)
}

// ============ 不動点反復 ============
// ある node の rebuilt を取り、そこから hash を作り、その hash を再度 rebuilt の
// 末尾に追加して再 hash → の反復で収束するか観察

fn iterate_self(content: &[u8], n_iter: usize) -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(n_iter);
    let mut cur: Vec<u8> = content.to_vec();
    for _ in 0..n_iter {
        let h = hex_nhm16(&cur);
        out.push(h);
        cur.push(b'#');
        cur.extend_from_slice(&h);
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

fn main() {
    println!("=== E124-RECURSIVE-OUT-START ===");
    println!("# E124: リーフの無限再帰的埋込 (bottom-up Merkle hash 木 + 不動点反復)");
    println!();
    println!("構造: bracket-balanced tree で任意深さ階層を抽出");
    println!("  葉から hash 計算 → 親に [Bxxxx]/[Pxxxx]/[Kxxxx] マーカで埋込");
    println!("  → 親の rebuild content から hash → さらに上へ bottom-up 集約");
    println!("  深さ d で hash は 子・孫・曾孫を hex として線形に内包");
    println!();
    let dir = "artifacts/bitrag/dataset-rustc-ui/pass";
    let files = list_rs(dir, 200);
    let mut sources: Vec<Vec<u8>> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    for (fid, p) in files.iter().enumerate() {
        let b = std::fs::read(p).unwrap_or_default();
        sources.push(b.clone());
        parse_tree(fid, &b, &mut nodes);
    }
    println!("コーパス: {} files, 総 node: {}", files.len(), nodes.len());

    // 深さ別 node 数
    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    println!("最大深さ: {}", max_depth);
    println!();
    println!("## 深さ別 node 数分布");
    println!();
    println!("| depth | count | bracket 分布 (B/P/K/None) |");
    println!("|-------|-------|---------------------------|");
    for d in 0..=max_depth.min(10) {
        let mut c = 0; let mut b = 0; let mut p = 0; let mut k = 0; let mut z = 0;
        for nd in &nodes {
            if nd.depth == d { c += 1;
                match nd.bracket { Bracket::Brace => b += 1, Bracket::Paren => p += 1, Bracket::Bracket => k += 1, Bracket::None => z += 1, }
            }
        }
        if c > 0 { println!("| {} | {} | {}/{}/{}/{} |", d, c, b, p, k, z); }
    }
    let deep = nodes.iter().filter(|n| n.depth > 10).count();
    if deep > 0 { println!("| >10 | {} | (省略) |", deep); }
    println!();

    // ---------- Part A: 検索 (深さ別) ----------
    println!("## Part A: bottom-up hash の path 検索 (深さ別、file-out top-1)");
    println!();
    println!("対象: 各深さ (1..=6) で 最大 200 node サンプル, **path = bracket-chain 完全一致**");
    println!();

    let methods: Vec<(&str, HashChoice, BloomChoice)> = vec![
        ("NHM16 + NHM-bloom (E123 系)", HashChoice::NHM16, BloomChoice::Nhm),
        ("NHM16 + FNV n4 bloom",        HashChoice::NHM16, BloomChoice::FnvN4),
        ("NHM16 + u4x4 bloom (E122 系)",HashChoice::NHM16, BloomChoice::Nib4),
        ("NHM32 + NHM-bloom",           HashChoice::NHM32, BloomChoice::Nhm),
    ];

    let paths: Vec<String> = nodes.iter().enumerate().map(|(i, _)| path_of(i, &nodes)).collect();

    println!("| 名前 | d=1 | d=2 | d=3 | d=4 | d=5 | d=6 | total | ms |");
    println!("|------|-----|-----|-----|-----|-----|-----|-------|----|");
    for (label, hc, bc) in &methods {
        let t0 = Instant::now();
        let (_chx, fp) = compute_bottom_up(&nodes, &sources, *hc, *bc);
        let comp_ms = t0.elapsed().as_secs_f64() * 1000.0;
        // sample per depth
        let mut depth_buckets: Vec<Vec<usize>> = vec![Vec::new(); 8];
        for (i, nd) in nodes.iter().enumerate() {
            if nd.depth >= 1 && nd.depth <= 6 && nd.lo < nd.hi {
                depth_buckets[nd.depth].push(i);
            }
        }
        let mut row = String::new();
        let mut tot_q = 0; let mut tot_hit = 0;
        for d in 1..=6 {
            let bucket = &depth_buckets[d];
            let n_sample = bucket.len().min(200);
            let stride = (bucket.len() / n_sample.max(1)).max(1);
            let qs: Vec<usize> = bucket.iter().step_by(stride).take(n_sample).copied().collect();
            let mut hit = 0; let mut tot = 0;
            for &qi in &qs {
                let qf = nodes[qi].file_id; let qp = &paths[qi];
                let mut best: Option<(u32, usize)> = None;
                for &ci in bucket {
                    if nodes[ci].file_id == qf { continue; }
                    let s = score256(&fp[qi], &fp[ci]);
                    if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
                }
                if let Some((_, ci)) = best {
                    tot += 1;
                    if &paths[ci] == qp { hit += 1; }
                }
            }
            let r = if tot == 0 { 0.0 } else { hit as f64 / tot as f64 };
            row.push_str(&format!("{:.2} | ", r));
            tot_q += tot; tot_hit += hit;
        }
        let total = if tot_q == 0 { 0.0 } else { tot_hit as f64 / tot_q as f64 };
        println!("| {} | {} {:.2} | {:.0} |", label, row, total, comp_ms);
    }
    println!();

    // ---------- Part B: 深さに対する hash の集約効果 ----------
    println!("## Part B: 深さに対する rebuild content 圧縮率");
    println!();
    let (_chx, _fp) = compute_bottom_up(&nodes, &sources, HashChoice::NHM16, BloomChoice::Nhm);
    println!("| depth | n | 元 content 平均長 | rebuild 平均長 | 圧縮率 |");
    println!("|-------|---|---------------------|------------------|---------|");
    let mut chx_cache: Vec<Vec<u8>> = vec![Vec::new(); nodes.len()];
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| nodes[b].depth.cmp(&nodes[a].depth));
    for &idx in &order {
        let src = &sources[nodes[idx].file_id];
        let rb = rebuild(idx, src, &nodes, |ci| chx_cache[ci].clone());
        chx_cache[idx] = hex_nhm16(&rb).to_vec();
    }
    for d in 0..=max_depth.min(8) {
        let mut n = 0; let mut orig = 0usize; let mut reb = 0usize;
        for (idx, nd) in nodes.iter().enumerate() {
            if nd.depth == d && nd.lo < nd.hi {
                n += 1;
                orig += nd.hi - nd.lo;
                let src = &sources[nd.file_id];
                let rb = rebuild(idx, src, &nodes, |ci| chx_cache[ci].clone());
                reb += rb.len();
            }
        }
        if n > 0 {
            let ao = orig as f64 / n as f64;
            let ar = reb as f64 / n as f64;
            let ratio = if orig == 0 { 0.0 } else { reb as f64 / orig as f64 };
            println!("| {} | {} | {:.1} | {:.1} | {:.3} |", d, n, ao, ar, ratio);
        }
    }
    println!();

    // ---------- Part C: 不動点反復 (self-recursive embed) ----------
    println!("## Part C: 不動点反復 (同じ content に hash を末尾追加して再計算)");
    println!();
    println!("各 node の content を T_0, T_{{i+1}} = T_i ++ '#' ++ NHM16(T_i) で 5 回反復");
    println!("hash 値の **同値クラス遷移** を観察 → 収束 (同じハッシュに到達) するか?");
    println!();
    let depths_to_check = [1usize, 3, 5];
    println!("| depth | sample n | hash 一意割合 (1反復後) | (3反復後) | (5反復後) | 自己一致 (T_5==T_4) |");
    println!("|-------|----------|--------------------------|-----------|-----------|---------------------|");
    use std::collections::HashSet;
    for &d in &depths_to_check {
        let mut cands: Vec<usize> = nodes.iter().enumerate()
            .filter(|(_, nd)| nd.depth == d && nd.lo < nd.hi && (nd.hi - nd.lo) >= 4)
            .map(|(i, _)| i).take(300).collect();
        if cands.is_empty() { continue; }
        let mut sets: Vec<HashSet<[u8; 4]>> = vec![HashSet::new(); 5];
        let mut self_match = 0usize;
        for &i in &cands {
            let src = &sources[nodes[i].file_id];
            let c = &src[nodes[i].lo..nodes[i].hi.min(src.len())];
            let hs = iterate_self(c, 5);
            for k in 0..5 { sets[k].insert(hs[k]); }
            if hs[3] == hs[4] { self_match += 1; }
        }
        let n = cands.len();
        let frac = |k: usize| sets[k].len() as f64 / n as f64;
        println!("| {} | {} | {:.3} | {:.3} | {:.3} | {:.3} |",
            d, n, frac(0), frac(2), frac(4), self_match as f64 / n as f64);
    }
    println!();

    // ---------- Part D: 深さ集約効果 (子の hash が親 fp を支配するか) ----------
    println!("## Part D: 子 hash 埋込がない場合との差 (raw bloom vs Merkle bloom)");
    println!();
    let mut raw_fp: Vec<[u64; 4]> = Vec::with_capacity(nodes.len());
    for nd in &nodes {
        let src = &sources[nd.file_id];
        let c = &src[nd.lo..nd.hi.min(src.len())];
        raw_fp.push(bloom_nhm(c));
    }
    let (_chx2, mr_fp) = compute_bottom_up(&nodes, &sources, HashChoice::NHM16, BloomChoice::Nhm);
    println!("| depth | raw NHM-bloom path | Merkle NHM-bloom path | Δ |");
    println!("|-------|--------------------|------------------------|---|");
    for d in 1..=6 {
        let bucket: Vec<usize> = nodes.iter().enumerate()
            .filter(|(_, nd)| nd.depth == d && nd.lo < nd.hi)
            .map(|(i, _)| i).collect();
        if bucket.len() < 2 { continue; }
        let n_sample = bucket.len().min(200);
        let stride = (bucket.len() / n_sample.max(1)).max(1);
        let qs: Vec<usize> = bucket.iter().step_by(stride).take(n_sample).copied().collect();
        let calc = |fps: &Vec<[u64;4]>| -> f64 {
            let mut hit = 0; let mut tot = 0;
            for &qi in &qs {
                let qf = nodes[qi].file_id;
                let mut best: Option<(u32, usize)> = None;
                for &ci in &bucket {
                    if nodes[ci].file_id == qf { continue; }
                    let s = score256(&fps[qi], &fps[ci]);
                    if best.map_or(true, |(b, _)| s > b) { best = Some((s, ci)); }
                }
                if let Some((_, ci)) = best { tot += 1; if paths[ci] == paths[qi] { hit += 1; } }
            }
            if tot == 0 { 0.0 } else { hit as f64 / tot as f64 }
        };
        let pr_raw = calc(&raw_fp);
        let pr_mkl = calc(&mr_fp);
        println!("| {} | {:.3} | {:.3} | {:+.3} |", d, pr_raw, pr_mkl, pr_mkl - pr_raw);
    }
    println!();

    println!("=== E124-RECURSIVE-OUT-END ===");
    let _ = std::io::stdout().flush();
}
