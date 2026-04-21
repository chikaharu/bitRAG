// E164-BNF-Perm: BNF 標準演算列の順序入替えで rustc 通過率が変わるかを測る
//
// 対象: T15 (THEORY_FORMALIZATION.md / THEORY_RUST_CODEGEN.md §8 #7)
//   標準規則 Q = mask_idf_τ((F∨T∨U) ∧ shift_1(B∨C)) ∨ fiction_α(E⊕H)
//   各因子 (mask_idf, shift, fiction, ⊕) の出現順序を permute して
//   rustc pass 率の差を測定する。
//
// データセット: artifacts/bitrag/dataset-rustc-ui/{pass,fail} 各 200 件 = 400 件
// パーツ抽出: 各 .rs 文字列を 4-gram 化し、16-bit ハッシュ後、ハッシュを 7 で割って
//             {F,T,U,B,C,E,H} の 7 パーツ bitmap に決定的に分配する。
// 評価指標 : 各順列 Q_perm に対して file_score = popcount(Q_perm(file)) を計算。
//             score 上位 200 件を「pass と予測」とし、(actual pass ∩ 上位200) / 200
//             を pass 率とする (top-200 precision; chance level = 50%)。
//
// 出力 : 順列別 pass 率テーブル。標準規則 P0 が全 permutation 中で
//         (狭義/広義) 最大かを判定して T15 の評価を更新するための材料を提供する。
//
// 依存 : 標準ライブラリのみ (実験パターンに合わせて self-contained)。

use std::fs;

const N: usize = 4;          // n-gram 長
const WORDS: usize = 1024;   // 1024 * 64 = 65536 bit (= 16-bit ハッシュ全域)
const PARTS: usize = 7;      // F, T, U, B, C, E, H
const PASS_DIR: &str = "../dataset-rustc-ui/pass";
const FAIL_DIR: &str = "../dataset-rustc-ui/fail";

type Bitmap = [u64; WORDS];

#[inline]
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

#[inline]
fn set_bit(b: &mut Bitmap, h: u16) {
    b[(h >> 6) as usize] |= 1u64 << (h & 63);
}

#[inline]
fn pop_bm(b: &Bitmap) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}

#[inline]
fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS {
        r[i] = a[i] & b[i];
    }
    r
}

#[inline]
fn bor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS {
        r[i] = a[i] | b[i];
    }
    r
}

#[inline]
fn bxor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS {
        r[i] = a[i] ^ b[i];
    }
    r
}

/// shift_1: 全 bitmap を 1 bit 左シフト (語彙インデックス +1 方向)
fn shift_left_1(a: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    let mut carry: u64 = 0;
    for i in 0..WORDS {
        let w = a[i];
        r[i] = (w << 1) | carry;
        carry = w >> 63;
    }
    r
}

/// mask_idf_τ: idf_q[g] >= tau の bit のみ残す
fn mask_idf(a: &Bitmap, idf_q: &[u32; 65536], tau: u32) -> Bitmap {
    let mut r = [0u64; WORDS];
    for w in 0..WORDS {
        let base = (w as u32) << 6;
        let mut bits = a[w];
        let mut kept = 0u64;
        while bits != 0 {
            let pos = bits.trailing_zeros();
            let g = (base + pos) as usize;
            if idf_q[g] >= tau {
                kept |= 1u64 << pos;
            }
            bits &= bits - 1;
        }
        r[w] = kept;
    }
    r
}

/// fiction_α(X): 決定的に「想像 bit」を α 個 / 64 程度注入する。
/// X と (X << α) の OR で実装 (シフト畳み込みによる近傍 bit の浮き上がり)。
/// α=2 を既定値とする (THEORY §3 で fiction_α は「低エネルギーの bit 補完」と
/// されており、シフト補完で代用するのは記号的に妥当)。
fn fiction(a: &Bitmap, alpha: usize) -> Bitmap {
    let mut shifted = *a;
    for _ in 0..alpha {
        shifted = shift_left_1(&shifted);
    }
    bor(a, &shifted)
}

/// 1 ファイル → 7 パーツ bitmap
/// 各 4-gram を nhm_u16 でハッシュし、(hash mod PARTS) で {F,T,U,B,C,E,H} に
/// 決定的に分配する。すべての permutation に対し同一抽出を使うため、
/// 順序差はパーツ内容ではなく演算列のみが原因となる。
fn build_parts(chars: &[char]) -> [Bitmap; PARTS] {
    let mut parts = [[0u64; WORDS]; PARTS];
    if chars.len() < N {
        return parts;
    }
    for i in 0..=chars.len() - N {
        let h = nhm_u16(&chars[i..i + N]);
        let p = (h as usize) % PARTS;
        set_bit(&mut parts[p], h);
    }
    parts
}

// ── 演算列 (F=0, T=1, U=2, B=3, C=4, E=5, H=6) ──────────────

fn or3(p: &[Bitmap; PARTS], a: usize, b: usize, c: usize) -> Bitmap {
    bor(&bor(&p[a], &p[b]), &p[c])
}
fn or2(p: &[Bitmap; PARTS], a: usize, b: usize) -> Bitmap {
    bor(&p[a], &p[b])
}
fn xor2(p: &[Bitmap; PARTS], a: usize, b: usize) -> Bitmap {
    bxor(&p[a], &p[b])
}

const F: usize = 0;
const T: usize = 1;
const U: usize = 2;
const B: usize = 3;
const C: usize = 4;
const E: usize = 5;
const H: usize = 6;

/// 10 通りの順列を Q として返す
fn build_perm(idx: usize, p: &[Bitmap; PARTS], idf_q: &[u32; 65536], tau: u32, alpha: usize) -> Bitmap {
    let ftu = or3(p, F, T, U);
    let bc  = or2(p, B, C);
    let eh  = xor2(p, E, H);
    match idx {
        // P0: 標準
        // mask_idf((F∨T∨U) ∧ shift_1(B∨C)) ∨ fiction(E⊕H)
        0 => bor(
            &mask_idf(&band(&ftu, &shift_left_1(&bc)), idf_q, tau),
            &fiction(&eh, alpha),
        ),
        // P1: shift を外す (mask_idf((F∨T∨U) ∧ (B∨C)) ∨ fiction(E⊕H))
        1 => bor(
            &mask_idf(&band(&ftu, &bc), idf_q, tau),
            &fiction(&eh, alpha),
        ),
        // P2: fiction を外す (mask_idf((F∨T∨U) ∧ shift_1(B∨C)) ∨ (E⊕H))
        2 => bor(
            &mask_idf(&band(&ftu, &shift_left_1(&bc)), idf_q, tau),
            &eh,
        ),
        // P3: mask_idf を外す ((F∨T∨U) ∧ shift_1(B∨C)) ∨ fiction(E⊕H)
        3 => bor(
            &band(&ftu, &shift_left_1(&bc)),
            &fiction(&eh, alpha),
        ),
        // P4: mask_idf を左部のみ (mask_idf(F∨T∨U) ∧ shift_1(B∨C)) ∨ fiction(E⊕H)
        4 => bor(
            &band(&mask_idf(&ftu, idf_q, tau), &shift_left_1(&bc)),
            &fiction(&eh, alpha),
        ),
        // P5: shift を mask_idf の外側に (shift_1(mask_idf((F∨T∨U) ∧ (B∨C))) ∨ fiction(E⊕H))
        5 => bor(
            &shift_left_1(&mask_idf(&band(&ftu, &bc), idf_q, tau)),
            &fiction(&eh, alpha),
        ),
        // P6: 外側 ⊕ + 内側 ∨ (mask_idf((F∨T∨U) ∧ shift_1(B∨C)) ⊕ fiction(E∨H))
        6 => bxor(
            &mask_idf(&band(&ftu, &shift_left_1(&bc)), idf_q, tau),
            &fiction(&or2(p, E, H), alpha),
        ),
        // P7: mask_idf を全体に (mask_idf(((F∨T∨U) ∧ shift_1(B∨C)) ∨ fiction(E⊕H)))
        7 => mask_idf(
            &bor(&band(&ftu, &shift_left_1(&bc)), &fiction(&eh, alpha)),
            idf_q,
            tau,
        ),
        // P8: 主 ∧ と ∨ を入替 ((mask_idf(F∨T∨U) ∨ fiction(E⊕H)) ∧ shift_1(B∨C))
        8 => band(
            &bor(&mask_idf(&ftu, idf_q, tau), &fiction(&eh, alpha)),
            &shift_left_1(&bc),
        ),
        // P9: shift を fiction 側に切替 (mask_idf((F∨T∨U) ∧ (B∨C)) ∨ fiction(shift_1(E⊕H)))
        9 => bor(
            &mask_idf(&band(&ftu, &bc), idf_q, tau),
            &fiction(&shift_left_1(&eh), alpha),
        ),
        _ => panic!("unknown perm index {}", idx),
    }
}

const PERM_LABELS: [&str; 10] = [
    "P0 mask((F∨T∨U)∧sh1(B∨C)) ∨ fic(E⊕H)  [標準]",
    "P1 mask((F∨T∨U)∧(B∨C)) ∨ fic(E⊕H)       [-shift]",
    "P2 mask((F∨T∨U)∧sh1(B∨C)) ∨ (E⊕H)        [-fiction]",
    "P3 ((F∨T∨U)∧sh1(B∨C)) ∨ fic(E⊕H)         [-mask]",
    "P4 mask(F∨T∨U)∧sh1(B∨C) ∨ fic(E⊕H)        [mask only L]",
    "P5 sh1(mask((F∨T∨U)∧(B∨C))) ∨ fic(E⊕H)    [shift outside mask]",
    "P6 mask((F∨T∨U)∧sh1(B∨C)) ⊕ fic(E∨H)     [outer ⊕]",
    "P7 mask(全式)                              [outer mask]",
    "P8 (mask(F∨T∨U) ∨ fic(E⊕H)) ∧ sh1(B∨C)   [swap ∧/∨]",
    "P9 mask((F∨T∨U)∧(B∨C)) ∨ fic(sh1(E⊕H))   [shift on RHS]",
];

fn read_dir_files(dir: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|_| panic!("read_dir {}", dir))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            if let Ok(t) = fs::read_to_string(&p) {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                out.push((name, t));
            }
        }
    }
    out
}

fn main() {
    println!("=== E164-BNF-Perm-OUT-START BNF 標準演算列の順序入替え (T15) ===\n");

    // ── データセット読込 ──
    let pass = read_dir_files(PASS_DIR);
    let fail = read_dir_files(FAIL_DIR);
    println!("─── 入力 ───");
    println!("  pass : {} files ({})", pass.len(), PASS_DIR);
    println!("  fail : {} files ({})", fail.len(), FAIL_DIR);
    let n_pass = pass.len();
    let n_fail = fail.len();
    let n_total = n_pass + n_fail;
    assert!(n_pass > 0 && n_fail > 0, "empty dataset");

    // labels: true = pass
    let mut files: Vec<(String, bool, Vec<char>)> = Vec::with_capacity(n_total);
    for (n, t) in pass {
        files.push((n, true, t.chars().collect()));
    }
    for (n, t) in fail {
        files.push((n, false, t.chars().collect()));
    }

    // ── パーツ抽出 ──
    let parts_per_file: Vec<[Bitmap; PARTS]> =
        files.iter().map(|(_, _, c)| build_parts(c)).collect();

    // ── IDF 量子化テーブル ──
    // df[g] = #files where gram g appears (in any part)
    // idf_q[g] = round( log2(N / max(1, df[g])) * 16 )  整数化
    let mut df = vec![0u32; 65536];
    for parts in &parts_per_file {
        // 各 gram について file 内で 1 度でも出ていればカウント
        let mut union = [0u64; WORDS];
        for p in parts {
            for w in 0..WORDS {
                union[w] |= p[w];
            }
        }
        for w in 0..WORDS {
            let mut bits = union[w];
            let base = (w as u32) << 6;
            while bits != 0 {
                let pos = bits.trailing_zeros();
                df[(base + pos) as usize] += 1;
                bits &= bits - 1;
            }
        }
    }
    let mut idf_q = [0u32; 65536];
    let nn = n_total as u64;
    for g in 0..65536 {
        let d = df[g].max(1) as u64;
        // log2(N/d) を 1024 倍して整数化
        let ratio = (nn as f64) / (d as f64);
        let v = ratio.log2().max(0.0) * 1024.0;
        idf_q[g] = v as u32;
    }
    // tau: 出現 gram の下位 25% を切り落とす (= 25th percentile)。
    // 高すぎると mask 後のスコアが大半 0 に潰れて tie-break バイアスが出る。
    let mut sorted: Vec<u32> = idf_q.iter().filter(|&&v| v > 0).copied().collect();
    sorted.sort_unstable();
    let q25_idx = sorted.len() / 4;
    let tau = if sorted.is_empty() { 0 } else { sorted[q25_idx] };
    let alpha = 2usize;
    let median = if sorted.is_empty() { 0 } else { sorted[sorted.len() / 2] };
    println!("  N(total)={} median(idf_q)={} tau(q25)={} alpha={}\n", n_total, median, tau, alpha);

    // tie-break 用の確定的キー (ファイル名ハッシュ): pass/fail ディレクトリ順序の漏洩を防ぐ
    let tie_keys: Vec<u32> = files
        .iter()
        .map(|(name, _, _)| {
            let mut h: u64 = 0xcbf29ce484222325;
            for c in name.chars() {
                h ^= c as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            (h ^ (h >> 32)) as u32
        })
        .collect();

    // ── 各順列で score 計算 → top-K precision ──
    println!("─── 各順列の評価 (上位 {} 件中の actual pass 数) ───", n_pass);
    println!("  K = {}  (chance level pass率 = 50.0%)", n_pass);
    println!();
    println!("  {:<48} | top{}-pass | rate    | mean(pass) mean(fail) Δ", "permutation", n_pass);
    println!("  {}", "-".repeat(110));

    let mut summary: Vec<(usize, u32, f64, f64, f64)> = Vec::new(); // (idx, hits, rate, mean_pass, mean_fail)
    for idx in 0..PERM_LABELS.len() {
        let scores: Vec<u32> = parts_per_file
            .iter()
            .map(|parts| pop_bm(&build_perm(idx, parts, &idf_q, tau, alpha)))
            .collect();
        // top-K = n_pass 件選択
        let mut ranked: Vec<(usize, u32)> = scores.iter().copied().enumerate().collect();
        // 同点はファイル名ハッシュ順 (pass/fail ディレクトリ順序の漏洩を防ぐ)
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then(tie_keys[a.0].cmp(&tie_keys[b.0])));
        let top = &ranked[..n_pass];
        let hits: u32 = top.iter().filter(|(i, _)| files[*i].1).count() as u32;
        let rate = (hits as f64) / (n_pass as f64) * 100.0;
        let (mut sum_p, mut sum_f) = (0u64, 0u64);
        for (i, s) in scores.iter().enumerate() {
            if files[i].1 { sum_p += *s as u64; } else { sum_f += *s as u64; }
        }
        let mean_p = sum_p as f64 / n_pass as f64;
        let mean_f = sum_f as f64 / n_fail as f64;
        let delta = mean_p - mean_f;
        println!(
            "  {:<48} | {:>3}/{:<3}   | {:>5.1}% | {:>9.1} {:>9.1} {:>+8.2}",
            PERM_LABELS[idx], hits, n_pass, rate, mean_p, mean_f, delta
        );
        summary.push((idx, hits, rate, mean_p, mean_f));
    }

    // ── サマリ判定 ──
    println!();
    println!("─── 判定 ───");
    let p0 = &summary[0];
    let max_other = summary[1..].iter().map(|s| s.2).fold(f64::MIN, f64::max);
    let argmax = summary
        .iter()
        .max_by(|a, b| a.2.partial_cmp(&b.2).unwrap())
        .unwrap();
    println!("  P0 (標準) pass率   : {:.1}%", p0.2);
    println!("  他順列の最大 pass率 : {:.1}%  (idx={})",
             max_other,
             summary[1..].iter().max_by(|a,b| a.2.partial_cmp(&b.2).unwrap()).unwrap().0);
    println!("  全順列での最大 pass率 : {:.1}% (idx={})", argmax.2, argmax.0);
    let verdict = if argmax.0 == 0 && p0.2 > max_other + 1e-9 {
        "T15 (局所最適性) 強支持: 標準 P0 が単独最大"
    } else if p0.2 + 1e-9 >= max_other {
        "T15 (局所最適性) 弱支持: 標準 P0 が同率含む最大"
    } else {
        "T15 反例候補: 標準 P0 を上回る順列が存在"
    };
    println!("  → {}", verdict);

    println!("\n=== E164-BNF-Perm-OUT-END ===");
}
