// E176e: コア bit の n-gram 解読とモジュール対応
//
// 流れ:
//   1. R=8 の SIMD 離散 GD で b_r を求め, AND 合成して b_and を作る (E176d 準拠)
//   2. greedy_prune_to_k で b_and を k ∈ {50, 100, 200} に絞り core bit を取得
//   3. 各 core bit に衝突している実 4-gram (UTF-8 chars) を逆引きし,
//      doc g 内出現頻度 vs 他 doc 出現頻度比 (簡易 TF-IDF) を計算
//   4. ハイブリッド入力 b' = (core k bit) ∪ (タグ bit V+g) を V'=V+NDOC 拡張行列に
//      流し, argmax(A'·b') = g を確認 (タグ単独 / core 単独 / ハイブリッド比較)
//   5. クラスタタグの整合性は現状の bitrag に階層タグ生成器が未統合のため skip,
//      その理由を記録
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::sync::Arc;
use std::thread;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;          // 65536 bit
const NDOC: usize = 16;               // sweep.sh で sed 書換
const WORDS_EXT: usize = WORDS + (NDOC + 63) / 64;
const KS: [usize; 3] = [50, 100, 200];
const TOP_DECODE_PER_K: usize = 20;   // ファイル出力する代表 4-gram 数

type Bitmap = [u64; WORDS];
type BitmapExt = [u64; WORDS_EXT];

#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32; for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); } s
}
#[inline] fn test_bit(b: &Bitmap, p: usize) -> bool { (b[p >> 6] >> (p & 63)) & 1 == 1 }

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM { set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM])); }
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
fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC).map(|i| {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ── 同じ wrap で doc 内 4-gram を反復し, doc 別出現回数を集計 ───────
fn build_ngram_doc_counts(chars: &[char])
    -> (HashMap<[char; 4], [u32; NDOC]>, HashMap<u16, Vec<[char; 4]>>)
{
    let n = chars.len();
    let seg_w = n / NDOC;
    let mut counts: HashMap<[char; 4], [u32; NDOC]> = HashMap::new();
    for i in 0..NDOC {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        let end = s + elen;
        let mut buf: Vec<char> = Vec::with_capacity(elen);
        if end <= n { buf.extend_from_slice(&chars[s..end]); }
        else { buf.extend_from_slice(&chars[s..n]); buf.extend_from_slice(&chars[0..end - n]); }
        if buf.len() < N_GRAM { continue; }
        for w in 0..=buf.len() - N_GRAM {
            let key = [buf[w], buf[w + 1], buf[w + 2], buf[w + 3]];
            let entry = counts.entry(key).or_insert([0u32; NDOC]);
            entry[i] += 1;
        }
    }
    // bucket → 衝突 4-gram 一覧
    let mut bucket: HashMap<u16, Vec<[char; 4]>> = HashMap::new();
    for (k, _) in counts.iter() {
        let h = nhm_u16(k);
        bucket.entry(h).or_default().push(*k);
    }
    (counts, bucket)
}

// ── RNG / 探索 (E176d より移植, AND 合成のみ) ─────────────────────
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
    let mut b: Bitmap = [0u64; WORDS];
    for w in 0..WORDS { b[w] = rng.next(); }
    b
}
fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> [i64; NDOC] {
    let mut s = [0i64; NDOC];
    for i in 0..NDOC { s[i] = and_pop(&docs[i], b) as i64; }
    s
}

fn build_a_transpose(docs: &[Bitmap]) -> Vec<u32> {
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
fn steepest_step_simd(b: &mut Bitmap, q: &mut [i64; NDOC],
                      at: &[u32], pidx: &PatternIndex, g: usize) -> bool {
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    let cur_gap = q[g] - max_other;
    let mut best_v: i32 = -1;
    let mut best_gap = cur_gap;
    for (pi, &p) in pidx.patterns.iter().enumerate() {
        let p_g_bit = ((p >> g) & 1) as i64;
        let new_qg_pos = q[g] + p_g_bit;
        let mut new_max_pos = i64::MIN;
        let new_qg_neg = q[g] - p_g_bit;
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
                if !test_bit(b, v as usize) {
                    best_v = v as i32; best_gap = new_gap_pos; break;
                }
            }
        }
        if new_gap_neg > best_gap {
            for &v in &pidx.v_lists[pi] {
                if test_bit(b, v as usize) {
                    best_v = v as i32; best_gap = new_gap_neg; break;
                }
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

fn search_b_and_per_doc(docs: &[Bitmap], n_restarts: usize, t_max: usize,
                        n_threads: usize, seed: u64) -> Vec<Bitmap>
{
    let at = build_a_transpose(docs);
    let pidx = build_pattern_index(&at);
    let docs_arc: Arc<Vec<Bitmap>> = Arc::new(docs.to_vec());
    let at_arc = Arc::new(at);
    let pidx_arc = Arc::new(pidx);
    let mut tasks: Vec<(usize, usize)> = Vec::new();
    for g in 0..NDOC { for r in 0..n_restarts { tasks.push((g, r)); } }
    let n_t = n_threads.min(tasks.len()).max(1);
    let chunks: Vec<Vec<(usize, usize)>> = (0..n_t).map(|tid| {
        tasks.iter().enumerate()
            .filter(|(i, _)| i % n_t == tid)
            .map(|(_, &t)| t).collect()
    }).collect();
    let results: Vec<(usize, Bitmap)> = thread::scope(|scope| {
        let handles: Vec<_> = chunks.into_iter().map(|my| {
            let docs = Arc::clone(&docs_arc);
            let at = Arc::clone(&at_arc);
            let pidx = Arc::clone(&pidx_arc);
            scope.spawn(move || {
                let mut local: Vec<(usize, Bitmap)> = Vec::new();
                for (g, r) in my {
                    let mut rng = Rng::new(seed.wrapping_add((g * 1024 + r) as u64)
                        .wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    let mut b = random_b(&mut rng);
                    let mut q = score_a_dot_b(&docs, &b);
                    for _ in 0..t_max {
                        if !steepest_step_simd(&mut b, &mut q, &at, &pidx, g) { break; }
                    }
                    local.push((g, b));
                }
                local
            })
        }).collect();
        let mut all = Vec::new();
        for h in handles { all.extend(h.join().unwrap()); }
        all
    });
    let mut by_g: Vec<Vec<Bitmap>> = vec![Vec::new(); NDOC];
    for (g, b) in results { by_g[g].push(b); }
    by_g.into_iter().map(|bs| {
        let mut acc: Bitmap = [u64::MAX; WORDS];
        for b in &bs { for w in 0..WORDS { acc[w] &= b[w]; } }
        acc
    }).collect()
}

// E176d 準拠: 削除前後の Δgap が最大の bit を 1 個ずつ落として popcount=k に
fn greedy_prune_to_k(b: &Bitmap, docs: &[Bitmap], g: usize, k: usize) -> Bitmap {
    let mut cur = *b;
    let mut q = score_a_dot_b(docs, &cur);
    loop {
        let pop = pop_bm(&cur) as usize;
        if pop <= k { break; }
        let mut mo = i64::MIN;
        let mut mo_j = NDOC;
        for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; mo_j = j; } }
        let mut best_v: i64 = i64::MIN;
        let mut best_pos: usize = usize::MAX;
        for w in 0..WORDS {
            let mut word = cur[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                word &= word - 1;
                let dg  = if test_bit(&docs[g],   v) { 1 } else { 0 };
                let dmo = if test_bit(&docs[mo_j], v) { 1 } else { 0 };
                let dgap: i64 = (dmo - dg) as i64;
                if dgap > best_v { best_v = dgap; best_pos = v; }
            }
        }
        if best_pos == usize::MAX { break; }
        cur[best_pos >> 6] &= !(1u64 << (best_pos & 63));
        for i in 0..NDOC { if test_bit(&docs[i], best_pos) { q[i] -= 1; } }
    }
    cur
}

fn argmax_of(s: &[i64; NDOC]) -> usize {
    let mut bi = 0; let mut bv = s[0];
    for i in 1..NDOC { if s[i] > bv { bv = s[i]; bi = i; } }
    bi
}

// ── 拡張行列 (V'=V+NDOC) の操作 ───────────────────────────────────
fn embed_with_tag(d: &Bitmap, doc_id: usize) -> BitmapExt {
    let mut o = [0u64; WORDS_EXT];
    o[..WORDS].copy_from_slice(d);
    let pos = V + doc_id;
    o[pos >> 6] |= 1u64 << (pos & 63);
    o
}
fn ext_from_v_bits(b: &Bitmap, tag: Option<usize>) -> BitmapExt {
    let mut o = [0u64; WORDS_EXT];
    o[..WORDS].copy_from_slice(b);
    if let Some(t) = tag {
        let pos = V + t;
        o[pos >> 6] |= 1u64 << (pos & 63);
    }
    o
}
fn and_pop_ext(a: &BitmapExt, b: &BitmapExt) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS_EXT { s += (a[w] & b[w]).count_ones(); }
    s
}
fn score_ext(docs_ext: &[BitmapExt], b: &BitmapExt) -> [i64; NDOC] {
    let mut s = [0i64; NDOC];
    for i in 0..NDOC { s[i] = and_pop_ext(&docs_ext[i], b) as i64; }
    s
}

// ── decode + tf-idf 出力 ──────────────────────────────────────────
fn write_decode_table(label: &str, k: usize, core_bits: &[Vec<u16>],
                      bucket: &HashMap<u16, Vec<[char; 4]>>,
                      counts: &HashMap<[char; 4], [u32; NDOC]>,
                      out_path: &str)
{
    let mut f = fs::File::create(out_path).expect("create out");
    writeln!(f, "# E176e core 4-gram decode  (corpus={}, k={}, NDOC={})", label, k, NDOC).ok();
    writeln!(f, "# columns: rank  bit  4gram(escaped)  freq_g  sum_other  max_other  tfidf=1000*freq_g/(1+sum_other)").ok();
    for g in 0..NDOC {
        writeln!(f, "\n## doc g={}", g).ok();
        // 全 core bit について bucket 内 4-gram と tf-idf を計算し sort
        let mut rows: Vec<(u16, [char; 4], u32, u32, u32, u64)> = Vec::new();
        for &h in &core_bits[g] {
            if let Some(grams) = bucket.get(&h) {
                for ng in grams {
                    let cnts = counts.get(ng).copied().unwrap_or([0u32; NDOC]);
                    let fg = cnts[g];
                    let mut so: u32 = 0;
                    let mut mo: u32 = 0;
                    for j in 0..NDOC {
                        if j != g { so += cnts[j]; if cnts[j] > mo { mo = cnts[j]; } }
                    }
                    let tfidf = (fg as u64) * 1000 / (1 + so as u64);
                    rows.push((h, *ng, fg, so, mo, tfidf));
                }
            }
        }
        rows.sort_by(|a, b| b.5.cmp(&a.5));
        let n_show = rows.len().min(TOP_DECODE_PER_K);
        for (r, row) in rows.iter().take(n_show).enumerate() {
            let s: String = row.1.iter().map(|c| {
                if c.is_ascii_graphic() || *c == ' ' { c.to_string() }
                else { format!("\\u{:04x}", *c as u32) }
            }).collect();
            writeln!(f, "  {:>3}  bit={:5}  '{}'  fg={}  so={}  mo={}  tfidf={}",
                     r, row.0, s, row.2, row.3, row.4, row.5).ok();
        }
        // 集計: g-uniqueness 比率 = (fg > sum_other) な 4-gram の割合 (見やすさ用)
        let total = rows.len();
        let unique = rows.iter().filter(|r| r.2 > r.3).count();
        let collide_only_other = rows.iter().filter(|r| r.2 == 0).count();
        writeln!(f, "  -- summary: 4-grams={}, g-dominant(fg>sum_other)={} ({}%), absent_in_g={}",
                 total, unique,
                 if total == 0 { 0 } else { unique * 100 / total },
                 collide_only_other).ok();
    }
}

// ── ハイブリッド評価 ──────────────────────────────────────────────
fn eval_hybrid(label: &str, docs: &[Bitmap], core_bitmaps: &[Vec<Bitmap>])
{
    // docs_ext = doc[i] 末尾に tag bit (V+i)
    let docs_ext: Vec<BitmapExt> = (0..NDOC).map(|i| embed_with_tag(&docs[i], i)).collect();
    println!("\n  ── ハイブリッド (V'=V+NDOC, タグ末尾 bit 軸) ──");
    println!("    (a) tag-only           : b'=e_{{V+g}}  → argmax 検証");
    println!("    (b) core-only @ k      : b'=core_g_k  (V 部のみ)");
    println!("    (c) hybrid  @ k        : b'=core_g_k ∪ {{V+g}}");
    let mut tag_succ = 0u64;
    for g in 0..NDOC {
        let b = ext_from_v_bits(&[0u64; WORDS], Some(g));
        let s = score_ext(&docs_ext, &b);
        if argmax_of(&s) == g { tag_succ += 1; }
    }
    println!("    (a) tag-only : {}/{} ({}%)",
             tag_succ, NDOC, tag_succ * 100 / NDOC as u64);
    for (ki, &k) in KS.iter().enumerate() {
        let mut core_succ = 0u64;
        let mut hyb_succ  = 0u64;
        let mut sum_gap_core = 0i64;
        let mut sum_gap_hyb  = 0i64;
        for g in 0..NDOC {
            let core_b = &core_bitmaps[ki][g];
            let b_core = ext_from_v_bits(core_b, None);
            let b_hyb  = ext_from_v_bits(core_b, Some(g));
            let sc = score_ext(&docs_ext, &b_core);
            let sh = score_ext(&docs_ext, &b_hyb);
            let amc = argmax_of(&sc); if amc == g { core_succ += 1; }
            let amh = argmax_of(&sh); if amh == g { hyb_succ  += 1; }
            let mut moc = i64::MIN; let mut moh = i64::MIN;
            for j in 0..NDOC {
                if j != g {
                    if sc[j] > moc { moc = sc[j]; }
                    if sh[j] > moh { moh = sh[j]; }
                }
            }
            sum_gap_core += sc[g] - moc;
            sum_gap_hyb  += sh[g] - moh;
        }
        println!("    (b) core k={:3}: {}/{} ({}%)  avg gap={}",
                 k, core_succ, NDOC, core_succ * 100 / NDOC as u64,
                 sum_gap_core / NDOC as i64);
        println!("    (c) hybr k={:3}: {}/{} ({}%)  avg gap={}",
                 k, hyb_succ,  NDOC, hyb_succ  * 100 / NDOC as u64,
                 sum_gap_hyb  / NDOC as i64);
    }
    let _ = label;
}

// ── コーパス ──────────────────────────────────────────────────────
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
fn load_mixture() -> String { let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s }

fn run_corpus(label: &str, text: &str, out_dir: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    println!("\n══════ コーパス: {} (chars={}, NDOC={}, V={}) ══════", label, n, NDOC, V);
    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(pop_bm).collect();
    println!("  docs popcount min/max = {}/{}",
             pop.iter().min().unwrap(), pop.iter().max().unwrap());

    println!("\n  ── ステップ 1+2: SIMD 離散 GD (R=8, T_max=2000, threads=4) で b_and 構築 ──");
    let t0 = std::time::Instant::now();
    let b_and: Vec<Bitmap> = search_b_and_per_doc(&docs, 8, 2000, 4, 0x9d65);
    let ms = t0.elapsed().as_millis();
    let raw_pops: Vec<u32> = b_and.iter().map(pop_bm).collect();
    let mut raw_succ = 0u64;
    let mut raw_gap_sum = 0i64;
    for g in 0..NDOC {
        let q = score_a_dot_b(&docs, &b_and[g]);
        let mut mo = i64::MIN;
        for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; } }
        let gap = q[g] - mo;
        if gap > 0 { raw_succ += 1; }
        raw_gap_sum += gap;
    }
    let raw_pop_avg: u64 = raw_pops.iter().map(|&p| p as u64).sum::<u64>() / NDOC as u64;
    println!("    探索 {} ms / b_and avg pop = {} / 生 AND argmax=g {}/{} ({}%) avg gap={}",
             ms, raw_pop_avg, raw_succ, NDOC, raw_succ * 100 / NDOC as u64,
             raw_gap_sum / NDOC as i64);

    println!("\n  ── ステップ 2': greedy_prune_to_k (k ∈ {:?}) ──", KS);
    let mut core_bitmaps: Vec<Vec<Bitmap>> = vec![Vec::with_capacity(NDOC); KS.len()];
    let mut core_bits: Vec<Vec<Vec<u16>>> = vec![vec![Vec::new(); NDOC]; KS.len()];
    for (ki, &k) in KS.iter().enumerate() {
        let mut succ = 0u64; let mut gsum = 0i64; let mut psum = 0u64;
        for g in 0..NDOC {
            let bp = greedy_prune_to_k(&b_and[g], &docs, g, k);
            let pop = pop_bm(&bp) as u64;
            psum += pop;
            let q = score_a_dot_b(&docs, &bp);
            let mut mo = i64::MIN;
            for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; } }
            let gap = q[g] - mo;
            if gap > 0 { succ += 1; }
            gsum += gap;
            // bit index → bucket hash (= bit position 自体が hash 値)
            let mut bits: Vec<u16> = Vec::with_capacity(pop as usize);
            for w in 0..WORDS {
                let mut word = bp[w];
                while word != 0 {
                    let bit = word.trailing_zeros() as usize;
                    bits.push((w * 64 + bit) as u16);
                    word &= word - 1;
                }
            }
            core_bits[ki][g] = bits;
            core_bitmaps[ki].push(bp);
        }
        println!("    k={:3}: argmax=g {}/{} ({}%)  avg gap={}  avg pop={}",
                 k, succ, NDOC, succ * 100 / NDOC as u64,
                 gsum / NDOC as i64, psum / NDOC as u64);
    }

    println!("\n  ── ステップ 3: 4-gram 逆引き + tf-idf decode ──");
    let t1 = std::time::Instant::now();
    let (counts, bucket) = build_ngram_doc_counts(&chars);
    let total_unique_ng = counts.len();
    let total_buckets_used = bucket.len();
    println!("    unique 4-grams = {} / occupied buckets = {} (V={})",
             total_unique_ng, total_buckets_used, V);
    println!("    avg collisions per occupied bucket = {}.{}",
             total_unique_ng / total_buckets_used.max(1),
             ((total_unique_ng * 10) / total_buckets_used.max(1)) % 10);
    println!("    decode 表構築 {} ms", t1.elapsed().as_millis());
    for (ki, &k) in KS.iter().enumerate() {
        let path = format!("{}/core_4grams_{}_k{}.txt", out_dir, label, k);
        write_decode_table(label, k, &core_bits[ki], &bucket, &counts, &path);
        // 集計: 全 g にわたり (fg > sum_other) な 4-gram の割合 (識別力 indicator)
        let (mut total, mut g_dom) = (0u64, 0u64);
        for g in 0..NDOC {
            for &h in &core_bits[ki][g] {
                if let Some(grams) = bucket.get(&h) {
                    for ng in grams {
                        if let Some(c) = counts.get(ng) {
                            let fg = c[g];
                            let mut so = 0u32;
                            for j in 0..NDOC { if j != g { so += c[j]; } }
                            total += 1;
                            if fg > so { g_dom += 1; }
                        }
                    }
                }
            }
        }
        println!("    k={:3}: 4-grams={} g-dominant(fg>sum_other)={} ({}%) → {}",
                 k, total, g_dom,
                 if total == 0 { 0 } else { g_dom * 100 / total },
                 path);
    }

    println!("\n  ── ステップ 4: モジュールタグ × core bit ハイブリッド ──");
    eval_hybrid(label, &docs, &core_bitmaps);

    println!("\n  ── ステップ 5: クラスタタグ整合性 ──");
    println!("    skip: 現状の bitrag に AND クラスタタグ生成器 (Task #10 系) は未統合のため,");
    println!("    階層 ID bit が docs に未付与。代替として E176b モジュールタグ bit のみで");
    println!("    ハイブリッド検証済 (ステップ 4)。階層タグ統合後に再評価する。");
}

fn main() {
    println!("=== E176e-OUT-START コアbit のn-gram解読とモジュール対応 ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}, R=8, T_max=2000, KS={:?}",
             N_GRAM, V, NDOC, KS);
    println!("公理 A0 遵守: u64 / i64 / u8 / usize のみ。f32/f64 不使用。");

    let corpus = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "rust".to_string());
    let out_dir = std::env::var("BITRAG_OUT_DIR")
        .unwrap_or_else(|_| "results".to_string());
    fs::create_dir_all(&out_dir).ok();
    println!("\n[corpus selector] BITRAG_CORPUS = {}, OUT_DIR = {}", corpus, out_dir);
    match corpus.as_str() {
        "law"     => run_corpus("law",     &load_law(),     &out_dir),
        "rust"    => run_corpus("rust",    &load_rust(),    &out_dir),
        "mixture" => run_corpus("mixture", &load_mixture(), &out_dir),
        _ => panic!("unknown corpus: {}", corpus),
    }
    println!("\n=== E176e-OUT-END ===");
}
