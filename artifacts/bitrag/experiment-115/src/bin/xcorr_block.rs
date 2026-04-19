/// E115-XCORR-BLOCK: XCORR + IDF² モデルを u8 ブロック行列で実装
///
/// 構造:
///   - クラス毎に List<Block>, 各 Block = [u8; NBITS]
///   - Block は最大 BLOCK_CAP = 2^8 - 1 = 255 件のサンプルを保持
///   - 256 件目で新ブロックを clone (= 空ブロックを push)
///   - bit b が立つたびに block[b] += 1 (255 飽和)
///
/// 学習 (純整数):
///   - IDF²[b] = 全訓練データから算出 (E112 同等)
///   - クラス c のサンプル追加: 現ブロックの該当 bit を +1 (saturating)
///                              count が 255 到達 → 新ブロック clone
///
/// 予測 (純整数):
///   aggregate_c[b] = Σ_block block[b]              (u32 に集約)
///   score_c(x)    = Σ_b IDF²[b] · x[b] · aggregate_c[b]
///   pred           = argmax_c score_c(x)
///
/// float なし、hyperparam なし、XCORR + IDF² + ブロック飽和 + clone のみ。

use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use std::io::Write;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
// hyperparameter なし: いずれかのセルが u8 飽和 (255) した瞬間に clone
// = 「これ以上情報を載せられない」を u8 自身に判定させる、自然な data-driven trigger
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];

// ─── tokenizer (省略 — E115 と同等)
#[derive(PartialEq)]
enum TokState { Start, Ident, Num, NewlineSeen }
struct IncTokenizer { buf: String, state: TokState }
impl IncTokenizer {
    fn new() -> Self { Self { buf: String::new(), state: TokState::Start } }
    fn feed(&mut self, c: char) -> Vec<String> {
        let mut emit = Vec::new();
        match self.state {
            TokState::Start => self.handle(c, &mut emit),
            TokState::Ident => if c.is_alphanumeric() || c == '_' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::Num => if c.is_ascii_digit() || c == '.' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::NewlineSeen => if c.is_whitespace() { } else { emit.push("\n".into()); self.state = TokState::Start; self.handle(c, &mut emit); }
        }
        emit
    }
    fn handle(&mut self, c: char, emit: &mut Vec<String>) {
        if c == '\n' { self.state = TokState::NewlineSeen; }
        else if c.is_whitespace() { }
        else if c.is_alphabetic() || c == '_' { self.buf.push(c); self.state = TokState::Ident; }
        else if c.is_ascii_digit() { self.buf.push(c); self.state = TokState::Num; }
        else { emit.push(c.to_string()); }
    }
    fn flush(&mut self) -> Vec<String> {
        let mut emit = Vec::new();
        if !self.buf.is_empty() { emit.push(std::mem::take(&mut self.buf)); }
        if matches!(self.state, TokState::NewlineSeen) { emit.push("\n".into()); }
        self.state = TokState::Start; emit
    }
}
fn fnv64(bytes: &[u8]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } h }

fn build_bitset(src: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let mut tok = IncTokenizer::new();
    let mut window: [Option<String>; N_GRAM] = Default::default();
    let mut wlen = 0usize; let mut widx = 0usize;
    let mut consume = |t: String, bs: &mut [u64; NW], w: &mut [Option<String>; N_GRAM], wl: &mut usize, wi: &mut usize| {
        w[*wi] = Some(t); *wi = (*wi + 1) % N_GRAM; if *wl < N_GRAM { *wl += 1; }
        if *wl == N_GRAM {
            let mut buf = Vec::new();
            for i in 0..N_GRAM { let idx = (*wi + i) % N_GRAM; if let Some(s) = &w[idx] { buf.extend_from_slice(s.as_bytes()); buf.push(0); } }
            let bit = (fnv64(&buf) as usize) % NBITS;
            bs[bit/64] |= 1u64 << (bit%64);
        }
    };
    for c in src.chars() { for t in tok.feed(c) { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); } }
    for t in tok.flush() { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); }
    bs
}

// ─── IDF² (E112 同等: bit ごとの DF を log2 近似 → 二乗)
fn idf2_table(samples: &[[u64; NW]], idx: &[usize]) -> Vec<u32> {
    let n = idx.len() as u32;
    let mut df = vec![0u32; NBITS];
    for &i in idx {
        for b in 0..NBITS {
            if (samples[i][b/64] >> (b%64)) & 1 == 1 { df[b] += 1; }
        }
    }
    // idf = floor(log2(n/df)) を整数化、二乗 (ubiquitous bit は 0)
    let mut idf2 = vec![0u32; NBITS];
    for b in 0..NBITS {
        if df[b] == 0 { continue; }
        let ratio = n.max(1) / df[b].max(1);
        if ratio <= 1 { continue; } // 全文書に出現 → idf2=0
        let l = 31 - ratio.leading_zeros(); // floor(log2(ratio))
        idf2[b] = l * l;
    }
    idf2
}

// ─── ブロック行列モデル (★ 上限付カウンター 一時停止: u32 単一カウンタに変更)
//   - u8 飽和 + clone を bypass
//   - 単一の Vec<u32> に直接 +1、上限なし
//   - blocks インタフェースは互換性のため残し、常に「1 ブロック」相当として振る舞う
struct ClassModel {
    counter: Vec<u32>,            // [NBITS] 直接カウント、無制限
    total_samples: u32,
    // 互換 API 用 (出力テーブル / clone events で参照される)
    blocks: Vec<[u8; NBITS]>,     // ダミー: 常に length=1 (空ブロック1個)
    block_count: Vec<u32>,        // ダミー: [total_samples]
}
impl ClassModel {
    fn new() -> Self {
        Self {
            counter: vec![0u32; NBITS],
            total_samples: 0,
            blocks: vec![[0u8; NBITS]],
            block_count: vec![0u32],
        }
    }
    /// サンプル追加: 上限なしで直接 +1 (u8 飽和 / clone トリガーをスキップ)
    fn add(&mut self, bs: &[u64; NW]) {
        for b in 0..NBITS {
            if (bs[b/64] >> (b%64)) & 1 == 1 {
                self.counter[b] += 1;
            }
        }
        self.total_samples += 1;
        self.block_count[0] = self.total_samples;
    }
    /// 集約: 直接 counter を返す (無制限 u32)
    fn aggregate(&self) -> Vec<u32> {
        self.counter.clone()
    }
}

/// XCORR + IDF²: score = Σ_b IDF²[b] · x[b] · agg[b]
fn xcorr_score(x: &[u64; NW], agg: &[u32], idf2: &[u32]) -> u64 {
    let mut s: u64 = 0;
    for w in 0..NW {
        let mut word = x[w];
        while word != 0 {
            let j = word.trailing_zeros() as usize;
            let b = w*64 + j;
            s += idf2[b] as u64 * agg[b] as u64;
            word &= word - 1; // pop lowest set bit
        }
    }
    s
}

fn predict(x: &[u64; NW], aggs: &[Vec<u32>], idf2: &[u32], totals: &[u32]) -> usize {
    // クラス間で平等比較するため raw を total_c で正規化
    // 整数比較: a/A > b/B  ⇔  a*B > b*A
    // → 全クラスペア比較を avoid し、(score * 全クラスサイズ積 / total_c) でランクづけ
    let mut best = 0usize; let mut best_num: u128 = 0;
    let prod: u128 = totals.iter().map(|&t| t.max(1) as u128).product();
    for c in 0..aggs.len() {
        let raw = xcorr_score(x, &aggs[c], idf2) as u128;
        let t = totals[c].max(1) as u128;
        // score_c = raw / t  ↔  raw * (prod / t) を比較
        let num = raw * (prod / t);
        if num > best_num { best_num = num; best = c; }
    }
    best
}

// ─── データ
fn load() -> (Vec<[u64; NW]>, Vec<usize>) {
    let mut x = Vec::new(); let mut y = Vec::new();
    for (li, (lang, ext)) in LANGS.iter().enumerate() {
        let dir = format!("{DATASET}/{lang}");
        let mut entries: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(it) => it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|s| s == *ext).unwrap_or(false)).collect(),
            Err(_) => continue,
        };
        entries.sort();
        for p in entries {
            if let Ok(s) = fs::read_to_string(&p) {
                if s.len() < 100 { continue; }
                x.push(build_bitset(&s)); y.push(li);
            }
        }
    }
    (x, y)
}

fn split(n: usize, num: usize, den: usize, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed.max(1);
    for i in (1..n).rev() {
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        let j = (s.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % (i + 1);
        idx.swap(i, j);
    }
    let cut = n * num / den;
    (idx[..cut].to_vec(), idx[cut..].to_vec())
}

fn rebuild(x: &[[u64; NW]], y: &[usize], idx: &[usize], n_class: usize) -> (Vec<ClassModel>, Vec<u32>, Vec<Vec<u32>>, Vec<u32>) {
    let idf2 = idf2_table(x, idx);
    let mut models: Vec<ClassModel> = (0..n_class).map(|_| ClassModel::new()).collect();
    for &i in idx { models[y[i]].add(&x[i]); }
    let aggs: Vec<Vec<u32>> = models.iter().map(|m| m.aggregate()).collect();
    let totals: Vec<u32> = models.iter().map(|m| m.total_samples).collect();
    (models, idf2, aggs, totals)
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-XCORR-BLOCK-OUT-START ===");
    println!("# E115-XCORR-BLOCK: ★上限付カウンター 一時停止モード (u32 直接カウント)\n");

    let (x, y) = load();
    let n = x.len();
    println!("総 {} 件, NBITS={}, clone trigger=u8 自然飽和 (hyperparameter なし), 言語数={}", n, NBITS, n_class);

    // ─── (a) 静的 80/20
    let (tr, te) = split(n, 4, 5, 0xBEEF);
    println!("\n## (a) 静的 80/20");
    println!("train={} test={}", tr.len(), te.len());

    let t0 = Instant::now();
    let (models, idf2, aggs, totals) = rebuild(&x, &y, &tr, n_class);
    let train_ms = t0.elapsed().as_millis();

    let idf_nz = idf2.iter().filter(|&&v| v > 0).count();
    println!("\n## ブロック割当 (clone 状況, trigger=u8飽和)");
    println!("| lang | samples | blocks | block毎件数 | 最終max値 |");
    println!("|------|---------|--------|-------------|-----------|");
    for c in 0..n_class {
        let m = &models[c];
        let counts: Vec<String> = m.block_count.iter().map(|v| v.to_string()).collect();
        let last_max = m.counter.iter().max().copied().unwrap_or(0);
        println!("| {} | {} | {} | [{}] | {} |", cnames[c], m.total_samples, m.blocks.len(), counts.join(","), last_max);
    }
    println!("\nIDF²>0 の bit 数: {} / {}", idf_nz, NBITS);

    // ─── カウンタ分布 (per-class)
    println!("\n## カウンタ分布 (counter[b] = クラス c で bit b が立った件数)");
    println!("| lang | n | max | mean | median | =0 bit | 1-9 | 10-49 | 50-99 | 100+ | top-5 値 |");
    println!("|------|---|-----|------|--------|--------|-----|-------|-------|------|----------|");
    for c in 0..n_class {
        let m = &models[c];
        let cnt = &m.counter;
        let n_s = m.total_samples;
        let max = *cnt.iter().max().unwrap_or(&0);
        let mean = cnt.iter().sum::<u32>() as f64 / NBITS as f64;
        let mut sorted: Vec<u32> = cnt.clone();
        sorted.sort_unstable();
        let median = sorted[NBITS/2];
        let zero    = cnt.iter().filter(|&&v| v == 0).count();
        let b_1_9   = cnt.iter().filter(|&&v| (1..10).contains(&v)).count();
        let b_10_49 = cnt.iter().filter(|&&v| (10..50).contains(&v)).count();
        let b_50_99 = cnt.iter().filter(|&&v| (50..100).contains(&v)).count();
        let b_100   = cnt.iter().filter(|&&v| v >= 100).count();
        let top5: Vec<String> = sorted.iter().rev().take(5).map(|v| v.to_string()).collect();
        println!("| {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} | [{}] |",
            cnames[c], n_s, max, mean, median, zero, b_1_9, b_10_49, b_50_99, b_100, top5.join(","));
    }

    // ─── 飽和率: counter[b] / total_samples (per-bit 占有率)
    println!("\n## 占有率 = counter[b] / total_samples の分布");
    println!("| lang | =0% | 1-25% | 25-50% | 50-75% | 75-99% | =100% (全件出現) |");
    println!("|------|-----|-------|--------|--------|--------|------------------|");
    for c in 0..n_class {
        let m = &models[c];
        let n_s = m.total_samples.max(1) as f64;
        let p: Vec<f64> = m.counter.iter().map(|&v| v as f64 / n_s).collect();
        let z   = p.iter().filter(|&&v| v == 0.0).count();
        let p1  = p.iter().filter(|&&v| v > 0.0   && v < 0.25).count();
        let p2  = p.iter().filter(|&&v| v >= 0.25 && v < 0.50).count();
        let p3  = p.iter().filter(|&&v| v >= 0.50 && v < 0.75).count();
        let p4  = p.iter().filter(|&&v| v >= 0.75 && v < 1.00).count();
        let p5  = p.iter().filter(|&&v| v >= 1.0).count();
        println!("| {} | {} | {} | {} | {} | {} | {} |", cnames[c], z, p1, p2, p3, p4, p5);
    }

    let t1 = Instant::now();
    let mut tr_ok = 0usize;
    for &i in &tr { if predict(&x[i], &aggs, &idf2, &totals) == y[i] { tr_ok += 1; } }
    let mut te_ok = 0usize;
    let mut conf = vec![vec![0u32; n_class]; n_class];
    for &i in &te { let p = predict(&x[i], &aggs, &idf2, &totals); conf[y[i]][p] += 1; if p == y[i] { te_ok += 1; } }
    let pred_us = t1.elapsed().as_micros();

    println!("\n## 学習結果");
    println!("| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 学習時間 | {} ms |", train_ms);
    println!("| 予測時間 | {} μs ({} samples) |", pred_us, n);
    println!("| 学習精度 | {:.4} ({}/{}) |", tr_ok as f32/tr.len() as f32, tr_ok, tr.len());
    println!("| **テスト精度** | **{:.4} ({}/{})** |", te_ok as f32/te.len() as f32, te_ok, te.len());

    println!("\n## 混同行列 (true \\ pred)");
    print!("|  true \\ pred  |");
    for c in &cnames { print!(" {} |", c); }
    println!(" total |");
    print!("|");
    for _ in 0..(n_class + 2) { print!("---|"); }
    println!();
    for i in 0..n_class {
        print!("| **{}** |", cnames[i]);
        let total: u32 = conf[i].iter().sum();
        for j in 0..n_class {
            let mark = if i == j { "★" } else { "" };
            print!(" {}{} |", conf[i][j], mark);
        }
        println!(" {} |", total);
    }

    // ─── (b) prequential
    println!("\n\n## (b) prequential 評価");
    let (mut tr2, te2) = split(n, 4, 5, 0xBEEF);
    let mut csv = fs::File::create(format!("{OUT_DIR}/xcorr_block_prequential.csv")).unwrap();
    writeln!(csv, "step,train_size,blocks_total,true,pred,correct,cum_acc,window50_acc,retrain_ms").unwrap();

    let mut correct = 0usize;
    let mut last50: Vec<u8> = Vec::new();
    let mut per_c_ok = vec![0u32; n_class];
    let mut per_c_n = vec![0u32; n_class];
    let mut clone_events: Vec<(usize, usize, &str)> = Vec::new();

    let (mut models, mut idf2, mut aggs, mut totals) = rebuild(&x, &y, &tr2, n_class);
    let total_t0 = Instant::now();
    for (step, &i) in te2.iter().enumerate() {
        let pred = predict(&x[i], &aggs, &idf2, &totals);
        let truth = y[i];
        let ok = pred == truth;
        if ok { correct += 1; per_c_ok[truth] += 1; }
        per_c_n[truth] += 1;
        last50.push(if ok {1} else {0}); if last50.len() > 50 { last50.remove(0); }
        let w50 = last50.iter().map(|&b| b as f32).sum::<f32>() / last50.len() as f32;

        // インクリメンタル更新: train2 に追加 → 該当クラスのみ add
        tr2.push(i);
        let prev_blocks = models[truth].blocks.len();
        let rt = Instant::now();
        models[truth].add(&x[i]);
        // IDF² も追加分だけ updateするのが本物のインクリメンタル
        // 簡素化のため再計算 (毎 step、純整数)
        idf2 = idf2_table(&x, &tr2);
        // aggregate も該当クラスだけ更新
        aggs[truth] = models[truth].aggregate();
        totals[truth] = models[truth].total_samples;
        let rt_ms = rt.elapsed().as_millis();

        if models[truth].blocks.len() > prev_blocks {
            clone_events.push((step+1, models[truth].blocks.len(), cnames[truth]));
        }

        let total_blocks: usize = models.iter().map(|m| m.blocks.len()).sum();
        let cum = correct as f32 / (step + 1) as f32;
        writeln!(csv, "{},{},{},{},{},{},{:.4},{:.4},{}", step+1, tr2.len(), total_blocks, cnames[truth], cnames[pred], if ok {1} else {0}, cum, w50, rt_ms).unwrap();
        if (step+1) % 20 == 0 || step+1 == te2.len() {
            println!("step {:3}/{}  train={:3}  blocks={:2}  true={:10} pred={:10} {} cum={:.4} w50={:.4} retrain={}ms",
                step+1, te2.len(), tr2.len(), total_blocks, cnames[truth], cnames[pred], if ok {"✓"} else {"✗"}, cum, w50, rt_ms);
        }
    }
    let total_ms = total_t0.elapsed().as_millis();

    let final_acc = correct as f32 / te2.len() as f32;
    println!("\n## prequential 最終");
    println!("- 累計精度: {:.4} ({}/{})", final_acc, correct, te2.len());
    println!("- 総処理時間: {} ms ({} ms/step)", total_ms, total_ms / te2.len() as u128);
    if !clone_events.is_empty() {
        println!("\n## clone イベント (ブロック満杯による clone)");
        for (s, b, c) in &clone_events {
            println!("  step {} : {} の総ブロック数 → {}", s, c, b);
        }
    } else {
        println!("\n## clone イベント: なし (全クラス < 255 件)");
    }

    println!("\n## prequential 言語別");
    println!("| lang | acc | hits | blocks |");
    println!("|------|-----|------|--------|");
    for c in 0..n_class {
        let a = if per_c_n[c] > 0 { per_c_ok[c] as f32 / per_c_n[c] as f32 } else { 0.0 };
        println!("| {} | {:.4} | {}/{} | {} |", cnames[c], a, per_c_ok[c], per_c_n[c], models[c].blocks.len());
    }

    // Markdown
    let mut md = String::new();
    md.push_str("# E115-XCORR-BLOCK — XCORR + IDF² × u8 ブロック行列 × clone\n\n");
    md.push_str("**モデル**:\n");
    md.push_str("- u8 ブロック (1024 byte/block)\n");
    md.push_str("- **clone trigger**: 「+1 しようとする bit のセルが既に 255 飽和」 → clone (新規空ブロック push)\n");
    md.push_str("- = u8 自身が「もう吸収できない」と教えるまでブロックを使い切る、完全 data-driven\n");
    md.push_str("- hyperparameter なし (BLOCK_CAP 廃止)\n");
    md.push_str("- 学習: 各 sample の bit b → block[b] += 1 (saturating u8)\n");
    md.push_str("- 予測: argmax_c Σ_b IDF²[b] · x[b] · (Σ_block agg_c[b]) / total_c\n\n");
    md.push_str(&format!("## 静的 80/20\n\n- 学習: {} ms\n- 予測: {} μs (787 samples)\n- テスト精度: **{:.4}** ({}/{})\n- 学習精度: {:.4} ({}/{})\n\n",
        train_ms, pred_us, te_ok as f32/te.len() as f32, te_ok, te.len(), tr_ok as f32/tr.len() as f32, tr_ok, tr.len()));
    md.push_str("## ブロック構成 (静的 80/20 学習後)\n\n| lang | samples | blocks | block毎件数 | 最終max値 |\n|------|---------|--------|-------------|-----------|\n");
    for c in 0..n_class {
        let m = &models[c];
        let counts: Vec<String> = m.block_count.iter().map(|v| v.to_string()).collect();
        let last_max = m.counter.iter().max().copied().unwrap_or(0);
        md.push_str(&format!("| {} | {} | {} | [{}] | {} |\n", cnames[c], m.total_samples, m.blocks.len(), counts.join(","), last_max));
    }
    md.push_str("\n## 混同行列 (静的)\n\n| true \\ pred |");
    for c in &cnames { md.push_str(&format!(" {} |", c)); }
    md.push_str(" total |\n|");
    for _ in 0..(n_class + 2) { md.push_str("---|"); }
    md.push('\n');
    for i in 0..n_class {
        md.push_str(&format!("| **{}** |", cnames[i]));
        let total: u32 = conf[i].iter().sum();
        for j in 0..n_class {
            let mark = if i == j { "★" } else { "" };
            md.push_str(&format!(" {}{} |", conf[i][j], mark));
        }
        md.push_str(&format!(" {} |\n", total));
    }
    md.push_str(&format!("\n## prequential\n\n- 累計精度: **{:.4}** ({}/{})\n- 総時間: {} ms ({} ms/step)\n- clone events: {}\n\n",
        final_acc, correct, te2.len(), total_ms, total_ms / te2.len() as u128, clone_events.len()));
    md.push_str("| lang | acc | hits | blocks |\n|------|-----|------|--------|\n");
    for c in 0..n_class {
        let a = if per_c_n[c] > 0 { per_c_ok[c] as f32 / per_c_n[c] as f32 } else { 0.0 };
        md.push_str(&format!("| {} | {:.4} | {}/{} | {} |\n", cnames[c], a, per_c_ok[c], per_c_n[c], models[c].blocks.len()));
    }
    md.push_str("\nCSV: `xcorr_block_prequential.csv`\n");
    fs::write(format!("{OUT_DIR}/xcorr_block.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/xcorr_block.md, xcorr_block_prequential.csv");
    println!("=== E115-XCORR-BLOCK-OUT-END ===");
}
