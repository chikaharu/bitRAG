// E203: セグメント循環シフトで「勝つ g」が内容に追従するか位置に追従するか
//
// 背景:
//   E182 で Rust NDOC=16 では gap>0 が g=8 (g=0 ではない) であることが
//   観測された。この『勝つ g=8』が
//     (A) 内容由来 (=g=8 のセグメントの中身が他より独立性高)
//     (B) 位置由来 (=build_docs / pinv 計算の位置 8 だけ何か特権がある)
//   のどちらか不明。
//
// 方法:
//   1) コーパス chars を ndoc * seg_w の倍数長に切り詰め、ndoc 個の
//      等長セグメントに分割。
//   2) rotate k ∈ {0, 4, 8, 12} で seg を循環シフトし
//      (new_seg[i] = old_seg[(i+k) mod ndoc])、それを連結した text を作る。
//   3) 各 rotate 版で E182 と同じ F2 pinv → b̂ → q' = A·b̂ を計算し、
//      gap>0 の g (= new index) を列挙し、元セグメント ID に
//      mapping (orig = (g + k) mod ndoc) し直して比較する。
//   4) rotate しても同じ orig が勝つ → 内容由来 (A)。
//      rotate しても同じ new index (=position number) が勝つ → 位置由来 (B)。
//
// 対象: Rust NDOC=16, Mixture NDOC=32。
// 出力: results/rotate_segment_content.txt (ASCII)
// 公理 A0: f32/f64 不使用。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;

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
fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & b[w]).count_ones();
    }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM {
        return b;
    }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
    }
    b
}

// ── F2 線形代数 ─────────────────────────────────────────────
type Row = u64;
type Mat = Vec<Row>;

fn mat_id(ndoc: usize) -> Mat {
    (0..ndoc).map(|i| 1u64 << i).collect()
}
fn mat_inv_f2(a: &Mat, ndoc: usize) -> Option<Mat> {
    let mut m = a.clone();
    let mut inv = mat_id(ndoc);
    for col in 0..ndoc {
        let mut piv = None;
        for r in col..ndoc {
            if (m[r] >> col) & 1 == 1 {
                piv = Some(r);
                break;
            }
        }
        let p = piv?;
        if p != col {
            m.swap(col, p);
            inv.swap(col, p);
        }
        for r in 0..ndoc {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}
fn build_aat_f2(docs: &[Bitmap], ndoc: usize) -> Mat {
    let mut m: Mat = vec![0u64; ndoc];
    for i in 0..ndoc {
        let mut row = 0u64;
        for j in 0..ndoc {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u64 << j;
            }
        }
        m[i] = row;
    }
    m
}
fn build_pinv_f2(docs: &[Bitmap], inv_aat: &Mat, ndoc: usize) -> Vec<u64> {
    let mut out = vec![0u64; V];
    for i in 0..ndoc {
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

// rotate by k: new_seg[i] = old_seg[(i+k) mod ndoc]
// 入力 chars を ndoc * seg_w に切り詰めて等長分割してから回す。
fn rotate_chars(chars: &[char], ndoc: usize, k: usize) -> (Vec<char>, usize) {
    let seg_w = chars.len() / ndoc;
    let total = ndoc * seg_w;
    let trimmed = &chars[..total];
    let mut out: Vec<char> = Vec::with_capacity(total);
    for i in 0..ndoc {
        let orig = (i + k) % ndoc;
        out.extend_from_slice(&trimmed[orig * seg_w..(orig + 1) * seg_w]);
    }
    (out, seg_w)
}

#[derive(Clone, Debug)]
struct GRow {
    g: usize,         // new index in rotated corpus
    orig: usize,      // 元セグメント ID
    gap: i64,
    qg: i64,
    qmax_other: i64,
}

fn analyze_one(label: &str, ndoc: usize, base_chars: &[char], k: usize, out: &mut String) -> Vec<GRow> {
    let (chars, seg_w) = rotate_chars(base_chars, ndoc, k);
    let n = chars.len();

    // 等長 docs
    let docs: Vec<Bitmap> = (0..ndoc)
        .map(|i| build_bitmap(&chars[i * seg_w..(i + 1) * seg_w]))
        .collect();

    let aat = build_aat_f2(&docs, ndoc);
    let inv = match mat_inv_f2(&aat, ndoc) {
        Some(m) => m,
        None => {
            out.push_str(&format!(
                "  [{} NDOC={} k={}] AAᵀ_F2 特異 → スキップ\n",
                label, ndoc, k
            ));
            return vec![];
        }
    };
    let pinv = build_pinv_f2(&docs, &inv, ndoc);

    let mut rows = Vec::with_capacity(ndoc);
    for g in 0..ndoc {
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let qvec: Vec<i64> = (0..ndoc).map(|i| and_pop(&docs[i], &bhat) as i64).collect();
        let qg = qvec[g];
        let mut qmax_other = i64::MIN;
        for j in 0..ndoc {
            if j != g && qvec[j] > qmax_other {
                qmax_other = qvec[j];
            }
        }
        rows.push(GRow {
            g,
            orig: (g + k) % ndoc,
            gap: qg - qmax_other,
            qg,
            qmax_other,
        });
    }

    out.push_str(&format!(
        "\n── {} NDOC={} rotate k={}  (n={}, seg_w={}) ──\n",
        label, ndoc, k, n, seg_w
    ));
    out.push_str("  g    orig  gap     q_g    q_other_max\n");
    let mut winners: Vec<GRow> = rows.iter().filter(|r| r.gap > 0).cloned().collect();
    winners.sort_by(|a, b| b.gap.cmp(&a.gap));
    for r in &winners {
        out.push_str(&format!(
            "  {:3}  {:3}   {:6}  {:5}  {:5}    <- gap>0\n",
            r.g, r.orig, r.gap, r.qg, r.qmax_other
        ));
    }
    if winners.is_empty() {
        out.push_str("  (gap>0 g なし)\n");
    }

    winners
}

fn run_case(label: &str, ndoc: usize, text: &str, out: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    out.push_str(&format!(
        "\n══════ {} NDOC={} (chars={}) ══════\n",
        label,
        ndoc,
        chars.len()
    ));

    let ks: [usize; 11] = [0, 1, 2, 3, 4, 5, 7, 8, 11, 12, 15];
    let mut all: Vec<(usize, Vec<GRow>)> = Vec::new();
    for &k in &ks {
        let w = analyze_one(label, ndoc, &chars, k, out);
        all.push((k, w));
    }

    // ── 横断: 「勝者の orig 集合」が rotate 不変か, それとも g 番号が
    //   常に同じ (位置由来) か, を判定 ──
    out.push_str(&format!("\n[{} NDOC={} 横断比較]\n", label, ndoc));
    out.push_str("  k    winners(g→orig, gap)\n");
    for (k, w) in &all {
        let s: Vec<String> = w
            .iter()
            .map(|r| format!("{}→{}({:+})", r.g, r.orig, r.gap))
            .collect();
        out.push_str(&format!("  {:3}  {}\n", k, if s.is_empty() { "—".into() } else { s.join(", ") }));
    }

    // 集合比較
    use std::collections::BTreeSet;
    let orig_sets: Vec<BTreeSet<usize>> = all
        .iter()
        .map(|(_, w)| w.iter().map(|r| r.orig).collect())
        .collect();
    let g_sets: Vec<BTreeSet<usize>> = all
        .iter()
        .map(|(_, w)| w.iter().map(|r| r.g).collect())
        .collect();

    let orig_invariant = orig_sets.windows(2).all(|p| p[0] == p[1]);
    let g_invariant = g_sets.windows(2).all(|p| p[0] == p[1]);

    out.push_str(&format!(
        "\n  orig 集合 = {:?}\n  g    集合 = {:?}\n",
        orig_sets, g_sets
    ));
    out.push_str(&format!(
        "  orig 集合は rotate 不変か? {}\n  g    集合は rotate 不変か? {}\n",
        if orig_invariant { "YES" } else { "no" },
        if g_invariant { "YES" } else { "no" },
    ));

    let verdict = match (orig_invariant, g_invariant) {
        (true, false) => "→ 勝者は『元セグメント ID』に追従 (= 内容由来)。位置 g 番号は rotate ごとに変わる。",
        (false, true) => "→ 勝者の g 番号が rotate に依らず固定 (= 位置由来 / build_docs の位置バイアス)。",
        (true, true) => "→ 全ての rotate で同一の {g, orig} (winners 件数 1 かつ rotate=0 等のみ?)。要追加分析。",
        (false, false) => "→ どちらの集合も rotate で変動。内容/位置どちらにも完全には追従していない。",
    };
    out.push_str(&format!("  {}\n", verdict));
}

// ── コーパス (E182 と同一) ────────────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t);
        s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) {
                    s.push_str(&t);
                    s.push('\n');
                }
            }
        }
    }
    s
}
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}

fn main() {
    let mut out = String::new();
    out.push_str("=== E203-OUT-START セグメント循環シフトでの『勝つ g』追跡 ===\n");
    out.push_str(&format!(
        "設定: N_GRAM={}, V={} bit, rotate k ∈ {{0,1,2,3,4,5,7,8,11,12,15}} (非整数倍含む), 公理 A0 遵守\n",
        N_GRAM, V
    ));
    out.push_str(
        "判定基準: rotate しても 元セグメント ID (orig) 集合が不変なら『内容由来』。\n            g 番号集合が rotate 不変なら『位置由来 (build_docs バイアス)』。\n",
    );

    let rust_text = load_rust();
    run_case("GitHubRust", 16, &rust_text, &mut out);
    let mix_text = load_mixture();
    run_case("Mixture", 32, &mix_text, &mut out);

    out.push_str("\n=== E203-OUT-END ===\n");

    fs::create_dir_all("results").ok();
    fs::write("results/rotate_segment_content.txt", &out).expect("write results");
    print!("{}", out);
}
