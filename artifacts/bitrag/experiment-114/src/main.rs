/// E114: インクリメンタルトークナイザ + n=4 token窓 + 1024bit + {2,3,4,5}-bit-gram
///
/// 特徴:
///   1. インクリメンタル tokenizer: 文字を 1 char ずつ供給して状態遷移
///   2. token 窓は 4 個 (リングバッファ) → ngram_hash → 1024 bit に OR
///   3. 完成した 1024-bit bitset 上で k=2,3,4,5 の bit-gram ヒストグラム生成
///      (k-bit 値が 2^k = 4/8/16/32 種類 → ヒストグラム = 1024-(k-1) サンプル)
///
/// 入力:  artifacts/bitrag/experiment-114/dataset/batch_1/*.rs (999 件)
/// 出力:  artifacts/bitrag/experiment-114/results/{summary.md, hist.csv}

use std::fs;
use std::time::Instant;

const NW: usize = 16;            // u64 16個 = 1024 bit
const NBITS: usize = NW * 64;    // 1024
const N_GRAM: usize = 4;         // token 窓
const DATASET: &str = "artifacts/bitrag/experiment-114/dataset/batch_1";
const OUT_DIR: &str = "artifacts/bitrag/experiment-114/results";

// ───────────────────────────── インクリメンタルトークナイザ
#[derive(PartialEq)]
enum TokState { Start, Ident, Num, NewlineSeen }

struct IncTokenizer {
    buf: String,
    state: TokState,
}

impl IncTokenizer {
    fn new() -> Self { Self { buf: String::new(), state: TokState::Start } }

    /// 文字を 1 つ供給。token が完成したら Some(token) を返す。
    fn feed(&mut self, c: char) -> Vec<String> {
        let mut emit = Vec::new();
        match self.state {
            TokState::Start => self.handle(c, &mut emit),
            TokState::Ident => {
                if c.is_alphanumeric() || c == '_' { self.buf.push(c); }
                else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
            TokState::Num => {
                if c.is_ascii_digit() || c == '.' { self.buf.push(c); }
                else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
            TokState::NewlineSeen => {
                if c.is_whitespace() { /* 連続空白は集約 */ }
                else { emit.push("\n".into()); self.state = TokState::Start; self.handle(c, &mut emit); }
            }
        }
        emit
    }

    fn handle(&mut self, c: char, _emit: &mut Vec<String>) {
        if c == '\n' || (c.is_whitespace() && self.state == TokState::Start) {
            // 改行 or 空白
            if c == '\n' { self.state = TokState::NewlineSeen; }
        } else if c.is_alphabetic() || c == '_' {
            self.buf.push(c); self.state = TokState::Ident;
        } else if c.is_ascii_digit() {
            self.buf.push(c); self.state = TokState::Num;
        } else {
            // 1 文字記号は即時 emit
            _emit.push(c.to_string());
        }
    }

    fn flush(&mut self) -> Vec<String> {
        let mut emit = Vec::new();
        if !self.buf.is_empty() { emit.push(std::mem::take(&mut self.buf)); }
        if matches!(self.state, TokState::NewlineSeen) { emit.push("\n".into()); }
        self.state = TokState::Start;
        emit
    }
}

// ───────────────────────────── 1024-bit bitset 構築 (token 窓 = リングバッファ)
fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

fn build_bitset_incremental(src: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let mut tok = IncTokenizer::new();
    let mut window: [Option<String>; N_GRAM] = Default::default();
    let mut wlen = 0usize;
    let mut widx = 0usize;

    let mut consume = |t: String, bs: &mut [u64; NW], window: &mut [Option<String>; N_GRAM], wlen: &mut usize, widx: &mut usize| {
        window[*widx] = Some(t);
        *widx = (*widx + 1) % N_GRAM;
        if *wlen < N_GRAM { *wlen += 1; }
        if *wlen == N_GRAM {
            // ハッシュ用バッファ
            let mut buf = Vec::new();
            for i in 0..N_GRAM {
                let idx = (*widx + i) % N_GRAM;
                if let Some(s) = &window[idx] { buf.extend_from_slice(s.as_bytes()); buf.push(0); }
            }
            let bit = (fnv64(&buf) as usize) % NBITS;
            bs[bit/64] |= 1u64 << (bit%64);
        }
    };

    for c in src.chars() {
        for t in tok.feed(c) { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); }
    }
    for t in tok.flush() { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); }
    bs
}

// ───────────────────────────── k-bit-gram ヒストグラム (k=2,3,4,5)
/// 1024-bit bitset を 1024 bit シーケンスとして見て、k-bit 窓を slide。
/// 戻り値: 長さ 2^k のヒストグラム
fn bitgram_hist(bs: &[u64; NW], k: u32) -> Vec<u32> {
    let mut hist = vec![0u32; 1usize << k];
    let mask = (1u64 << k) - 1;
    // bit を線形化 (LSB→MSB)
    let mut win: u64 = 0;
    let mut filled = 0u32;
    for w in 0..NW {
        let word = bs[w];
        for j in 0..64 {
            let bit = (word >> j) & 1;
            win = ((win << 1) | bit) & ((1u64 << k) - 1);
            filled += 1;
            if filled >= k {
                hist[(win & mask) as usize] += 1;
            }
        }
    }
    hist
}

// ───────────────────────────── popcount
fn popcount(bs: &[u64; NW]) -> u32 { bs.iter().map(|w| w.count_ones()).sum() }

// ───────────────────────────── メイン
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E114-OUT-START ===");
    println!("# E114 インクリメンタル tokenizer × n=4 × 1024-bit × {{2,3,4,5}}-bit-gram\n");

    // ファイル収集
    let mut paths: Vec<_> = fs::read_dir(DATASET).unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|s| s == "rs").unwrap_or(false))
        .collect();
    paths.sort();
    let n_files = paths.len();
    println!("入力: {} 件 ({DATASET})", n_files);

    let t0 = Instant::now();

    // 各ファイル → bitset → 4 種ヒストグラム
    let mut total_pop = 0u64;
    let mut total_chars = 0u64;
    // 平均ヒストグラム (各 k で集計)
    let mut sum_hist: [Vec<u64>; 4] = [
        vec![0u64; 4], vec![0u64; 8], vec![0u64; 16], vec![0u64; 32],
    ];
    // CSV 用の per-file 行
    let mut csv_rows: Vec<String> = Vec::new();
    csv_rows.push(format!("file,chars,popcount,{}",
        ["k2","k3","k4","k5"].iter().enumerate()
            .flat_map(|(i,_)| (0..(1<<(i+2))).map(move |j| format!("k{}_{}", i+2, j)))
            .collect::<Vec<_>>().join(",")));

    for (i, path) in paths.iter().enumerate() {
        let src = match fs::read_to_string(path) { Ok(s) => s, Err(_) => continue };
        total_chars += src.len() as u64;

        let bs = build_bitset_incremental(&src);
        let pop = popcount(&bs);
        total_pop += pop as u64;

        let h2 = bitgram_hist(&bs, 2);
        let h3 = bitgram_hist(&bs, 3);
        let h4 = bitgram_hist(&bs, 4);
        let h5 = bitgram_hist(&bs, 5);

        for j in 0..4  { sum_hist[0][j] += h2[j] as u64; }
        for j in 0..8  { sum_hist[1][j] += h3[j] as u64; }
        for j in 0..16 { sum_hist[2][j] += h4[j] as u64; }
        for j in 0..32 { sum_hist[3][j] += h5[j] as u64; }

        let name = path.file_name().unwrap().to_string_lossy();
        let mut row = format!("{},{},{}", name, src.len(), pop);
        for v in &h2 { row.push_str(&format!(",{}", v)); }
        for v in &h3 { row.push_str(&format!(",{}", v)); }
        for v in &h4 { row.push_str(&format!(",{}", v)); }
        for v in &h5 { row.push_str(&format!(",{}", v)); }
        csv_rows.push(row);

        if (i+1) % 100 == 0 {
            let dt = t0.elapsed().as_secs_f64();
            println!("  [{:>4}/{}] elapsed={:.2}s rate={:.0}/s avg_pop={:.1}",
                i+1, n_files, dt, (i+1) as f64 / dt, total_pop as f64 / (i+1) as f64);
        }
    }
    let elapsed = t0.elapsed().as_secs_f64();

    println!("\n## 結果総括");
    println!("| 指標 | 値 |");
    println!("|------|-----|");
    println!("| 処理ファイル数 | {} |", n_files);
    println!("| 総文字数 | {} |", total_chars);
    println!("| 平均文字/ファイル | {:.0} |", total_chars as f64 / n_files as f64);
    println!("| 平均 popcount(/1024bit) | {:.1} ({:.1}%) |",
        total_pop as f64 / n_files as f64,
        100.0 * total_pop as f64 / (n_files as f64 * NBITS as f64));
    println!("| 経過 | {:.2} s |", elapsed);
    println!("| スループット | {:.0} 件/s, {:.1} MB/s |",
        n_files as f64 / elapsed,
        (total_chars as f64 / 1_048_576.0) / elapsed);

    println!("\n## 平均 bit-gram 分布 (上位 5 パターンのみ表示)");
    for (idx, k) in [2u32, 3, 4, 5].iter().enumerate() {
        let h = &sum_hist[idx];
        let total: u64 = h.iter().sum();
        let mut ranked: Vec<(usize, u64)> = h.iter().enumerate().map(|(i,&v)|(i,v)).collect();
        ranked.sort_by(|a,b| b.1.cmp(&a.1));
        print!("  k={}: total={} ", k, total);
        for (pat, cnt) in ranked.iter().take(5) {
            print!(" {:0width$b}({:.1}%)", pat, 100.0 * *cnt as f64 / total as f64, width = *k as usize);
        }
        println!();
    }

    fs::write(format!("{OUT_DIR}/hist.csv"), csv_rows.join("\n")).unwrap();

    let mut md = String::new();
    md.push_str("# E114 インクリメンタル tokenizer × n=4 × 1024-bit × {2,3,4,5}-bit-gram\n\n");
    md.push_str(&format!("- 処理 {} 件 / {:.2} s ({:.0} 件/s)\n", n_files, elapsed, n_files as f64 / elapsed));
    md.push_str(&format!("- 平均 popcount = {:.1} / 1024 ({:.1}% 占有)\n",
        total_pop as f64 / n_files as f64,
        100.0 * total_pop as f64 / (n_files as f64 * NBITS as f64)));
    md.push_str(&format!("- 出力: hist.csv ({} 行 × {} 列)\n", csv_rows.len(), 4 + 4 + 8 + 16 + 32));
    md.push_str("\n## bit-gram 平均分布 (上位 5)\n\n");
    for (idx, k) in [2u32, 3, 4, 5].iter().enumerate() {
        let h = &sum_hist[idx];
        let total: u64 = h.iter().sum();
        md.push_str(&format!("**k={}** (total={}):\n", k, total));
        let mut ranked: Vec<(usize, u64)> = h.iter().enumerate().map(|(i,&v)|(i,v)).collect();
        ranked.sort_by(|a,b| b.1.cmp(&a.1));
        for (pat, cnt) in ranked.iter().take(5) {
            md.push_str(&format!("- `{:0width$b}` : {} ({:.2}%)\n",
                pat, cnt, 100.0 * *cnt as f64 / total as f64, width = *k as usize));
        }
        md.push('\n');
    }
    fs::write(format!("{OUT_DIR}/summary.md"), md).unwrap();
    println!("\n保存: {OUT_DIR}/{{summary.md, hist.csv}}");
    println!("=== E114-OUT-END ===");
}
