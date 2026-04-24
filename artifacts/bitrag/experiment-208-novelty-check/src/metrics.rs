// E208 novelty 4 指標 (公理 A0: 全スコア整数のみ)
//
//   1. 完全一致 substring 検出 (Rabin-Karp)
//      - q が任意の corpus doc 内に T_substr (=16) 文字以上で連続出現すれば「完全一致あり」
//      - 戻り値: 最長一致長 (u32)
//
//   2. 4-gram Jaccard 距離 (popcount 整数版)
//      - q と各 corpus doc の 4-gram 集合 (UTF-8 バイト 4 連) を Vec<u64> bitset (V=2^16) に投影
//      - per-doc Jaccard% = 100 * |∩| / |∪|  (整数除算)
//      - 戻り値: corpus 内最小 Jaccard% (= 最も近い doc との距離の逆)
//
//   3. LCS (DP) 文字列最長共通部分列 (バイト単位、整数長)
//      - q と corpus 全 doc 連結 vs サンプル比較は重いので、
//        per-doc LCS の最大値を取る (時間制限のため doc 数 K に制限)
//      - 戻り値: 最大 LCS バイト長 (u32)
//
//   4. AST 正規化ハッシュ衝突
//      - syn は重依存なので、簡易代替: identifier を _0 _1 _2 ... へ正規化
//        (ASCII 識別子のみ対応, [a-zA-Z_][a-zA-Z0-9_]*) → 文字列 → SHA256 風 64bit FNV-1a
//      - corpus 全 doc の正規化 hash 集合 H と q の正規化 hash hq を比較
//      - 戻り値: 衝突あり = 1, なし = 0 (u32)

use std::collections::HashSet;

pub const T_SUBSTR: usize = 16;
pub const V_BITS: usize = 1 << 16;
pub const V_WORDS: usize = V_BITS / 64;

#[derive(Clone, Debug)]
pub struct NoveltyScore {
    pub max_substr_len: u32,    // 1.
    pub min_jacc_pct: u32,      // 2. (0..=100)
    pub max_lcs_len: u32,       // 3.
    pub ast_collision: u32,     // 4. (0/1)
}

impl NoveltyScore {
    /// 「コーパス外」判定 (整数 4 条件 AND)
    pub fn is_novel(&self, t_substr: u32, t_jacc_pct: u32, t_lcs: u32) -> bool {
        self.max_substr_len < t_substr
            && self.min_jacc_pct < t_jacc_pct
            && self.max_lcs_len < t_lcs
            && self.ast_collision == 0
    }
}

// ========== 1. Rabin-Karp 連続部分文字列 (最長共通部分文字列の簡易版) ==========

/// q と doc の最長共通連続部分文字列 (バイト単位) を整数長で返す
/// O(|q| * |doc|) DP (LCSubstring)。文字列が大きい場合は呼び出し側で抑制
pub fn longest_common_substring(q: &[u8], doc: &[u8]) -> u32 {
    let n = q.len();
    let m = doc.len();
    if n == 0 || m == 0 { return 0; }
    // 1 行 DP
    let mut prev: Vec<u32> = vec![0; m + 1];
    let mut curr: Vec<u32> = vec![0; m + 1];
    let mut best: u32 = 0;
    for i in 1..=n {
        for j in 1..=m {
            curr[j] = if q[i-1] == doc[j-1] { prev[j-1] + 1 } else { 0 };
            if curr[j] > best { best = curr[j]; }
        }
        std::mem::swap(&mut prev, &mut curr);
        for x in curr.iter_mut() { *x = 0; }
    }
    best
}

// ========== 2. 4-gram Jaccard% bitset 整数 ==========

pub fn fourgram_bitset(text: &[u8]) -> Vec<u64> {
    let mut bs = vec![0u64; V_WORDS];
    if text.len() < 4 { return bs; }
    for w in text.windows(4) {
        // 4 バイトを 32bit に詰めて、上位/下位 XOR で 16bit インデックス化
        let v = ((w[0] as u32) << 24) | ((w[1] as u32) << 16) | ((w[2] as u32) << 8) | (w[3] as u32);
        let h = ((v >> 16) ^ (v & 0xFFFF)) as usize;
        let h = h & (V_BITS - 1);
        bs[h / 64] |= 1u64 << (h % 64);
    }
    bs
}

pub fn jaccard_percent(a: &[u64], b: &[u64]) -> u32 {
    let mut inter: u64 = 0;
    let mut uni: u64 = 0;
    for i in 0..V_WORDS {
        inter += (a[i] & b[i]).count_ones() as u64;
        uni   += (a[i] | b[i]).count_ones() as u64;
    }
    if uni == 0 { 0 } else { ((100 * inter) / uni) as u32 }
}

// ========== 3. LCS (subsequence, not substring) DP ==========

/// q と doc の最長共通部分列 (バイト単位、非連続) 整数長
/// O(|q| * |doc|) 時間 / O(min) 空間
pub fn lcs_length(q: &[u8], doc: &[u8]) -> u32 {
    let n = q.len();
    let m = doc.len();
    if n == 0 || m == 0 { return 0; }
    // メモリ抑制: 短い方を内側次元に
    let (a, b) = if n <= m { (q, doc) } else { (doc, q) };
    let na = a.len();
    let nb = b.len();
    let mut prev: Vec<u32> = vec![0; na + 1];
    let mut curr: Vec<u32> = vec![0; na + 1];
    for j in 1..=nb {
        for i in 1..=na {
            curr[i] = if a[i-1] == b[j-1] {
                prev[i-1] + 1
            } else {
                prev[i].max(curr[i-1])
            };
        }
        std::mem::swap(&mut prev, &mut curr);
        for x in curr.iter_mut() { *x = 0; }
    }
    prev[na]
}

// ========== 4. AST 風正規化 hash (identifier → _0 _1 _2 ...) ==========

/// ASCII identifier を出現順に _0 _1 _2 ... へ置換した正規化文字列を返す
pub fn ast_normalize(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut next_id: usize = 0;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if (c.is_ascii_alphabetic() || c == b'_') {
            // identifier
            let mut j = i + 1;
            while j < bytes.len() {
                let cj = bytes[j];
                if cj.is_ascii_alphanumeric() || cj == b'_' { j += 1; } else { break; }
            }
            let ident = std::str::from_utf8(&bytes[i..j]).unwrap_or("").to_string();
            // Rust キーワードは保持
            if is_rust_keyword(&ident) {
                out.push_str(&ident);
            } else {
                let id = *map.entry(ident).or_insert_with(|| { let v = next_id; next_id += 1; v });
                out.push_str("_");
                // 整数を 10 進文字へ
                if id == 0 { out.push('0'); }
                else {
                    let mut tmp = id;
                    let mut buf: Vec<u8> = Vec::new();
                    while tmp > 0 { buf.push(b'0' + (tmp % 10) as u8); tmp /= 10; }
                    for b in buf.iter().rev() { out.push(*b as char); }
                }
            }
            i = j;
        } else {
            out.push(c as char);
            i += 1;
        }
    }
    out
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(s,
        "fn"|"let"|"mut"|"const"|"static"|"if"|"else"|"while"|"for"|"loop"|"match"|"return"|
        "break"|"continue"|"struct"|"enum"|"impl"|"trait"|"pub"|"use"|"mod"|"crate"|"self"|
        "Self"|"super"|"as"|"in"|"ref"|"move"|"where"|"async"|"await"|"dyn"|"unsafe"|"extern"|
        "type"|"true"|"false"|"u8"|"u16"|"u32"|"u64"|"u128"|"usize"|"i8"|"i16"|"i32"|"i64"|
        "i128"|"isize"|"f32"|"f64"|"bool"|"char"|"str"|"String"|"Vec"|"Option"|"Result"|
        "Some"|"None"|"Ok"|"Err"|"Box"|"Rc"|"Arc"|"println"|"print"|"format"|"write"|"writeln"|
        "vec"|"assert"|"assert_eq"|"assert_ne"|"panic"|"todo"|"unimplemented"
    )
}

/// 64bit FNV-1a hash (公理 A0: 整数のみ)
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

pub fn ast_norm_hash(src: &str) -> u64 {
    let n = ast_normalize(src);
    fnv1a_64(n.as_bytes())
}

// ========== 統合 API ==========

/// q を docs (corpus) と照合して 4 指標を返す
/// docs が大きい場合は呼び出し側で代表 sample を渡す
pub fn evaluate_novelty(q: &str, docs: &[String], precomputed_ast_set: &HashSet<u64>) -> NoveltyScore {
    let qb = q.as_bytes();
    let q_4g = fourgram_bitset(qb);
    let q_ast = ast_norm_hash(q);

    let mut max_substr: u32 = 0;
    let mut min_jacc:  u32 = 100;
    let mut max_lcs:   u32 = 0;
    for d in docs {
        let db = d.as_bytes();
        // 1. substring (短い q なら全 doc に対して走らせる)
        let s = longest_common_substring(qb, db);
        if s > max_substr { max_substr = s; }
        // 2. Jaccard
        let d_4g = fourgram_bitset(db);
        let j = jaccard_percent(&q_4g, &d_4g);
        if j < min_jacc { min_jacc = j; }
        // 3. LCS (時間制約: |q| > 2000 か |d| > 2000 の場合は冒頭 2000 byte に制限)
        let qb_t = if qb.len() > 2000 { &qb[..2000] } else { qb };
        let db_t = if db.len() > 2000 { &db[..2000] } else { db };
        let l = lcs_length(qb_t, db_t);
        if l > max_lcs { max_lcs = l; }
    }
    let coll: u32 = if precomputed_ast_set.contains(&q_ast) { 1 } else { 0 };
    NoveltyScore {
        max_substr_len: max_substr,
        min_jacc_pct: min_jacc,
        max_lcs_len: max_lcs,
        ast_collision: coll,
    }
}
