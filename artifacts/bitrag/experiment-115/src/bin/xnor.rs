/// E115-XNOR: クラス別 1024-bit プロトタイプ + XNOR·popcount による分類
///
/// 学習 (純整数):
///   各クラス c のプロトタイプ P_c[b] = 1  iff  count_{i∈c}(sample[b]==1) > count(c)/2
///   (= 多数決 majority vote / bit)
///
/// 予測 (純整数):
///   score_c(x) = popcount( NOT(x XOR P_c) )       ← XNOR と popcount のみ
///              = NBITS - popcount(x XOR P_c)      ← Hamming 類似度
///   pred = argmax_c score_c(x)                     ← 最近傍プロトタイプ
///
/// hyperparam なし、float なし、決定境界なし、tree なし。
/// 評価: (a) 静的 80/20  (b) prequential (1件ずつ追加→再学習→次1件予測)

use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use std::io::Write;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];

// ─── tokenizer + bitset (E115 と同等)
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

// ─── 学習 (per-bit majority vote = 整数加算のみ)
fn train_prototypes(x: &[[u64; NW]], y: &[usize], idx: &[usize], n_class: usize) -> Vec<[u64; NW]> {
    // bit_count[c][b] : クラス c で bit b が立っている件数
    let mut bit_count = vec![vec![0u32; NBITS]; n_class];
    let mut cls_count = vec![0u32; n_class];
    for &i in idx {
        let c = y[i];
        cls_count[c] += 1;
        for w in 0..NW {
            let word = x[i][w];
            for j in 0..64 {
                if (word >> j) & 1 == 1 { bit_count[c][w*64 + j] += 1; }
            }
        }
    }
    let mut protos = vec![[0u64; NW]; n_class];
    for c in 0..n_class {
        let half = cls_count[c] / 2;
        for b in 0..NBITS {
            // 多数決: count > half  (タイ時は 0 = 立てない、決定論)
            if bit_count[c][b] > half {
                protos[c][b/64] |= 1u64 << (b % 64);
            }
        }
    }
    protos
}

// ─── 予測 (XNOR = popcount(NBITS) - popcount(XOR))
#[inline]
fn xnor_popcount(a: &[u64; NW], b: &[u64; NW]) -> u32 {
    let mut s = 0u32;
    for w in 0..NW { s += (!(a[w] ^ b[w])).count_ones(); }
    s
}

fn predict(x: &[u64; NW], protos: &[[u64; NW]]) -> (usize, [u32; 8]) {
    let mut best = 0usize; let mut best_score = 0u32;
    let mut scores = [0u32; 8];
    for (c, p) in protos.iter().enumerate() {
        let s = xnor_popcount(x, p);
        if c < 8 { scores[c] = s; }
        if s > best_score { best_score = s; best = c; }
    }
    (best, scores)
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

fn split(n: usize, ratio_num: usize, ratio_den: usize, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed.max(1);
    for i in (1..n).rev() {
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        let j = (s.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % (i + 1);
        idx.swap(i, j);
    }
    let cut = n * ratio_num / ratio_den;
    (idx[..cut].to_vec(), idx[cut..].to_vec())
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-XNOR-OUT-START ===");
    println!("# E115-XNOR: ビットプロトタイプ + XNOR·popcount 分類\n");

    let (x, y) = load();
    let n = x.len();
    println!("総 {} 件, NBITS={}, 言語数={}", n, NBITS, n_class);

    // ─── (a) 静的 80/20
    let (tr, te) = split(n, 4, 5, 0xBEEF);
    println!("\n## (a) 静的 80/20 評価");
    println!("train={} test={}", tr.len(), te.len());

    let t0 = Instant::now();
    let protos = train_prototypes(&x, &y, &tr, n_class);
    let train_us = t0.elapsed().as_micros();

    let t1 = Instant::now();
    let mut tr_ok = 0usize;
    for &i in &tr { if predict(&x[i], &protos).0 == y[i] { tr_ok += 1; } }
    let mut te_ok = 0usize;
    let mut conf = vec![vec![0u32; n_class]; n_class];
    for &i in &te { let (p, _) = predict(&x[i], &protos); conf[y[i]][p] += 1; if p == y[i] { te_ok += 1; } }
    let pred_us = t1.elapsed().as_micros();

    println!("\n| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 学習時間 | {} μs (純整数 popcount/XOR のみ) |", train_us);
    println!("| 予測時間 | {} μs ({} samples) | ", pred_us, n);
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

    println!("\n## プロトタイプ統計");
    println!("| lang | popcount | 占有率 |");
    println!("|------|----------|--------|");
    for (c, name) in cnames.iter().enumerate() {
        let pop: u32 = protos[c].iter().map(|w| w.count_ones()).sum();
        println!("| {} | {} | {:.4} |", name, pop, pop as f32 / NBITS as f32);
    }

    // クラス間 Hamming 距離行列 (重なり = どれくらい区別できるか)
    println!("\n## プロトタイプ間 Hamming 距離 (大きいほど区別容易)");
    print!("| | ");
    for c in &cnames { print!("{} | ", c); }
    println!();
    print!("|---|");
    for _ in 0..n_class { print!("---|"); }
    println!();
    for i in 0..n_class {
        print!("| **{}** |", cnames[i]);
        for j in 0..n_class {
            let mut d = 0u32;
            for w in 0..NW { d += (protos[i][w] ^ protos[j][w]).count_ones(); }
            print!(" {} |", d);
        }
        println!();
    }

    // ─── (b) prequential
    println!("\n\n## (b) prequential 評価 (1件追加→再学習→次1件予測)");
    let (mut tr2, te2) = split(n, 4, 5, 0xBEEF);
    let mut csv = fs::File::create(format!("{OUT_DIR}/xnor_prequential.csv")).unwrap();
    writeln!(csv, "step,train_size,true,pred,correct,cum_acc,window50_acc,retrain_us").unwrap();

    let mut correct = 0usize;
    let mut last50: Vec<u8> = Vec::new();
    let mut per_c_ok = vec![0u32; n_class];
    let mut per_c_n = vec![0u32; n_class];

    let mut protos = train_prototypes(&x, &y, &tr2, n_class);
    let total_t0 = Instant::now();
    for (step, &i) in te2.iter().enumerate() {
        let (pred, _) = predict(&x[i], &protos);
        let truth = y[i];
        let ok = pred == truth;
        if ok { correct += 1; per_c_ok[truth] += 1; }
        per_c_n[truth] += 1;
        last50.push(if ok {1} else {0}); if last50.len() > 50 { last50.remove(0); }
        let w50 = last50.iter().map(|&b| b as f32).sum::<f32>() / last50.len() as f32;

        tr2.push(i);
        let rt = Instant::now();
        protos = train_prototypes(&x, &y, &tr2, n_class);
        let rt_us = rt.elapsed().as_micros();

        let cum = correct as f32 / (step + 1) as f32;
        writeln!(csv, "{},{},{},{},{},{:.4},{:.4},{}", step+1, tr2.len(), cnames[truth], cnames[pred], if ok {1} else {0}, cum, w50, rt_us).unwrap();
        if (step+1) % 20 == 0 || step+1 == te2.len() {
            println!("step {:3}/{}  train={:3}  true={:10} pred={:10} {} cum={:.4} w50={:.4} retrain={}μs",
                step+1, te2.len(), tr2.len(), cnames[truth], cnames[pred], if ok {"✓"} else {"✗"}, cum, w50, rt_us);
        }
    }
    let total_ms = total_t0.elapsed().as_millis();

    let final_acc = correct as f32 / te2.len() as f32;
    println!("\n## prequential 最終");
    println!("- 累計精度: {:.4} ({}/{})", final_acc, correct, te2.len());
    println!("- 総処理時間: {} ms ({} μs/step)", total_ms, (total_ms * 1000) / te2.len() as u128);

    println!("\n## prequential 言語別");
    println!("| lang | acc | hits |");
    println!("|------|-----|------|");
    for c in 0..n_class {
        let a = if per_c_n[c] > 0 { per_c_ok[c] as f32 / per_c_n[c] as f32 } else { 0.0 };
        println!("| {} | {:.4} | {}/{} |", cnames[c], a, per_c_ok[c], per_c_n[c]);
    }

    // Markdown サマリ
    let mut md = String::new();
    md.push_str("# E115-XNOR — ビットプロトタイプ + XNOR·popcount 分類\n\n");
    md.push_str("**モデル**:\n");
    md.push_str("- 学習: 各クラス c のプロトタイプ P_c[b] = 1 iff (bit b の majority vote in class c)\n");
    md.push_str("- 予測: pred = argmax_c popcount(NOT(x XOR P_c))  (= 最近傍 Hamming)\n");
    md.push_str("- 純整数演算 (加算 / XOR / popcount のみ), float なし, hyperparam なし\n\n");
    md.push_str(&format!("## 静的 80/20\n\n- 学習時間: {} μs\n- テスト精度: **{:.4}** ({}/{})\n- 学習精度: {:.4} ({}/{})\n\n",
        train_us, te_ok as f32/te.len() as f32, te_ok, te.len(), tr_ok as f32/tr.len() as f32, tr_ok, tr.len()));

    md.push_str("## 混同行列\n\n| true \\ pred |");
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

    md.push_str(&format!("\n## prequential\n\n- 累計精度: **{:.4}** ({}/{})\n- 総処理: {} ms ({} μs/step)\n\n",
        final_acc, correct, te2.len(), total_ms, (total_ms * 1000) / te2.len() as u128));
    md.push_str("| lang | acc | hits |\n|------|-----|------|\n");
    for c in 0..n_class {
        let a = if per_c_n[c] > 0 { per_c_ok[c] as f32 / per_c_n[c] as f32 } else { 0.0 };
        md.push_str(&format!("| {} | {:.4} | {}/{} |\n", cnames[c], a, per_c_ok[c], per_c_n[c]));
    }
    md.push_str("\nCSV: `xnor_prequential.csv`\n");
    fs::write(format!("{OUT_DIR}/xnor.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/xnor.md, xnor_prequential.csv");
    println!("=== E115-XNOR-OUT-END ===");
}
