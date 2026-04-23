// E177: F2 上 AAᵀ の正則化しきい値 NDOC* の臨界点測定
//
// 各 (corpus, NDOC) ペアで:
//   - cargo build pass / fail (= 本バイナリが起動できれば pass)
//   - rank(AAᵀ mod 2)         (NDOC ⇒ 非特異 / そうでなければ特異)
//   - det 奇偶 (mod 2)         (rank == NDOC のとき必ず 1)
//   - docs popcount min/max   (各 doc bitmap の 1 数)
//   - text 長 (chars), seg_w  (= chars/NDOC)
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。
//
// CORPUS は環境変数 CORPUS=law|rust|mixture で指定 (default: mixture)。
// NDOC は const NDOC: usize = N; を sweep.sh 側で sed-replace してビルドする。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit
const NDOC: usize = 16;            // sweep.sh が sed で書き換える行 (★ NDOC LINE ★)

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
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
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

fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC).map(|i| {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ── F2 ガウス消去で rank を計算 (NDOC × NDOC) ─────────────────
// 行は u128 で持つ (NDOC <= 64 なら u64 で十分だが安全側で u128)
fn rank_f2(rows_in: &[u128]) -> usize {
    let n = rows_in.len();
    let mut rows: Vec<u128> = rows_in.to_vec();
    let mut rank = 0usize;
    let mut col = 0usize;
    while rank < n && col < NDOC {
        let mut piv = None;
        for r in rank..n {
            if (rows[r] >> col) & 1 == 1 { piv = Some(r); break; }
        }
        if let Some(p) = piv {
            rows.swap(rank, p);
            for r in 0..n {
                if r != rank && (rows[r] >> col) & 1 == 1 {
                    rows[r] ^= rows[rank];
                }
            }
            rank += 1;
        }
        col += 1;
    }
    rank
}

// AAᵀ ∈ GF(2)^{NxN}: (i,j) = popcount(docs[i] AND docs[j]) mod 2
fn build_aat_f2(docs: &[Bitmap]) -> Vec<u128> {
    let mut m = vec![0u128; NDOC];
    for i in 0..NDOC {
        let mut row = 0u128;
        for j in 0..NDOC {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u128 << j;
            }
        }
        m[i] = row;
    }
    m
}

// ── コーパス ──────────────────────────────────────────────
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

fn main() {
    let corpus_name = std::env::var("CORPUS").unwrap_or_else(|_| "mixture".to_string());
    let text = match corpus_name.as_str() {
        "law"     => load_law(),
        "rust"    => load_rust(),
        "mixture" => load_mixture(),
        other     => panic!("unknown CORPUS={}", other),
    };
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(pop_bm).collect();
    let pop_min = *pop.iter().min().unwrap();
    let pop_max = *pop.iter().max().unwrap();

    let aat = build_aat_f2(&docs);
    let r = rank_f2(&aat);
    let nonsing = r == NDOC;
    let det_par = if nonsing { 1 } else { 0 };
    let mark = if nonsing { "OK" } else { "SING" };

    // 1 行サマリ (パース容易な KEY=VAL 形式)
    println!(
        "E177-LINE corpus={} NDOC={} chars={} seg_w={} V={} pop_min={} pop_max={} \
         rank_f2={} nonsingular={} det_parity={} mark={}",
        corpus_name, NDOC, n, seg_w, V, pop_min, pop_max,
        r, nonsing, det_par, mark
    );
}
