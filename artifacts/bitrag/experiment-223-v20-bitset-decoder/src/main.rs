// E223: bitset → 文字列デコーダ (V=2^20 拡張版, beam search)
//
// E185 派生。WORDS=1024 (V=2^16=65,536) → WORDS=16384 (V=2^20=1,048,576) に拡張。
// 1 doc あたりビットマップサイズ 8KB → 128KB (×16)。
// 4-gram → bit ハッシュは FNV-1a + (h ^ h>>32) & 0x000FFFFF (V=2^20 マスク)。
// E222 で V=2^20 が衝突実質ゼロ (avg 0.82 個/bit) と確認済 → 復元品質が
// E221 (V=2^16, micro-Jaccard 0.001) からどこまで戻るかを直接測る。
//
// 公理 A0: 整数のみ。

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

const N_GRAM: usize = 4;
const WORDS: usize = 16384;
const V: usize = WORDS * 64;
const V_MASK: u64 = (V as u64) - 1;

// NDOC は corpus 起動時に sweep.sh 経由で sed 切替 (default 8)
const NDOC: usize = 8;

const N_RESTARTS: usize = 8;
const T_MAX: usize = 2000;
const K_REDUCE: usize = 100;

// デコーダ default パラメタ
const L_MAX_DEFAULT: usize = 200;
const TOPK_NEXT: usize = 8;        // 各状態で展開する次文字候補数 (頻度上位)
const STARTS_PER_BEAM: usize = 1;  // 開始 4-gram あたり初期 beam 1 本
// スコア重み (整数のみ, A0):  hit (b の active bit を新規カバー) = +HIT_W
//                            miss (active 外を新規消費) = -MISS_W
//                            seen 済 = 0
// HIT_W >> MISS_W にすると, スパースな b (popcount=100/65536) で
// 1 hit の価値が大きくなり beam が長く展開されてヒットを探しに行く。
const HIT_W: i64 = 10;
const MISS_W: i64 = 1;

type Bitmap = [u64; WORDS];

// ── ビット操作 ────────────────────────────────────────────
#[inline]
fn nhm_u32(s: &[char]) -> u32 {
    // FNV-1a 64bit → XOR-fold with h>>32 → mask to V=2^20.
    // E222 と同じレシピ (bits=20: h>>32 のみ XOR, h>>16 は XOR しない)。
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32)) & V_MASK) as u32
}
#[inline]
fn set_bit(b: &mut Bitmap, h: u32) {
    b[(h >> 6) as usize] |= 1u64 << (h & 63);
}
#[inline]
fn test_bit(b: &Bitmap, v: usize) -> bool {
    (b[v >> 6] >> (v & 63)) & 1 == 1
}
#[inline]
fn pop(b: &Bitmap) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}
#[inline]
fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline]
fn or_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] | b[w]).count_ones(); }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u32(&chars[i..i + N_GRAM]));
    }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n { return build_bitmap(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn build_docs(chars: &[char]) -> (Vec<Bitmap>, Vec<(usize, usize)>) {
    let n = chars.len();
    let seg_w = n / NDOC;
    let mut docs = Vec::with_capacity(NDOC);
    let mut spans = Vec::with_capacity(NDOC);
    for i in 0..NDOC {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        docs.push(build_bitmap_wrap(chars, s, s + elen));
        spans.push((s, s + elen));
    }
    (docs, spans)
}

// ── RNG ──────────────────────────────────────────────────
struct Rng { s: u64 }
impl Rng {
    fn new(seed: u64) -> Self { Rng { s: seed.wrapping_add(0x9e3779b97f4a7c15) } }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}
fn random_b(rng: &mut Rng) -> Bitmap {
    let mut b = [0u64; WORDS];
    for w in 0..WORDS { b[w] = rng.next(); }
    b
}

// ── b_AND_g 計算 (E184/E175c と同等) ─────────────────────
fn build_a_transpose(docs: &[Bitmap]) -> Vec<u32> {
    assert!(NDOC <= 32);
    let mut at = vec![0u32; V];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                at[w * 64 + bit] |= 1u32 << i;
                word &= word - 1;
            }
        }
    }
    at
}
struct PatternIndex { patterns: Vec<u32>, v_lists: Vec<Vec<u32>> }
fn build_pattern_index(at: &[u32]) -> PatternIndex {
    let mut map: HashMap<u32, Vec<u32>> = HashMap::new();
    for v in 0..V { map.entry(at[v]).or_default().push(v as u32); }
    let mut patterns = Vec::with_capacity(map.len());
    let mut v_lists = Vec::with_capacity(map.len());
    for (p, vs) in map.into_iter() { patterns.push(p); v_lists.push(vs); }
    PatternIndex { patterns, v_lists }
}
fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> Vec<i64> {
    (0..NDOC).map(|i| and_pop(&docs[i], b) as i64).collect()
}
fn steepest_step_simd(b: &mut Bitmap, q: &mut [i64], at: &[u32], pidx: &PatternIndex, g: usize) -> bool {
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    let cur_gap = q[g] - max_other;
    let mut best_v: i32 = -1;
    let mut best_gap = cur_gap;
    for (pi, &p) in pidx.patterns.iter().enumerate() {
        let p_g_bit = ((p >> g) & 1) as i64;
        let new_qg_pos = q[g] + p_g_bit;
        let new_qg_neg = q[g] - p_g_bit;
        let mut new_max_pos = i64::MIN;
        let mut new_max_neg = i64::MIN;
        for j in 0..NDOC {
            if j == g { continue; }
            let bit = ((p >> j) & 1) as i64;
            let np = q[j] + bit;
            let nn = q[j] - bit;
            if np > new_max_pos { new_max_pos = np; }
            if nn > new_max_neg { new_max_neg = nn; }
        }
        let new_gap_pos = new_qg_pos - new_max_pos;
        let new_gap_neg = new_qg_neg - new_max_neg;
        if new_gap_pos > best_gap {
            for &v in &pidx.v_lists[pi] {
                if !test_bit(b, v as usize) { best_v = v as i32; best_gap = new_gap_pos; break; }
            }
        }
        if new_gap_neg > best_gap {
            for &v in &pidx.v_lists[pi] {
                if test_bit(b, v as usize) { best_v = v as i32; best_gap = new_gap_neg; break; }
            }
        }
    }
    if best_v >= 0 {
        let v = best_v as usize;
        let p = at[v];
        let sign: i64 = if test_bit(b, v) { -1 } else { 1 };
        for i in 0..NDOC { if (p >> i) & 1 == 1 { q[i] += sign; } }
        b[v >> 6] ^= 1u64 << (v & 63);
        true
    } else { false }
}
fn compute_b_and(docs: &[Bitmap], seed: u64) -> Vec<Bitmap> {
    let at = build_a_transpose(docs);
    let pidx = build_pattern_index(&at);
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(NDOC);
    for g in 0..NDOC {
        let mut acc: Bitmap = [u64::MAX; WORDS];
        for _r in 0..N_RESTARTS {
            let mut b = random_b(&mut rng);
            let mut q = score_a_dot_b(docs, &b);
            for _t in 0..T_MAX {
                if !steepest_step_simd(&mut b, &mut q, &at, &pidx, g) { break; }
            }
            for w in 0..WORDS { acc[w] &= b[w]; }
        }
        out.push(acc);
    }
    out
}
fn greedy_reduce(docs: &[Bitmap], b_init: &Bitmap, g: usize, k_target: usize) -> Bitmap {
    let mut b = *b_init;
    let mut q = score_a_dot_b(docs, &b);
    let mut cur_pop = pop(&b) as usize;
    while cur_pop > k_target {
        let mut max_other_j = 0usize;
        let mut max_other_v = i64::MIN;
        for j in 0..NDOC {
            if j != g && q[j] > max_other_v { max_other_v = q[j]; max_other_j = j; }
        }
        // 各ワードを popcount/AND/NOT で評価。 score = o_bit - g_bit ∈ {-1,0,1}.
        // s=+1: bw & ow & !gw, s=0: bw & (gw ^ ow ^ ALL?) → bw & !(bw & gw & !ow) で…
        //   正確には s=0 ⇔ g_bit==o_bit. つまり b & ((!gw & !ow) | (gw & ow)).
        // s=-1: bw & gw & !ow.
        // 元実装と互換: グローバル最大スコアの中で最小 v を選ぶ (ワード走査順 & trailing_zeros).
        let mut best_v: i32 = -1;
        let mut best_score: i32 = i32::MIN;
        let dg = &docs[g];
        let do_ = &docs[max_other_j];
        for w in 0..WORDS {
            let bw = b[w];
            if bw == 0 { continue; }
            let gw = dg[w];
            let ow = do_[w];
            let pos = bw & ow & !gw;          // s=+1
            if pos != 0 {
                if best_score < 1 {
                    best_score = 1;
                    best_v = (w * 64 + pos.trailing_zeros() as usize) as i32;
                }
                // 1 はグローバル最大なので以降探索不要
                break;
            }
            if best_score < 0 {
                let zero = bw & !(gw ^ ow);    // s=0  (gw==ow なるビット)
                if zero != 0 {
                    best_score = 0;
                    best_v = (w * 64 + zero.trailing_zeros() as usize) as i32;
                } else if best_score == i32::MIN {
                    // 残りは s=-1 のみ
                    best_score = -1;
                    best_v = (w * 64 + bw.trailing_zeros() as usize) as i32;
                }
            }
        }
        if best_v < 0 { break; }
        let v = best_v as usize;
        for i in 0..NDOC { if test_bit(&docs[i], v) { q[i] -= 1; } }
        b[v >> 6] ^= 1u64 << (v & 63);
        cur_pop -= 1;
    }
    b
}
fn reduce_all(docs: &[Bitmap], b_and_full: &[Bitmap], k_target: usize) -> Vec<Bitmap> {
    (0..NDOC).map(|g| greedy_reduce(docs, &b_and_full[g], g, k_target)).collect()
}

// ── n-gram 遷移グラフ (Step 1) ─────────────────────────────
//
// trans3[(c0,c1,c2)] = Vec<(next_char, count)> sorted by count desc, top TOPK_NEXT
// start4 = corpus 4-grams keyed by nhm bit  →  Vec<([char;4], count)>
struct Trans {
    // 3-gram prefix → (next_char, count) sorted by count desc
    trans3: HashMap<[char; 3], Vec<(char, u32)>>,
    // bit (16-bit) → list of (4-gram, count) (corpus 4-grams whose nhm hits that bit)
    by_bit: Vec<Vec<([char; 4], u32)>>,
}
fn build_trans(chars: &[char]) -> Trans {
    let mut tcnt: HashMap<[char; 3], HashMap<char, u32>> = HashMap::new();
    // V=2^20 では 1M 個の空 HashMap を最初から確保するとオーバーヘッドが大きいので
    // sparse HashMap で集めてから dense Vec に展開する。
    let mut bits_sp: HashMap<u32, HashMap<[char; 4], u32>> = HashMap::new();
    if chars.len() >= N_GRAM {
        for i in 0..=chars.len() - N_GRAM {
            let g = [chars[i], chars[i + 1], chars[i + 2], chars[i + 3]];
            let prefix = [g[0], g[1], g[2]];
            *tcnt.entry(prefix).or_default().entry(g[3]).or_insert(0) += 1;
            let h = nhm_u32(&g);
            *bits_sp.entry(h).or_default().entry(g).or_insert(0) += 1;
        }
    }
    let mut trans3: HashMap<[char; 3], Vec<(char, u32)>> = HashMap::with_capacity(tcnt.len());
    for (k, m) in tcnt {
        let mut v: Vec<(char, u32)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        if v.len() > TOPK_NEXT { v.truncate(TOPK_NEXT); }
        trans3.insert(k, v);
    }
    // dense 展開: V=2^20 の全 bit に空 Vec を用意し、sparse から該当 bit に流し込む
    let mut by_bit: Vec<Vec<([char; 4], u32)>> = (0..V).map(|_| Vec::new()).collect();
    for (h, m) in bits_sp {
        let mut v: Vec<([char; 4], u32)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        by_bit[h as usize] = v;
    }
    Trans { trans3, by_bit }
}

// ── beam search デコーダ (Step 2) ─────────────────────────
//
// state: (parent index in prev frontier, char added at this step, score, seen bitmap)
// 開始: 各 active bit に対応する corpus 4-gram の中で count 上位 ones を seed beam とする
// 拡張: 末尾 3 文字から trans3 を引き、各候補の new 4-gram の hit/miss を評価
//
// スコア: +1 if seen 未マークかつ b[pos]=1, -1 if seen 未マークかつ b[pos]=0, 0 if seen 済
//
// 返り値: (best_string_chars, best_score, |B|=B 個の最終 frontier の中で最大スコア)

#[derive(Clone)]
struct Beam {
    chars: Vec<char>,
    score: i64,
    seen: Box<[u64; WORDS]>,
}

fn decode_beam(b: &Bitmap, trans: &Trans, beam_w: usize, l_max: usize) -> Beam {
    // ── 初期 beam を構築: b の active bit に対応する corpus 4-gram top ones
    let mut seeds: Vec<([char; 4], u32, u32)> = Vec::new();
    for w in 0..WORDS {
        let mut word = b[w];
        while word != 0 {
            let bit = word.trailing_zeros() as usize;
            let pos = (w * 64 + bit) as u32;
            for &(g, c) in &trans.by_bit[pos as usize] {
                seeds.push((g, c, pos));
            }
            word &= word - 1;
        }
    }
    seeds.sort_by(|a, b| b.1.cmp(&a.1));
    let n_seed = seeds.len().min(beam_w * STARTS_PER_BEAM);
    let mut frontier: Vec<Beam> = Vec::with_capacity(n_seed.max(1));
    for &(g, _cnt, pos) in &seeds[..n_seed] {
        let mut seen = Box::new([0u64; WORDS]);
        seen[(pos >> 6) as usize] |= 1u64 << (pos & 63);
        frontier.push(Beam {
            chars: vec![g[0], g[1], g[2], g[3]],
            score: HIT_W, // 必ず b[pos]=1 で +HIT_W
            seen,
        });
    }
    if frontier.is_empty() {
        // fallback: 空入力. corpus 全 4-gram から count top 1 を 1 本だけ
        let mut all: Vec<([char; 4], u32)> = trans.by_bit.iter().flatten().cloned().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1));
        if let Some(&(g, _)) = all.first() {
            let pos = nhm_u32(&g);
            let mut seen = Box::new([0u64; WORDS]);
            seen[(pos >> 6) as usize] |= 1u64 << (pos & 63);
            let s0 = if test_bit(b, pos as usize) { HIT_W } else { -MISS_W };
            frontier.push(Beam { chars: vec![g[0], g[1], g[2], g[3]], score: s0, seen });
        } else {
            return Beam { chars: vec![], score: 0, seen: Box::new([0u64; WORDS]) };
        }
    }
    // Prune to beam_w by score (all seed score==1, so just truncate)
    if frontier.len() > beam_w { frontier.truncate(beam_w); }

    let mut best = frontier.iter().max_by_key(|b| b.score).cloned().unwrap();
    if best.chars.len() < 4 { return best; }

    // ── 拡張ループ
    for _step in 4..l_max {
        let mut cands: Vec<Beam> = Vec::with_capacity(frontier.len() * TOPK_NEXT);
        for parent in &frontier {
            let n = parent.chars.len();
            let prefix: [char; 3] = [parent.chars[n - 3], parent.chars[n - 2], parent.chars[n - 1]];
            let nexts = match trans.trans3.get(&prefix) {
                Some(v) => v,
                None => continue,
            };
            for &(c, _cnt) in nexts {
                let g = [prefix[0], prefix[1], prefix[2], c];
                let pos = nhm_u32(&g) as usize;
                let already = (parent.seen[pos >> 6] >> (pos & 63)) & 1 == 1;
                let dscore: i64 = if already {
                    0
                } else if test_bit(b, pos) {
                    HIT_W
                } else {
                    -MISS_W
                };
                let mut seen = parent.seen.clone();
                seen[pos >> 6] |= 1u64 << (pos & 63);
                let mut chars = parent.chars.clone();
                chars.push(c);
                cands.push(Beam { chars, score: parent.score + dscore, seen });
            }
        }
        if cands.is_empty() { break; }
        // 上位 beam_w を選択 (partial sort)
        cands.sort_by(|a, b| b.score.cmp(&a.score));
        if cands.len() > beam_w { cands.truncate(beam_w); }
        // best 更新
        if let Some(top) = cands.iter().max_by_key(|b| b.score) {
            if top.score > best.score { best = top.clone(); }
        }
        frontier = cands;
    }
    best
}

// ── 4-gram Jaccard 計算 (整数 popcount) ───────────────────
fn jaccard4(a: &Bitmap, b: &Bitmap) -> (u32, u32) {
    (and_pop(a, b), or_pop(a, b))
}

// ── rustc 構文チェック (タイムアウト無し, 依存無し crate-type=lib) ──
// 出力 stderr の "error" 行数を返す。rustc が無い場合は -1。
fn rustc_syntax_errors(s: &str) -> i32 {
    let mut child = match Command::new("rustc")
        .args(["--edition=2021", "--crate-type=lib", "--emit=metadata",
               "-o", "/dev/null", "-Zparse-only", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
        .spawn() {
        Ok(c) => c,
        Err(_) => {
            // -Zparse-only は nightly 限定。fallback: 通常コンパイル
            return rustc_syntax_errors_full(s);
        }
    };
    if let Some(mut sin) = child.stdin.take() {
        let _ = sin.write_all(s.as_bytes());
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(_) => return -1,
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    stderr.lines().filter(|l| l.starts_with("error")).count() as i32
}
fn rustc_syntax_errors_full(s: &str) -> i32 {
    let mut child = match Command::new("rustc")
        .args(["--edition=2021", "--crate-type=lib", "--emit=metadata",
               "-o", "/dev/null", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
        .spawn() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    if let Some(mut sin) = child.stdin.take() {
        let _ = sin.write_all(s.as_bytes());
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(_) => return -1,
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    stderr.lines().filter(|l| l.starts_with("error")).count() as i32
}

// ── corpus loaders ────────────────────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t); s.push('\n');
    }
    s
}
fn load_rust() -> String {
    // BITRAG_CORPUS_DIR: 任意ディレクトリを再帰スキャン (例: corpus-rust-10k/dataset)
    // BITRAG_CORPUS_MAX_BYTES: 取り込みバイト上限 (default 50MB, 0 = 無制限)
    if let Ok(custom) = std::env::var("BITRAG_CORPUS_DIR") {
        let max_bytes: usize = std::env::var("BITRAG_CORPUS_MAX_BYTES")
            .ok().and_then(|s| s.parse().ok()).unwrap_or(50_000_000);
        return load_rust_dir_recursive(&custom, max_bytes);
    }
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub).unwrap()
            .filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
            }
        }
    }
    s
}

fn load_rust_dir_recursive(dir: &str, max_bytes: usize) -> String {
    use std::path::PathBuf;
    fn walk(d: &PathBuf, out: &mut Vec<PathBuf>) {
        if let Ok(it) = fs::read_dir(d) {
            for e in it.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if p.extension().map(|e| e == "rs").unwrap_or(false) { out.push(p); }
            }
        }
    }
    let mut entries: Vec<PathBuf> = Vec::new();
    walk(&PathBuf::from(dir), &mut entries);
    entries.sort();
    let mut s = String::new();
    for p in entries {
        if max_bytes > 0 && s.len() >= max_bytes { break; }
        if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
    }
    eprintln!("[load_rust] BITRAG_CORPUS_DIR={} max_bytes={} loaded={} bytes", dir, max_bytes, s.len());
    s
}
fn load_mixture() -> String {
    let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s
}

// ── 主処理: 1 corpus × beam sweep × NDOC docs ───────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    println!("\n========== [{}] NDOC={}, V={}, chars={} ==========", label, NDOC, V, chars.len());
    let (docs, spans) = build_docs(&chars);
    let trans = build_trans(&chars);
    println!("  trans3 states: {}, by_bit non-empty: {}",
        trans.trans3.len(),
        trans.by_bit.iter().filter(|v| !v.is_empty()).count());

    // Step 1: b_AND_g (k=100) compute
    println!("  -- compute b_AND_g (R={}, T_MAX={}, K_REDUCE={}) --", N_RESTARTS, T_MAX, K_REDUCE);
    let t0 = std::time::Instant::now();
    let b_full = compute_b_and(&docs, 0x9d65 ^ (label.len() as u64));
    let b_cards = reduce_all(&docs, &b_full, K_REDUCE);
    println!("  b_AND_g compute+reduce: {} ms", t0.elapsed().as_millis());
    for g in 0..NDOC {
        println!("    b_AND_g[{}] popcount={}", g, pop(&b_cards[g]));
    }

    // Step 3: 全 doc を decode (デフォルト B=128)
    let beam_default: usize = 128;
    println!("\n  ── full decode all NDOC docs at B={} ──", beam_default);
    println!("  {:>3} | {:>5} | {:>5} | {:>4}/{:>4}={:>5} | {:>5}",
        "doc", "len", "score", "∩", "∪", "Jacc%", "rustc");
    let mut tot_jacc_num: u64 = 0;
    let mut tot_jacc_den: u64 = 0;
    let mut tot_rustc_err: i64 = 0;
    let mut rustc_runs: i64 = 0;
    for g in 0..NDOC {
        let t1 = std::time::Instant::now();
        let best = decode_beam(&b_cards[g], &trans, beam_default, L_MAX_DEFAULT);
        let dt = t1.elapsed().as_millis();
        let s_chars: &[char] = &best.chars;
        let s_str: String = s_chars.iter().collect();
        let dec_bm = build_bitmap(s_chars);
        // 元コーパス (= doc[g] のセグメント) の 4-gram bitmap
        let (ds, de) = spans[g];
        let orig_bm = build_bitmap_wrap(&chars, ds, de);
        let (inter, uni) = jaccard4(&dec_bm, &orig_bm);
        let jac_pct = if uni == 0 { 0 } else { (inter * 1000 + uni / 2) / uni };
        // rustc syntax — Rust corpus のみ実行 (Law/Mixture は意味薄)
        let rustc_err = if label == "rust" {
            tot_rustc_err += rustc_syntax_errors(&s_str) as i64;
            rustc_runs += 1;
            tot_rustc_err
        } else { -1 };
        println!("  {:>3} | {:>5} | {:>5} | {:>4}/{:>4}={:>3}.{} | {:>5} ({} ms)",
            g, s_chars.len(), best.score, inter, uni, jac_pct/10, jac_pct%10,
            rustc_err, dt);
        tot_jacc_num += inter as u64;
        tot_jacc_den += uni.max(1) as u64;
        // 出力先頭 80 字 (debug)
        let preview: String = s_chars.iter().take(80).collect();
        println!("       preview: {:?}", preview);
        // BITRAG_DECODE_OUT_DIR: 指定時は doc ごとにデコード結果を保存
        //   出力名: <label>_doc<g>.rs
        if let Ok(outdir) = std::env::var("BITRAG_DECODE_OUT_DIR") {
            let _ = fs::create_dir_all(&outdir);
            let path = format!("{}/{}_doc{:03}.rs", outdir, label, g);
            let _ = fs::write(&path, &s_str);
        }
    }
    println!("  micro-Jaccard (Σ∩/Σ∪) = {}/{} = {:.3}",
        tot_jacc_num, tot_jacc_den,
        if tot_jacc_den == 0 { 0.0 } else { (tot_jacc_num as f64) / (tot_jacc_den as f64) });
    if rustc_runs > 0 {
        println!("  avg rustc syntax errors per doc = {:.2}",
            (tot_rustc_err as f64) / (rustc_runs as f64));
    }

    // Step 4: beam width sweep on doc 0
    println!("\n  ── beam width sweep on doc[0] ──");
    println!("  {:>5} | {:>5} | {:>5} | {:>5} | {:>6}",
        "B", "len", "score", "Jacc%", "ms");
    let (ds, de) = spans[0];
    let orig_bm = build_bitmap_wrap(&chars, ds, de);
    for b_w in [8usize, 32, 128, 512] {
        let t1 = std::time::Instant::now();
        let best = decode_beam(&b_cards[0], &trans, b_w, L_MAX_DEFAULT);
        let dt = t1.elapsed().as_millis();
        let dec_bm = build_bitmap(&best.chars);
        let (inter, uni) = jaccard4(&dec_bm, &orig_bm);
        let jac_pct = if uni == 0 { 0 } else { (inter * 1000 + uni / 2) / uni };
        println!("  {:>5} | {:>5} | {:>5} | {:>3}.{} | {:>6}",
            b_w, best.chars.len(), best.score, jac_pct/10, jac_pct%10, dt);
    }

    // Step 4b: A 出力 patchwork サンプル — k=2 OR/AND の代表 1 件
    println!("\n  ── patchwork sample (doc 0 OR doc 1, OR/AND) ──");
    let mut or_card: Bitmap = [0u64; WORDS];
    let mut and_card: Bitmap = [u64::MAX; WORDS];
    for w in 0..WORDS {
        or_card[w] = b_cards[0][w] | b_cards[1][w];
        and_card[w] = b_cards[0][w] & b_cards[1][w];
    }
    for (name, card) in [("OR", &or_card), ("AND", &and_card)] {
        let popc = pop(card);
        if popc == 0 {
            println!("  patchwork {}: popcount=0 (skip)", name);
            continue;
        }
        let t1 = std::time::Instant::now();
        let best = decode_beam(card, &trans, beam_default, L_MAX_DEFAULT);
        let dt = t1.elapsed().as_millis();
        let dec_bm = build_bitmap(&best.chars);
        // 比較対象: doc 0 ∪ doc 1 の 4-gram bitmap
        let (ds0, de0) = spans[0];
        let (ds1, de1) = spans[1];
        let bm0 = build_bitmap_wrap(&chars, ds0, de0);
        let bm1 = build_bitmap_wrap(&chars, ds1, de1);
        let mut union_bm = [0u64; WORDS];
        for w in 0..WORDS { union_bm[w] = bm0[w] | bm1[w]; }
        let (inter, uni) = jaccard4(&dec_bm, &union_bm);
        let jac_pct = if uni == 0 { 0 } else { (inter * 1000 + uni / 2) / uni };
        let rustc_err = if label == "rust" {
            rustc_syntax_errors(&best.chars.iter().collect::<String>())
        } else { -1 };
        println!("  patchwork {}: card_pop={} len={} score={} Jacc={}.{}% rustc={} ({} ms)",
            name, popc, best.chars.len(), best.score, jac_pct/10, jac_pct%10, rustc_err, dt);
    }
}

fn main() {
    println!("=== E185 START bitset-decoder beam search ===");
    println!("[config] NDOC={}, V={}, N_GRAM={}, R={}, T_MAX={}, K_REDUCE={}, L_MAX={}, TOPK_NEXT={}",
        NDOC, V, N_GRAM, N_RESTARTS, T_MAX, K_REDUCE, L_MAX_DEFAULT, TOPK_NEXT);

    let sel = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "all".to_string());
    println!("[corpus selector] BITRAG_CORPUS = {}", sel);

    if sel == "law" || sel == "all" { run_corpus("law", &load_law()); }
    if sel == "rust" || sel == "all" { run_corpus("rust", &load_rust()); }
    if sel == "mixture" || sel == "all" { run_corpus("mixture", &load_mixture()); }

    println!("\n=== E185 END ===");
}
