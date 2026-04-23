// E178: ℤ gap 分布の測定
//
// 目的:
//   E174f / E175b で観測された「F2 上 q' = e_g 完全一致なのに
//   ℤ 評価では gap = q'[g] − max_{j≠g} q'[j] が一貫して負」という現象を、
//   平均値ではなく分布レベルで測定する。
//
//   3 コーパス (法律, GitHub Rust, Mixture) × 非特異な複数 NDOC を
//   sweep.sh で順に流し、各 g について
//     gap, q'[g], max_{j≠g} q'[j], popcount(b̂), 文字位置, 隣接 doc Hamming
//   を全件記録、整数ビン ASCII ヒストグラムで gap 分布を可視化、
//   gap > 0 の g (= F2 解が ℤ でも勝つケース) を別セクションに抜き出す。
//
// 公理 A0: f32/f64 不使用。u64/i64/i128/u8/usize のみ。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit
const NDOC: usize = 8;             // sweep.sh が sed で書き換える

type Bitmap = [u64; WORDS];

// ── ビット操作 ────────────────────────────────────────────────
#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline] fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] ^ b[w]).count_ones(); }
    s
}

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

// ── F2 NxN 行列 (NDOC ≤ 64 を u64 1 word で表現) ─────────────
type Row = u64;
type Mat = Vec<Row>;            // 長さ NDOC

fn mat_zero() -> Mat { vec![0u64; NDOC] }
fn mat_id()   -> Mat { (0..NDOC).map(|i| 1u64 << i).collect() }

fn mat_inv_f2(a: &Mat) -> Option<Mat> {
    let mut m = a.clone();
    let mut inv = mat_id();
    for col in 0..NDOC {
        let mut piv = None;
        for r in col..NDOC {
            if (m[r] >> col) & 1 == 1 { piv = Some(r); break; }
        }
        let p = piv?;
        if p != col { m.swap(col, p); inv.swap(col, p); }
        for r in 0..NDOC {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}

fn build_aat_f2(docs: &[Bitmap]) -> Mat {
    let mut m = mat_zero();
    for i in 0..NDOC {
        let mut row = 0u64;
        for j in 0..NDOC {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u64 << j;
            }
        }
        m[i] = row;
    }
    m
}

// A⁺_F2 = Aᵀ · (AAᵀ)⁻¹ ∈ {0,1}^{V × NDOC}, 各 v 行を u64 で持つ (NDOC ≤ 64)
type APlusF2 = Vec<u64>;        // 長さ V

fn build_pinv_f2(docs: &[Bitmap], inv_aat: &Mat) -> APlusF2 {
    let mut out: APlusF2 = vec![0u64; V];
    for i in 0..NDOC {
        let row_i = inv_aat[i];
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                out[v] ^= row_i;
                word &= word - 1;
            }
        }
    }
    out
}

fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> Vec<i64> {
    (0..NDOC).map(|i| and_pop(&docs[i], b) as i64).collect()
}

// ── E178: gap 分布測定 ────────────────────────────────────────
//
// 全 g について b̂ = A⁺_F2 · e_g を構成し、ℤ 上 q' = A · b̂ を完全保存。
// gap = q'[g] - max_{j≠g} q'[j] のヒストグラム / 個別行を出力。

#[derive(Clone)]
struct Row178 {
    g: usize,
    pop_bhat: u64,
    qg: i64,
    qmax_other: i64,
    argmax: usize,
    seg_start: usize,    // doc g の文字位置 (start)
    seg_end: usize,      // doc g の文字位置 (end exclusive, wrap 前)
    pop_doc: u32,        // popcount(doc[g])
    cap_bhat_doc: u32,   // popcount(b̂ ∩ doc[g])
    ham_prev: u32,       // doc[g] と doc[g-1] のハミング (mod NDOC)
    ham_next: u32,       // doc[g] と doc[g+1] のハミング (mod NDOC)
    qvec: Vec<i64>,
}

fn measure_gap(label: &str, n_chars: usize, docs: &[Bitmap], pinv_f2: &APlusF2) -> Vec<Row178> {
    let seg_w = n_chars / NDOC;
    let mut rows = Vec::with_capacity(NDOC);
    for g in 0..NDOC {
        // b̂_F2[v] = (pinv_f2[v] >> g) & 1
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv_f2[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let pop_bhat = pop_bm(&bhat) as u64;
        let qvec = score_a_dot_b(docs, &bhat);

        let qg = qvec[g];
        let mut qmax_other = i64::MIN;
        let mut argmax = 0usize;
        let mut argmax_val = i64::MIN;
        for j in 0..NDOC {
            if qvec[j] > argmax_val { argmax_val = qvec[j]; argmax = j; }
            if j != g && qvec[j] > qmax_other { qmax_other = qvec[j]; }
        }

        let seg_start = g * seg_w;
        let seg_end = if g == NDOC - 1 { n_chars } else { (g + 1) * seg_w };
        let prev = (g + NDOC - 1) % NDOC;
        let next = (g + 1) % NDOC;
        let ham_prev = xor_pop(&docs[g], &docs[prev]);
        let ham_next = xor_pop(&docs[g], &docs[next]);
        let pop_doc = pop_bm(&docs[g]);
        let cap_bhat_doc = and_pop(&bhat, &docs[g]);

        rows.push(Row178 {
            g, pop_bhat, qg, qmax_other, argmax,
            seg_start, seg_end, pop_doc, cap_bhat_doc,
            ham_prev, ham_next, qvec,
        });
    }

    // ── 出力 (1) 全 g 行 ──
    println!("\n─── E178 全 g 行 ({}, NDOC={}) ───", label, NDOC);
    println!("  g    qg          qmax_other  gap         argmax  pop(b̂)   pop(doc) b̂∩doc");
    for r in &rows {
        let gap = r.qg - r.qmax_other;
        println!("  {:3}  {:10}  {:10}  {:10}  {:5}   {:7}   {:6}    {:6}",
                 r.g, r.qg, r.qmax_other, gap, r.argmax,
                 r.pop_bhat, r.pop_doc, r.cap_bhat_doc);
    }

    // ── 出力 (2) フル q' ベクトル (デバッグ可能性のため) ──
    println!("\n─── E178 q' フルベクトル ({}, NDOC={}) ───", label, NDOC);
    for r in &rows {
        let mut s = String::new();
        for (j, v) in r.qvec.iter().enumerate() {
            if j > 0 { s.push(' '); }
            s.push_str(&v.to_string());
            if j == r.g { s.push('*'); }
        }
        println!("  g={:3}: [{}]", r.g, s);
    }

    // ── 出力 (3) gap ヒストグラム ──
    print_gap_histogram(label, &rows);

    // ── 出力 (4) gap > 0 セクション ──
    print_gap_positive(label, n_chars, docs, &rows);

    // ── 出力 (5) 集計 ──
    print_summary(label, &rows);

    rows
}

fn print_gap_histogram(label: &str, rows: &[Row178]) {
    let gaps: Vec<i64> = rows.iter().map(|r| r.qg - r.qmax_other).collect();
    let &gmin = gaps.iter().min().unwrap();
    let &gmax = gaps.iter().max().unwrap();

    // ビン幅: レンジが広い場合は 2^k で揃える
    let span = (gmax - gmin).max(1) as u64;
    let target_bins: u64 = 32;
    let mut bin_w: i64 = 1;
    while (span / bin_w as u64) > target_bins { bin_w *= 2; }
    // 最小値を bin_w の倍数に切り下げ
    let bin0 = (gmin.div_euclid(bin_w)) * bin_w;
    let n_bins = (((gmax - bin0) / bin_w) + 1) as usize;
    let mut hist = vec![0u64; n_bins];
    for &g in &gaps {
        let idx = ((g - bin0) / bin_w) as usize;
        hist[idx] += 1;
    }
    let &hmax = hist.iter().max().unwrap();

    println!("\n─── E178 gap ヒストグラム ({}, NDOC={}) ───", label, NDOC);
    println!("  gap 範囲 = [{}, {}], ビン幅 = {}, ビン数 = {}",
             gmin, gmax, bin_w, n_bins);
    let bar_w = 50u64;
    for (i, &h) in hist.iter().enumerate() {
        let lo = bin0 + (i as i64) * bin_w;
        let hi = lo + bin_w - 1;
        let bar = if hmax == 0 { 0 } else { (h * bar_w + hmax / 2) / hmax };
        let mark = if lo <= 0 && 0 <= hi { " <- 0 含む" } else { "" };
        let bar_str: String = (0..bar).map(|_| '#').collect();
        println!("  [{:6}, {:6}]: {:4} | {}{}", lo, hi, h, bar_str, mark);
    }

    // 最頻ビンの整数モード (gap < 0 / gap >= 0 ごと)
    let neg: Vec<i64> = gaps.iter().copied().filter(|&g| g < 0).collect();
    let pos: Vec<i64> = gaps.iter().copied().filter(|&g| g >= 0).collect();
    if !neg.is_empty() {
        let mode = mode_of(&neg);
        println!("  gap < 0 件数 = {}/{}, 最頻値 (整数) = {}",
                 neg.len(), gaps.len(), mode);
    } else {
        println!("  gap < 0 件数 = 0/{}", gaps.len());
    }
    if !pos.is_empty() {
        let mode = mode_of(&pos);
        println!("  gap >= 0 件数 = {}/{}, 最頻値 (整数) = {}",
                 pos.len(), gaps.len(), mode);
    } else {
        println!("  gap >= 0 件数 = 0/{}", gaps.len());
    }
}

fn mode_of(v: &[i64]) -> i64 {
    let mut sorted: Vec<i64> = v.to_vec();
    sorted.sort();
    let mut best_v = sorted[0];
    let mut best_c = 1usize;
    let mut cur_v = sorted[0];
    let mut cur_c = 1usize;
    for &x in &sorted[1..] {
        if x == cur_v { cur_c += 1; }
        else { cur_v = x; cur_c = 1; }
        if cur_c > best_c { best_c = cur_c; best_v = cur_v; }
    }
    best_v
}

fn print_gap_positive(label: &str, n_chars: usize, docs: &[Bitmap], rows: &[Row178]) {
    let pos: Vec<&Row178> = rows.iter().filter(|r| (r.qg - r.qmax_other) > 0).collect();
    let n = rows.len();
    println!("\n─── E178 gap > 0 セクション ({}, NDOC={}) ───", label, NDOC);
    println!("  gap > 0 (F2 解が ℤ でも勝つ) 件数 = {}/{} ({}%)",
             pos.len(), n, pos.len() * 100 / n);
    if pos.is_empty() {
        println!("  該当 g なし。");
        return;
    }
    println!("  g    gap   pop(b̂)  popcnt_g  start..end (chars)        ham(g,g-1) ham(g,g+1) min_ham_others");
    for r in &pos {
        // 全 j != g に対する Hamming の最小値 (隣接以外も含む)
        let mut min_ham_other = u32::MAX;
        for j in 0..NDOC {
            if j == r.g { continue; }
            let h = xor_pop(&docs[r.g], &docs[j]);
            if h < min_ham_other { min_ham_other = h; }
        }
        let gap = r.qg - r.qmax_other;
        // popcount(g) は b̂ の popcount (= "答えとして要求された bit 数")
        // popcnt_g (整数 e_g の popcount) は常に 1 なので情報なし。
        // → 代わりに pop_doc を表示することで構造特徴付け。
        let _ = n_chars;
        println!("  {:3}  {:4}  {:7}  {:8}  {:6}..{:6} ({:6}c)  {:7}    {:7}    {:7}",
                 r.g, gap, r.pop_bhat, r.pop_doc,
                 r.seg_start, r.seg_end, r.seg_end - r.seg_start,
                 r.ham_prev, r.ham_next, min_ham_other);
    }
}

fn print_summary(label: &str, rows: &[Row178]) {
    let gaps: Vec<i64> = rows.iter().map(|r| r.qg - r.qmax_other).collect();
    let n = gaps.len() as i128;
    let sum: i128 = gaps.iter().map(|&x| x as i128).sum();
    let mean = sum / n;
    let mut sorted = gaps.clone();
    sorted.sort();
    let med = sorted[sorted.len() / 2];
    let pop_mean: u64 = rows.iter().map(|r| r.pop_bhat).sum::<u64>() / NDOC as u64;
    let qg_mean: i128 = rows.iter().map(|r| r.qg as i128).sum::<i128>() / n;
    let qmax_mean: i128 = rows.iter().map(|r| r.qmax_other as i128).sum::<i128>() / n;
    println!("\n─── E178 集計 ({}, NDOC={}) ───", label, NDOC);
    println!("  gap 平均 = {}, 中央値 = {}, min = {}, max = {}",
             mean, med, sorted[0], sorted[sorted.len() - 1]);
    println!("  q'[g] 平均 = {}, max_other 平均 = {}", qg_mean, qmax_mean);
    println!("  b̂ popcount 平均 = {} bits ({} 万分率 of V={})",
             pop_mean, (pop_mean * 10000) / (V as u64), V);
}

// ── コーパス ──────────────────────────────────────────────────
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
fn load_mixture() -> String {
    let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s
}

// ── ランナー ──────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}) ══════",
             label, n, seg_w, NDOC);
    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(pop_bm).collect();
    println!("  docs popcount min/max/mean = {}/{}/{}",
             pop.iter().min().unwrap(),
             pop.iter().max().unwrap(),
             (pop.iter().map(|&x| x as u64).sum::<u64>()) / NDOC as u64);

    let aat = build_aat_f2(&docs);
    let inv = match mat_inv_f2(&aat) {
        Some(m) => m,
        None => {
            println!("  AAᵀ ∈ GF(2)^{{NxN}} 特異 → A⁺_F2 構成不可。スキップ。");
            return;
        }
    };
    println!("  AAᵀ ∈ GF(2)^{{NxN}} (N={}) 反転 OK → A⁺_F2 構成", NDOC);
    let pinv_f2 = build_pinv_f2(&docs, &inv);
    let _ = measure_gap(label, n, &docs, &pinv_f2);
}

fn main() {
    println!("=== E178-OUT-START ℤ gap 分布の測定 ===");
    println!("設定: N_GRAM={}, V={} bit, NDOC={}", N_GRAM, V, NDOC);
    println!("公理 A0 遵守: u64 / i64 / i128 / u8 / usize のみ。f32/f64 不使用。");

    let sel = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "all".to_string());
    println!("[corpus selector] BITRAG_CORPUS = {}", sel);
    if sel == "law"     || sel == "all" { run_corpus("法律",       &load_law());     }
    if sel == "rust"    || sel == "all" { run_corpus("GitHubRust", &load_rust());    }
    if sel == "mixture" || sel == "all" { run_corpus("Mixture",    &load_mixture()); }

    println!("\n=== E178-OUT-END ===");
}
