// E176c: タグ bit ヒット → n-gram 検証の二段照合プロトタイプ
//
// 背景:
//   E176b で「タグ bit のみ疎入力」では完全 retrieval (100%) が出るが,
//   n-gram ノイズ density=100ppm でも 21–45% に急落することが分かった。
//   実用には「タグ bit hit 候補 → n-gram bit 軸での照合」の二段プロトコル
//   が前提。本実験ではそれを実機で測定する。
//
// プロトコル:
//   1) クエリ生成
//        - target doc g を選ぶ
//        - doc g のセグメントから長さ L の文字窓を取り, それを n-gram bit 化
//        - 上流分類器の出力を模して, タグ bit { g } + ランダム false タグ
//          を extra_tag 個追加
//        - n-gram 部分にランダムノイズ density (ppm) を注入
//   2) Stage 1 (タグ照合)
//        score_tag(d_i) = popcount( tag(d_i) AND tag(b') )
//        を計算し上位 m 候補を抽出
//   3) Stage 2 (n-gram 検証)
//        Stage 1 候補集合内で
//          score_ng(d_i) = popcount( ng(d_i) AND ng(b') )
//        を計算し top-1 を返す
//
// 比較ベースライン:
//   - tag-only:      Stage 1 のみ (m=1)
//   - ngram-only:    全 NDOC を n-gram score で argmax
//   - two-stage(m):  m∈{2,4,8,NDOC}
//
// 評価指標:
//   各クエリは真ドキュメント g を 1 件だけ持つ → 真陽性 = {g}。
//   top-1 を返す方式では precision@1 = recall@1 = accuracy であり, 表中の
//   "succ/N" は単一の指標を表す。さらに二段の Stage 1 性能評価として,
//   候補集合 (大きさ m) に g が含まれた割合 (= Stage 1 recall@m, 上限) を
//   報告する。これは Stage 2 で達成可能な最大 recall を意味する。
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。

use std::fs;
use std::io::Write;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;

type Ngram = [u64; WORDS];

#[derive(Clone)]
struct Doc {
    ng: Ngram,
    tag: Vec<u64>, // ceil(NDOC/64) words
}

#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_ng_bit(b: &mut Ngram, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn ng_pop(a: &Ngram) -> u32 { a.iter().map(|w| w.count_ones()).sum() }
#[inline] fn ng_and_pop(a: &Ngram, b: &Ngram) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline] fn tag_and_pop(a: &[u64], b: &[u64]) -> u32 {
    let mut s = 0u32;
    for w in 0..a.len() { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline] fn set_tag_bit(t: &mut [u64], doc_id: usize) {
    t[doc_id >> 6] |= 1u64 << (doc_id & 63);
}

fn build_ngram(chars: &[char]) -> Ngram {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM {
        set_ng_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
    }
    b
}
fn build_ngram_wrap(chars: &[char], start: usize, end: usize) -> Ngram {
    let n = chars.len();
    if end <= n { return build_ngram(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_ngram(&v)
}
fn build_docs(chars: &[char], ndoc: usize) -> Vec<Doc> {
    let n = chars.len();
    let seg_w = n / ndoc;
    let tag_words = (ndoc + 63) / 64;
    (0..ndoc).map(|i| {
        let s = i * seg_w;
        let elen = if i == ndoc - 1 { n - i * seg_w } else { seg_w };
        let ng = build_ngram_wrap(chars, s, s + elen);
        let mut tag = vec![0u64; tag_words];
        set_tag_bit(&mut tag, i);
        Doc { ng, tag }
    }).collect()
}

// LFSR-like Rng (公理 A0)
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
    fn rand_range(&mut self, n: u64) -> u64 { self.next() % n }
}

fn add_ng_noise(b: &mut Ngram, density_per_million: u64, rng: &mut Rng) -> u32 {
    let mut added = 0u32;
    for w in 0..WORDS {
        for bit in 0..64 {
            if rng.rand_range(1_000_000) < density_per_million {
                let m = 1u64 << bit;
                if (b[w] & m) == 0 { added += 1; }
                b[w] |= m;
            }
        }
    }
    added
}

// ─────────────────────────────────────────────────────
// クエリ生成
// ─────────────────────────────────────────────────────
struct Query {
    ng: Ngram,
    tag: Vec<u64>,
}

fn build_query(
    chars: &[char],
    ndoc: usize,
    g: usize,
    win_len: usize,
    rng: &mut Rng,
    n_extra_tag: usize,
    density_ppm: u64,
) -> Query {
    let n = chars.len();
    let seg_w = n / ndoc;
    let seg_start = g * seg_w;
    let seg_len = if g == ndoc - 1 { n - g * seg_w } else { seg_w };

    let start_off = if seg_len > win_len {
        rng.rand_range((seg_len - win_len + 1) as u64) as usize
    } else { 0 };
    let abs_start = seg_start + start_off;
    let abs_end = abs_start + win_len.min(seg_len);
    let mut ng = build_ngram_wrap(chars, abs_start, abs_end);

    let tag_words = (ndoc + 63) / 64;
    let mut tag = vec![0u64; tag_words];
    set_tag_bit(&mut tag, g);

    let mut others: Vec<usize> = (0..ndoc).filter(|&x| x != g).collect();
    let take = n_extra_tag.min(others.len());
    for i in 0..take {
        let j = i + (rng.rand_range((others.len() - i) as u64) as usize);
        others.swap(i, j);
        set_tag_bit(&mut tag, others[i]);
    }

    add_ng_noise(&mut ng, density_ppm, rng);
    Query { ng, tag }
}

fn topk_idx(scores: &[i64], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..scores.len()).collect();
    idx.sort_by(|&a, &b| scores[b].cmp(&scores[a]).then(a.cmp(&b)));
    idx.truncate(k);
    idx
}

fn stage1_candidates(docs: &[Doc], q: &Query, m: usize) -> Vec<usize> {
    let s: Vec<i64> = docs.iter().map(|d| tag_and_pop(&d.tag, &q.tag) as i64).collect();
    topk_idx(&s, m)
}
fn ngram_only_top1(docs: &[Doc], q: &Query) -> usize {
    let mut best = 0usize; let mut best_sc: i64 = -1;
    for (i, d) in docs.iter().enumerate() {
        let s = ng_and_pop(&d.ng, &q.ng) as i64;
        if s > best_sc { best_sc = s; best = i; }
    }
    best
}
fn tag_only_top1(docs: &[Doc], q: &Query) -> usize {
    let mut best = 0usize; let mut best_sc: i64 = -1;
    for (i, d) in docs.iter().enumerate() {
        let s = tag_and_pop(&d.tag, &q.tag) as i64;
        if s > best_sc { best_sc = s; best = i; }
    }
    best
}

// ─────────────────────────────────────────────────────
// 評価本体
// ─────────────────────────────────────────────────────
fn ms_for_ndoc(ndoc: usize) -> Vec<usize> {
    // m=2,4,8 (cap at ndoc) plus NDOC 自身。重複は除く。
    let mut v: Vec<usize> = vec![2, 4, 8].into_iter().filter(|&x| x <= ndoc).collect();
    if !v.contains(&ndoc) { v.push(ndoc); }
    v
}

fn run_grid(label: &str, chars: &[char], ndoc: usize,
            win_len: usize, n_trials: usize, base_seed: u64,
            csv: &mut Option<std::fs::File>)
{
    let docs = build_docs(chars, ndoc);
    let pop_min = docs.iter().map(|d| ng_pop(&d.ng)).min().unwrap();
    let pop_max = docs.iter().map(|d| ng_pop(&d.ng)).max().unwrap();
    let densities_ppm: [u64; 7] = [0, 100, 1_000, 10_000, 50_000, 100_000, 200_000];
    let extra_tags: [usize; 4] = [0, 1, 4, 8];
    let ms = ms_for_ndoc(ndoc);

    println!("\n─── 二段 grid (corpus={}, NDOC={}, win_len={}, n_trials={}, ng_pop=[{}..{}]) ───",
             label, ndoc, win_len, n_trials, pop_min, pop_max);
    print!("    extra | dppm     | tag1   | ng1    ");
    for &m in &ms { print!("| 2s(m={:>2}) ", m); }
    print!("| ");
    for &m in &ms { print!("S1@{:<2} ", m); }
    println!();
    println!("    (S1@m = Stage1 candidate-set recall = P[g ∈ top-m by tag])");

    for &etag in &extra_tags {
        for &dppm in &densities_ppm {
            let mut tag1 = 0u64;
            let mut ng1 = 0u64;
            let mut two: Vec<u64> = vec![0u64; ms.len()];
            let mut s1:  Vec<u64> = vec![0u64; ms.len()];
            let mut rng = Rng::new(base_seed
                .wrapping_add(dppm)
                .wrapping_add((etag as u64) * 0x9e37_79b9)
                .wrapping_add((ndoc as u64) * 0xbf58_476d));
            for _ in 0..n_trials {
                let g = rng.rand_range(ndoc as u64) as usize;
                let q = build_query(chars, ndoc, g, win_len, &mut rng, etag, dppm);
                if tag_only_top1(&docs, &q) == g { tag1 += 1; }
                if ngram_only_top1(&docs, &q) == g { ng1 += 1; }
                for (k, &m) in ms.iter().enumerate() {
                    let cand = stage1_candidates(&docs, &q, m);
                    if cand.contains(&g) { s1[k] += 1; }
                    let mut best = cand[0]; let mut best_sc: i64 = -1;
                    for &i in &cand {
                        let s = ng_and_pop(&docs[i].ng, &q.ng) as i64;
                        if s > best_sc { best_sc = s; best = i; }
                    }
                    if best == g { two[k] += 1; }
                }
            }
            let n = n_trials as u64;
            print!("    {:>3}   | {:>7}  | {:>3}/{:<3}| {:>3}/{:<3}",
                   etag, dppm, tag1, n, ng1, n);
            for k in 0..ms.len() { print!("|  {:>3}/{:<3}", two[k], n); }
            print!("| ");
            for k in 0..ms.len() { print!("{:>3}/{:<3}", s1[k], n); }
            println!();
            if let Some(f) = csv.as_mut() {
                for (k, &m) in ms.iter().enumerate() {
                    writeln!(f, "{},{},{},{},{},{},{},{},{},{},{}",
                        label, ndoc, win_len, etag, dppm, n,
                        tag1, ng1, m, two[k], s1[k]
                    ).ok();
                }
            }
        }
    }
}

fn run_corpus(label: &str, text: &str, n_trials: usize, base_seed: u64,
              csv: &mut Option<std::fs::File>)
{
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    println!("\n══════ コーパス: {} (chars={}) ══════", label, n);
    let ndocs: [usize; 4] = [8, 16, 32, 64];
    for &ndoc in &ndocs {
        let seg_w = n / ndoc;
        let win_short = (seg_w / 32).max(64);
        let win_long  = (seg_w / 8 ).max(256);
        println!("\n  ── NDOC={} (seg_w={}, win_short={}, win_long={}) ──",
                 ndoc, seg_w, win_short, win_long);
        run_grid(label, &chars, ndoc, win_short, n_trials,
                 base_seed ^ 0xc176_c001, csv);
        run_grid(label, &chars, ndoc, win_long,  n_trials,
                 base_seed ^ 0xc176_c002, csv);
    }
}

// ── コーパスローダ (E176b と同じ) ──────────────────
fn load_law() -> String {
    let dir = std::env::var("BITRAG_LAW_DIR").unwrap_or_else(
        |_| "/home/runner/workspace/artifacts/bitrag/experiment-135/data".to_string());
    let dir = dir.as_str();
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
    let dir = std::env::var("BITRAG_RUST_DIR").unwrap_or_else(
        |_| "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus".to_string());
    let dir = dir.as_str();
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
    println!("=== E176c-OUT-START 二段照合プロトタイプ (タグヒット → n-gram 検証) ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC ∈ {{8,16,32,64}}", N_GRAM, V);
    println!("公理 A0 遵守: u64 / i64 / u8 / usize のみ。f32/f64 不使用。");
    println!("評価: top-1 retrieval なので precision@1 = recall@1 = accuracy。");
    println!("追加で Stage 1 候補集合の recall@m (S1@m) を報告 (= 二段の理論上限)。");

    let corpus = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "rust".to_string());
    let n_trials: usize = std::env::var("BITRAG_TRIALS").ok()
        .and_then(|s| s.parse().ok()).unwrap_or(200);
    let base_seed: u64 = std::env::var("BITRAG_SEED").ok()
        .and_then(|s| s.parse().ok()).unwrap_or(0xc176_c000);
    println!("\n[selector] BITRAG_CORPUS={} BITRAG_TRIALS={} BITRAG_SEED={:#x}",
             corpus, n_trials, base_seed);
    println!("           (corpus: law / rust / mixture / all; quick: TRIALS=20)");

    let mut csv: Option<std::fs::File> = std::env::var("BITRAG_CSV").ok()
        .and_then(|p| std::fs::File::create(&p).ok());
    if let Some(f) = csv.as_mut() {
        writeln!(f, "corpus,ndoc,win_len,extra_tag,density_ppm,n_trials,tag_only,ngram_only,m,two_stage,stage1_recall").ok();
    }

    match corpus.as_str() {
        "law"     => run_corpus("法律",     &load_law(),     n_trials, base_seed, &mut csv),
        "rust"    => run_corpus("GitHubRust", &load_rust(),  n_trials, base_seed, &mut csv),
        "mixture" => run_corpus("Mixture",  &load_mixture(), n_trials, base_seed, &mut csv),
        "all"     => {
            run_corpus("法律",     &load_law(),     n_trials, base_seed, &mut csv);
            run_corpus("GitHubRust", &load_rust(),  n_trials, base_seed, &mut csv);
            run_corpus("Mixture",  &load_mixture(), n_trials, base_seed, &mut csv);
        }
        _ => panic!("unknown corpus: {}", corpus),
    }

    println!("\n=== E176c-OUT-END ===");
}
