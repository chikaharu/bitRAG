// E173: 1024bit ブロック可逆コーデック試作 (3 段)
//
// 設計 (E167-E172 の知見統合):
//   ● Stage A — 位置マスク剥離: 各 byte の上位 bit (slot 3 上位 bit) は ASCII で 0 固定。
//                ブロック単位の all-ASCII フラグで「7-bit packed」モードに切替。
//   ● Stage B — digram 残差: E169 で I(X;Y)≈110 mbit/値、特に Rust UI で
//                (Zero,Zero) 18.95% 突出 (インデント反復)。これは byte 列で言えば
//                同一 byte の連続 (空白・改行) を意味する。Run-Length で吸収する。
//   ● Stage C — Spare サイドチャネル: E172 で証明された「slot 3 = Spare ⇔ UTF-8 lead」
//                により Spare マスクは byte 値から決定的に再構成可能 → 圧縮余地ゼロ
//                (= 別ストリーム不要)。本実装ではブロックごとの Spare run-length 統計を
//                サイドチャネル情報として集計・出力する (符号化には寄与しない冗長確認)。
//
// 符号化はブロック単位でモード選択 (encoder が M0/M1/M2 を評価し最小 bit を採用):
//   header = [final:1][used:7][mode:2]
//     mode=00 (M0): 生 8-bit ペイロード
//     mode=01 (M1): 全 ASCII 前提 7-bit packed
//     mode=10 (M2): 全 ASCII 前提 1-bit prefix RLE
//          ・prefix 0 + 7-bit literal
//          ・prefix 1 + 6-bit (run-2) で「直前 byte を (run) 回追加」 (2..65)
//
// 全て整数 / bit 演算のみ (公理 A0)。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::bytes_to_sign2_block;
use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES, FINAL_FLAG, USED_MASK};
use bitrag_core::sign2::{Sign2, Sign2Block, VALUES_PER_BLOCK};

// ─────────────────────────────────────────────────────────────────────
// BitWriter / BitReader (純整数演算)
// ─────────────────────────────────────────────────────────────────────

struct BitWriter { buf: Vec<u8>, bit_len: usize }
impl BitWriter {
    fn new() -> Self { Self { buf: Vec::new(), bit_len: 0 } }
    fn push_bit(&mut self, b: u8) {
        let bi = self.bit_len / 8;
        let bj = self.bit_len % 8;
        if bi >= self.buf.len() { self.buf.push(0); }
        if (b & 1) != 0 { self.buf[bi] |= 1u8 << (7 - bj); }
        self.bit_len += 1;
    }
    fn push_bits(&mut self, v: u64, n: usize) {
        for i in (0..n).rev() { self.push_bit(((v >> i) & 1) as u8); }
    }
    fn into_parts(self) -> (Vec<u8>, usize) { (self.buf, self.bit_len) }
}

struct BitReader<'a> { buf: &'a [u8], bit_pos: usize }
impl<'a> BitReader<'a> {
    fn new(buf: &'a [u8]) -> Self { Self { buf, bit_pos: 0 } }
    fn read_bit(&mut self) -> u8 {
        let bi = self.bit_pos / 8;
        let bj = self.bit_pos % 8;
        let v = (self.buf[bi] >> (7 - bj)) & 1;
        self.bit_pos += 1;
        v
    }
    fn read_bits(&mut self, n: usize) -> u64 {
        let mut v = 0u64;
        for _ in 0..n { v = (v << 1) | self.read_bit() as u64; }
        v
    }
}

// ─────────────────────────────────────────────────────────────────────
// モード別コスト計測 (符号化前に最小 bit を選ぶ)
// ─────────────────────────────────────────────────────────────────────

const HEADER_BITS: usize = 1 + 7 + 2; // final + used + mode

fn cost_m0(used: usize) -> usize { HEADER_BITS + used * 8 }
fn cost_m1(used: usize) -> usize { HEADER_BITS + used * 7 }

/// M2 (RLE) を仮想的に走らせて bit 長を計測。
/// run = 直前 byte の連続回数 (2..=65 を 6-bit で表現)。
fn cost_m2(payload: &[u8]) -> usize {
    let mut bits = HEADER_BITS;
    let mut prev: Option<u8> = None;
    let mut run: usize = 0; // 現在の連続長 (最初の literal を含めずカウント)
    for &b in payload {
        if Some(b) == prev && run < 65 {
            run += 1;
        } else {
            // 累積 run があればフラッシュ
            while run >= 2 {
                let take = run.min(65);
                bits += 1 + 6;
                run -= take;
                // 残りは「新たな literal の前」に追加 run としては扱えない
            }
            // run==1 の場合は単純に literal 2 個と等価なので flush として 1 literal 追加
            if run == 1 {
                bits += 1 + 7;
                run = 0;
            }
            // 新しい literal
            bits += 1 + 7;
            prev = Some(b);
            run = 0;
        }
    }
    // 終端 flush
    while run >= 2 {
        let take = run.min(65);
        bits += 1 + 6;
        run -= take;
    }
    if run == 1 {
        bits += 1 + 7;
    }
    bits
}

fn write_m2(payload: &[u8], w: &mut BitWriter) {
    let mut prev: Option<u8> = None;
    let mut run: usize = 0;
    let flush = |run: &mut usize, w: &mut BitWriter, prev: u8| {
        while *run >= 2 {
            let take = (*run).min(65);
            w.push_bit(1);
            w.push_bits((take - 2) as u64, 6); // 0..63 → run 2..65
            *run -= take;
        }
        if *run == 1 {
            w.push_bit(0);
            w.push_bits(prev as u64, 7);
            *run = 0;
        }
    };
    for &b in payload {
        if Some(b) == prev && run < 65 {
            run += 1;
        } else {
            if let Some(p) = prev { flush(&mut run, w, p); }
            w.push_bit(0);
            w.push_bits(b as u64, 7);
            prev = Some(b);
            run = 0;
        }
    }
    if let Some(p) = prev { flush(&mut run, w, p); }
}

fn read_m2(used: usize, r: &mut BitReader) -> Vec<u8> {
    let mut out = Vec::with_capacity(used);
    let mut prev: Option<u8> = None;
    while out.len() < used {
        let f = r.read_bit();
        if f == 0 {
            let b = r.read_bits(7) as u8;
            out.push(b);
            prev = Some(b);
        } else {
            let take = (r.read_bits(6) as usize) + 2;
            let p = prev.expect("RLE before any literal");
            for _ in 0..take {
                if out.len() >= used { break; }
                out.push(p);
            }
        }
    }
    out
}

// ─────────────────────────────────────────────────────────────────────
// ブロック単体 encode / decode (モード自動選択)
// ─────────────────────────────────────────────────────────────────────

fn encode_block(bytes: &[u8; BLOCK_BYTES]) -> (Vec<u8>, usize, u8) {
    let tag = bytes[BLOCK_BYTES - 1];
    let final_flag = (tag & FINAL_FLAG) != 0;
    let used = (tag & USED_MASK) as usize;
    let payload = &bytes[..used];
    let all_ascii = payload.iter().all(|&b| b < 0x80);

    // 候補コスト
    let c0 = cost_m0(used);
    let (c1, c2) = if all_ascii {
        (cost_m1(used), cost_m2(payload))
    } else {
        (usize::MAX, usize::MAX)
    };
    let mode: u8 = if c1 <= c0 && c1 <= c2 { 1 }
                   else if c2 <= c0 && c2 < c1 { 2 }
                   else { 0 };

    let mut w = BitWriter::new();
    w.push_bit(if final_flag { 1 } else { 0 });
    w.push_bits(used as u64, 7);
    w.push_bits(mode as u64, 2);
    match mode {
        0 => for &b in payload { w.push_bits(b as u64, 8); },
        1 => for &b in payload { w.push_bits(b as u64, 7); },
        2 => write_m2(payload, &mut w),
        _ => unreachable!(),
    }
    let (buf, bits) = w.into_parts();
    (buf, bits, mode)
}

fn decode_block(buf: &[u8]) -> [u8; BLOCK_BYTES] {
    let mut r = BitReader::new(buf);
    let final_flag = r.read_bit() != 0;
    let used = r.read_bits(7) as usize;
    let mode = r.read_bits(2) as u8;
    let mut out = [0u8; BLOCK_BYTES];
    match mode {
        0 => for i in 0..used { out[i] = r.read_bits(8) as u8; },
        1 => for i in 0..used { out[i] = r.read_bits(7) as u8; },
        2 => {
            let bytes = read_m2(used, &mut r);
            for (i, b) in bytes.into_iter().enumerate() { out[i] = b; }
        }
        _ => panic!("bad mode {}", mode),
    }
    out[BLOCK_BYTES - 1] = (if final_flag { FINAL_FLAG } else { 0 }) | (used as u8);
    out
}

// ─────────────────────────────────────────────────────────────────────
// Stage C: Spare サイドチャネル統計
// ─────────────────────────────────────────────────────────────────────

fn spare_run_hist(blk: &Sign2Block, hist: &mut [u64; 18]) {
    let mut run = 0usize;
    for i in 0..VALUES_PER_BLOCK {
        if matches!(blk.get(i), Sign2::Spare) {
            run += 1;
        } else if run > 0 {
            hist[run.min(17)] += 1;
            run = 0;
        }
    }
    if run > 0 { hist[run.min(17)] += 1; }
}

// ─────────────────────────────────────────────────────────────────────
// 集計
// ─────────────────────────────────────────────────────────────────────

fn token_to_bytes(t: &Nibble4Token) -> [u8; BLOCK_BYTES] {
    let mut buf = [0u8; BLOCK_BYTES];
    for i in 0..16 {
        let w = t.0[i];
        for j in 0..8 {
            buf[i * 8 + j] = ((w >> (56 - j * 8)) & 0xff) as u8;
        }
    }
    buf
}

fn collect_files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = fs::read_dir(dir) {
        for ent in read.flatten() {
            let p = ent.path();
            if p.is_file() {
                let take = exts.is_empty()
                    || p.extension().and_then(|e| e.to_str()).map(|e| exts.contains(&e)).unwrap_or(false);
                if take { out.push(p); }
            }
        }
    }
    out.sort();
    out
}

fn read_text(p: &Path) -> String {
    let raw = fs::read(p).unwrap_or_default();
    match std::str::from_utf8(&raw) {
        Ok(t) => t.to_string(),
        Err(_) => String::from_utf8_lossy(&raw).into_owned(),
    }
}

#[derive(Default)]
struct Stat {
    blocks: u64,
    raw_bits: u64,
    enc_bits: u64,
    rt_ok: u64,
    rt_fail: u64,
    mode_count: [u64; 3],
    spare_run_hist: [u64; 18],
}

impl Stat {
    fn add(&mut self, o: &Stat) {
        self.blocks += o.blocks;
        self.raw_bits += o.raw_bits;
        self.enc_bits += o.enc_bits;
        self.rt_ok += o.rt_ok;
        self.rt_fail += o.rt_fail;
        for i in 0..3 { self.mode_count[i] += o.mode_count[i]; }
        for i in 0..18 { self.spare_run_hist[i] += o.spare_run_hist[i]; }
    }
}

fn analyse(label: &str, files: &[PathBuf]) -> Stat {
    println!("─── {} ({} files) ───", label, files.len());
    let mut s = Stat::default();
    for f in files {
        let text = read_text(f);
        let toks = encode(&text);
        for tok in &toks {
            let bytes = token_to_bytes(tok);
            s.blocks += 1;
            s.raw_bits += (BLOCK_BYTES * 8) as u64;
            let (buf, bits, mode) = encode_block(&bytes);
            s.enc_bits += bits as u64;
            s.mode_count[mode as usize] += 1;
            // round-trip
            if decode_block(&buf) == bytes { s.rt_ok += 1; }
            else {
                s.rt_fail += 1;
                if s.rt_fail <= 3 {
                    eprintln!("  ROUND-TRIP FAIL: file={:?} block#={} mode={}",
                              f.file_name(), s.blocks, mode);
                }
            }
            // Stage C: Spare サイドチャネル統計
            let blk = bytes_to_sign2_block(&bytes);
            spare_run_hist(&blk, &mut s.spare_run_hist);
        }
    }
    if s.blocks == 0 { println!("  (空)"); return s; }
    let saved = (s.raw_bits as i64) - (s.enc_bits as i64);
    let r = if s.raw_bits > 0 { (saved * 1000) / s.raw_bits as i64 } else { 0 };
    println!("  blocks       = {}", s.blocks);
    println!("  raw_bits     = {} ({} byte)", s.raw_bits, s.raw_bits / 8);
    println!("  encoded_bits = {} ({} byte)", s.enc_bits, (s.enc_bits + 7) / 8);
    println!("  saved        = {} bit  ({}.{}% 圧縮)", saved, r / 10, r.abs() % 10);
    let total = s.blocks.max(1);
    println!(
        "  モード採択: M0(raw)={} ({}.{:02}%) / M1(7bit)={} ({}.{:02}%) / M2(RLE)={} ({}.{:02}%)",
        s.mode_count[0], (s.mode_count[0] * 10000 / total) / 100, (s.mode_count[0] * 10000 / total) % 100,
        s.mode_count[1], (s.mode_count[1] * 10000 / total) / 100, (s.mode_count[1] * 10000 / total) % 100,
        s.mode_count[2], (s.mode_count[2] * 10000 / total) / 100, (s.mode_count[2] * 10000 / total) % 100,
    );
    println!("  round-trip:  OK = {} / FAIL = {}", s.rt_ok, s.rt_fail);
    println!("  ▼ Stage C (Spare サイドチャネル run-length, 集計のみ非圧縮):");
    let runs_total: u64 = s.spare_run_hist.iter().sum::<u64>().max(1);
    for len in 1..=17 {
        if s.spare_run_hist[len] == 0 { continue; }
        let pct = (s.spare_run_hist[len] * 10000) / runs_total;
        let lbl = if len == 17 { ">=17".to_string() } else { format!("{}", len) };
        println!("    len={:>4}: {:>9} ({}.{:02}%)",
                 lbl, s.spare_run_hist[len], pct / 100, pct % 100);
    }
    s
}

fn run_self_tests() -> bool {
    // 1) 空ブロック
    let toks = encode("");
    let b0 = token_to_bytes(&toks[0]);
    let (buf, _, _) = encode_block(&b0);
    if decode_block(&buf) != b0 { eprintln!("self-test FAIL: empty"); return false; }

    // 2) ASCII 反復 ('a' x 127): M2 で大きく圧縮されるはず
    let s: String = std::iter::repeat('a').take(127).collect();
    let toks = encode(&s);
    let b1 = token_to_bytes(&toks[0]);
    let (buf, bits, mode) = encode_block(&b1);
    if decode_block(&buf) != b1 { eprintln!("self-test FAIL: ASCII repeat"); return false; }
    println!("  self-test 'a'x127 → mode={} bits={} (raw 1024)", mode, bits);

    // 3) UTF-8 多バイト混在
    let s = "AB🦀CD漢字EF";
    let toks = encode(s);
    for tok in &toks {
        let b = token_to_bytes(tok);
        let (buf, _, _) = encode_block(&b);
        if decode_block(&buf) != b { eprintln!("self-test FAIL: mixed UTF-8"); return false; }
    }

    // 4) 0xFF dense (非 ASCII 極端) — used=50
    let used4 = 50usize;
    let mut b4 = [0u8; BLOCK_BYTES];
    for i in 0..used4 { b4[i] = 0xFF; }
    b4[BLOCK_BYTES - 1] = FINAL_FLAG | (used4 as u8);
    let (buf, _, mode) = encode_block(&b4);
    if decode_block(&buf) != b4 {
        eprintln!("self-test FAIL: 0xFF dense (mode={})", mode);
        return false;
    }

    // 5) 多様な ASCII (反復なし) で M1 が選ばれるか
    let mut b5 = [0u8; BLOCK_BYTES];
    for i in 0..120 { b5[i] = (0x20 + (i as u8 % 90)) & 0x7F; }
    b5[BLOCK_BYTES - 1] = FINAL_FLAG | 120;
    let (buf, _, mode5) = encode_block(&b5);
    if decode_block(&buf) != b5 { eprintln!("self-test FAIL: diverse ASCII"); return false; }
    println!("  self-test diverse ASCII → mode={}", mode5);

    println!("  self-tests: 5/5 PASS");
    true
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E173-OUT-START 1024bit ブロック可逆コーデック (3 段) ===");
    if !run_self_tests() {
        println!("=== E173-OUT-END (self-test FAIL) ===");
        return ExitCode::from(1);
    }

    let s1 = analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    let s2 = analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    let s3 = analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );

    let mut t = Stat::default();
    t.add(&s1); t.add(&s2); t.add(&s3);
    println!("══════ 集計 (3 コーパス合算) ══════");
    let saved = (t.raw_bits as i64) - (t.enc_bits as i64);
    let r = if t.raw_bits > 0 { (saved * 1000) / t.raw_bits as i64 } else { 0 };
    println!("  blocks={}, raw={}, enc={}, saved={} ({}.{}% 圧縮)",
             t.blocks, t.raw_bits, t.enc_bits, saved, r / 10, r.abs() % 10);
    let total = t.blocks.max(1);
    println!("  モード合算採択: M0={} M1={} M2={}",
             t.mode_count[0], t.mode_count[1], t.mode_count[2]);
    println!("  M0={}% M1={}% M2={}%",
             (t.mode_count[0] * 100 / total),
             (t.mode_count[1] * 100 / total),
             (t.mode_count[2] * 100 / total));
    println!("  round-trip: OK={} FAIL={}", t.rt_ok, t.rt_fail);
    println!("  [E169 理論上限 5.6% との比較] 実測 {}.{}% (差 {:+}.{} pt)",
             r / 10, r.abs() % 10,
             (r - 56) / 10, (r - 56).abs() % 10);
    println!("=== E173-OUT-END ===");

    if t.rt_fail == 0 && t.blocks > 0 { ExitCode::from(0) } else { ExitCode::from(1) }
}
