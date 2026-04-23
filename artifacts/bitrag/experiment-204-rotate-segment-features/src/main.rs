// E204: 勝者セグメントの内容特徴 (pop_doc / unique_bits / ham_max / pop_bhat)
//        が rotate 不変か検証
//
// 背景:
//   E203 で『勝者は内容由来 (orig 集合 rotate 不変)』が示されたが、
//   検証は gap 値と orig ID の一致のみ。
//   E182 で gap>0 を支配する候補とされた pop(doc[g])/unique_bits/
//   ham_max/pop_bhat などの数値も rotate 完全不変であるべきという仮説を
//   ここで確認する。
//
// 方法:
//   1) Rust NDOC=16, Mixture NDOC=32 のコーパス chars を ndoc * seg_w
//      に切り詰め、ndoc 個の等長セグメントに分割。
//   2) E203 と同じ rotate (new_seg[i] = old_seg[(i+k) mod ndoc]) を
//      k ∈ {0,4,8,12} で適用。
//   3) 各 rotate 版で各 g (new index) に対し
//        pop_doc      = popcount(doc[g])
//        unique_bits  = popcount(doc[g] AND NOT union_{j!=g} doc[j])
//        ham_max      = max_{j!=g} popcount(doc[g] XOR doc[j])
//        pop_bhat     = popcount(b̂_F2(g))   (= F2 pinv の g 列)
//      を計算し、orig = (g + k) mod ndoc にマップして表に出す。
//   4) orig=8 (Rust) や orig=0,15 (Mix) の各特徴値が rotate 全 4 値で
//      完全一致するかを表で確認。一致しないものがあれば原因を文章化。
//
// 出力: results/rotate_segment_features.txt (ASCII)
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
fn pop_bm(b: &Bitmap) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}
#[inline]
fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] & b[w]).count_ones();
    }
    s
}
#[inline]
fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS {
        s += (a[w] ^ b[w]).count_ones();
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

// ── F2 線形代数 (E203/E182 と同一) ─────────────────────────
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

// E203 と同じ rotate: new_seg[i] = old_seg[(i+k) mod ndoc]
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
struct GFeat {
    g: usize,
    orig: usize,
    pop_doc: u32,
    unique_bits: u32,
    ham_max: u32,
    pop_bhat: u32,
    gap: i64,
}

fn analyze_rotate(label: &str, ndoc: usize, base: &[char], k: usize, out: &mut String) -> Vec<GFeat> {
    let (chars, seg_w) = rotate_chars(base, ndoc, k);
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

    // union_others[g] = OR_{j != g} docs[j]
    let mut union_others: Vec<Bitmap> = vec![[0u64; WORDS]; ndoc];
    for g in 0..ndoc {
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            for w in 0..WORDS {
                union_others[g][w] |= docs[j][w];
            }
        }
    }

    let mut rows = Vec::with_capacity(ndoc);
    for g in 0..ndoc {
        // b̂ = (pinv[v] >> g) & 1 (V ビット)
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let pop_bhat = pop_bm(&bhat);
        // gap も参考表示
        let qvec: Vec<i64> = (0..ndoc).map(|i| and_pop(&docs[i], &bhat) as i64).collect();
        let qg = qvec[g];
        let mut qmax_other = i64::MIN;
        for j in 0..ndoc {
            if j != g && qvec[j] > qmax_other {
                qmax_other = qvec[j];
            }
        }
        let gap = qg - qmax_other;

        let pop_doc = pop_bm(&docs[g]);

        // unique_bits = popcount(docs[g] AND NOT union_others[g])
        let mut uniq = 0u32;
        for w in 0..WORDS {
            uniq += (docs[g][w] & !union_others[g][w]).count_ones();
        }

        // ham_max = max_{j != g} popcount(docs[g] XOR docs[j])
        let mut hmax = 0u32;
        for j in 0..ndoc {
            if j == g {
                continue;
            }
            let h = xor_pop(&docs[g], &docs[j]);
            if h > hmax {
                hmax = h;
            }
        }

        rows.push(GFeat {
            g,
            orig: (g + k) % ndoc,
            pop_doc,
            unique_bits: uniq,
            ham_max: hmax,
            pop_bhat,
            gap,
        });
    }

    out.push_str(&format!(
        "\n── {} NDOC={} rotate k={} (seg_w={}) ──\n",
        label, ndoc, k, seg_w
    ));
    out.push_str("  g    orig  pop_doc  unique  ham_max  pop_b̂   gap\n");
    for r in &rows {
        out.push_str(&format!(
            "  {:3}  {:3}   {:6}   {:6}  {:6}   {:6}  {:6}\n",
            r.g, r.orig, r.pop_doc, r.unique_bits, r.ham_max, r.pop_bhat, r.gap
        ));
    }
    rows
}

fn run_case(label: &str, ndoc: usize, text: &str, focus_origs: &[usize], out: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    out.push_str(&format!(
        "\n══════ {} NDOC={} (chars={}) ══════\n",
        label, ndoc, chars.len()
    ));

    let ks = [0usize, 4, 8, 12];
    let mut all: Vec<(usize, Vec<GFeat>)> = Vec::new();
    for &k in &ks {
        let r = analyze_rotate(label, ndoc, &chars, k, out);
        all.push((k, r));
    }

    // ── orig 軸でピボット: 各 orig について rotate ごとの特徴値を並べる ──
    out.push_str(&format!(
        "\n[{} NDOC={}  orig 軸ピボット (各 orig が rotate で同じ値かを縦比較)]\n",
        label, ndoc
    ));
    out.push_str(
        "  orig  k    g    pop_doc  unique  ham_max  pop_b̂   gap\n",
    );
    for orig in 0..ndoc {
        for (k, rows) in &all {
            if let Some(r) = rows.iter().find(|r| r.orig == orig) {
                out.push_str(&format!(
                    "  {:3}   {:3}  {:3}  {:6}   {:6}  {:6}   {:6}  {:6}\n",
                    orig, k, r.g, r.pop_doc, r.unique_bits, r.ham_max, r.pop_bhat, r.gap
                ));
            }
        }
        out.push('\n');
    }

    // ── 各 orig について rotate 不変性チェック (全特徴) ──
    out.push_str(&format!(
        "[{} NDOC={}  特徴別 rotate 不変性まとめ]\n",
        label, ndoc
    ));
    out.push_str("  orig  pop_doc  unique  ham_max  pop_b̂   gap\n");
    let mut feat_invariant_global = [true; 5]; // pop_doc, unique, ham_max, pop_bhat, gap
    let _names = ["pop_doc", "unique_bits", "ham_max", "pop_bhat", "gap"];
    for orig in 0..ndoc {
        let mut vals: Vec<[i64; 5]> = Vec::new();
        for (_, rows) in &all {
            if let Some(r) = rows.iter().find(|r| r.orig == orig) {
                vals.push([
                    r.pop_doc as i64,
                    r.unique_bits as i64,
                    r.ham_max as i64,
                    r.pop_bhat as i64,
                    r.gap,
                ]);
            }
        }
        if vals.is_empty() {
            continue;
        }
        let mut inv = [true; 5];
        for i in 1..vals.len() {
            for f in 0..5 {
                if vals[i][f] != vals[0][f] {
                    inv[f] = false;
                }
            }
        }
        for f in 0..5 {
            if !inv[f] {
                feat_invariant_global[f] = false;
            }
        }
        out.push_str(&format!(
            "  {:3}   {:7}  {:6}  {:7}  {:6}  {:6}\n",
            orig,
            if inv[0] { "YES" } else { "no" },
            if inv[1] { "YES" } else { "no" },
            if inv[2] { "YES" } else { "no" },
            if inv[3] { "YES" } else { "no" },
            if inv[4] { "YES" } else { "no" },
        ));
    }
    out.push_str(&format!(
        "  ALL?  {:7}  {:6}  {:7}  {:6}  {:6}\n",
        if feat_invariant_global[0] { "YES" } else { "no" },
        if feat_invariant_global[1] { "YES" } else { "no" },
        if feat_invariant_global[2] { "YES" } else { "no" },
        if feat_invariant_global[3] { "YES" } else { "no" },
        if feat_invariant_global[4] { "YES" } else { "no" },
    ));

    // ── 注目セグメント (E182/E203 で勝者だった orig) のフォーカス出力 ──
    out.push_str(&format!(
        "\n[{} NDOC={}  注目 orig {:?} のフォーカス比較]\n",
        label, ndoc, focus_origs
    ));
    for &orig in focus_origs {
        out.push_str(&format!("  ── orig = {} ──\n", orig));
        out.push_str("    k    g    pop_doc  unique  ham_max  pop_b̂   gap\n");
        for (k, rows) in &all {
            if let Some(r) = rows.iter().find(|r| r.orig == orig) {
                out.push_str(&format!(
                    "    {:3}  {:3}  {:6}   {:6}  {:6}   {:6}  {:6}\n",
                    k, r.g, r.pop_doc, r.unique_bits, r.ham_max, r.pop_bhat, r.gap
                ));
            }
        }
    }

    // ── 結論コメント ──
    let pop_inv = feat_invariant_global[0];
    let uni_inv = feat_invariant_global[1];
    let ham_inv = feat_invariant_global[2];
    let bhat_inv = feat_invariant_global[3];
    let gap_inv = feat_invariant_global[4];
    out.push_str(&format!(
        "\n[{} NDOC={}  考察]\n",
        label, ndoc
    ));
    if pop_inv && uni_inv && bhat_inv {
        out.push_str(
            "  pop_doc / unique_bits / pop_b̂ は rotate 完全不変。\n  → これらは『セグメント内容そのもの』で決まる量で、\n    docs の並び順に依らない (= 内容由来仮説を支持)。\n",
        );
    } else {
        out.push_str(
            "  pop_doc / unique_bits / pop_b̂ のいずれかが rotate で揺れた。\n  → 内容のみでは決まらず、行列順序にも依存している。詳細表参照。\n",
        );
    }
    if ham_inv {
        out.push_str(
            "  ham_max も rotate 不変。これは隣接 doc に依存しない量 (max は集合操作)\n  なので連結シフトに対して不変であることと整合的。\n",
        );
    } else {
        out.push_str(
            "  ham_max は rotate 不変ではなかった。理由は\n   ・seg_w 切り捨てによる末尾欠落で各 rotate の docs 集合がわずかに違う\n   ・あるいは N-gram の境界 (seg をまたぐ 4-gram) を含めていない実装で、\n     セグメント内容が完全に閉じている本実装でも極小差が出る、\n  などが考えられる。\n",
        );
    }
    if gap_inv {
        out.push_str("  gap も rotate 不変 (= E203 の主結論を数値レベルで再確認)。\n");
    } else {
        out.push_str("  gap は rotate でわずかに変動。E203 の orig 集合一致と矛盾しないが\n   個別数値は AAᵀ_F2 反転経路の差で揺れる可能性あり。\n");
    }
}

// ── コーパス (E182/E203 と同一) ────────────────────────────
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
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}

fn main() {
    let mut out = String::new();
    out.push_str("=== E204-OUT-START 勝者セグメント特徴の rotate 不変性検証 ===\n");
    out.push_str(&format!(
        "設定: N_GRAM={}, V={} bit, rotate k ∈ {{0,4,8,12}}, 公理 A0 遵守\n",
        N_GRAM, V
    ));
    out.push_str(
        "目的: pop_doc / unique_bits / ham_max / pop_b̂ / gap が rotate で完全不変か\n      を orig 軸で表化し、E182 が gap>0 の支配要因と挙げた構造特徴の\n      内容由来性を確認する。\n",
    );

    let rust_text = load_rust();
    run_case("GitHubRust", 16, &rust_text, &[8usize], &mut out);

    let mix_text = load_mixture();
    run_case("Mixture", 32, &mix_text, &[0usize, 15usize], &mut out);

    out.push_str("\n=== E204-OUT-END ===\n");

    fs::create_dir_all("results").ok();
    fs::write("results/rotate_segment_features.txt", &out).expect("write results");
    print!("{}", out);
}
