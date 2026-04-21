// E173: 1024bit ブロック可逆コーデック試作
//
// 背景:
//   E167-E171 で「入力には意味的圧縮が含まれる」ことを 4 視点で示した。
//   特に以下の観察を直接利用する:
//     ・E168 ASCII 高位 bit 領域 (各 byte の上位 bit ペア) は ASCII バイトで {Zero, Plus} 固定
//     ・E172 (姉妹実験) byte の最上位 bit = 0 ⇔ ASCII という構造的不変子
//     ・nibble4 タグ byte (byte 127) は固定パターン
//
// コーデック構成 (3 段、全て整数 / bit 演算):
//   (a) ブロック ASCII 純化フラグ (1 bit)
//       payload byte 0..used が全て ASCII (上位 bit = 0) なら 1。
//       1 のとき payload を 7bit packed で送出 (byte あたり 1 bit 節約)。
//       0 のとき payload はそのまま 8bit。
//   (b) used フィールド先送り (7 bit) + final flag (1 bit) で「未使用末尾」を切り詰め
//   (c) Spare サイドチャネル: タグ byte は (a)(b) で完全復元できるため別ストリーム不要。
//       (Spare run-length は将来拡張余地として README に残す。)
//
// 可逆性: encode_block → decode_block で [u8;128] が完全一致することを 6044 ブロック全件で確認。
// 圧縮率 = (元 bit) / (圧縮後 bit) ではなく「節約 bit / 元 bit」を千分率で報告。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES, FINAL_FLAG, USED_MASK};

// ─────────────────────────────────────────────────────────────────────
// BitWriter / BitReader (純整数演算)
// ─────────────────────────────────────────────────────────────────────

struct BitWriter {
    buf: Vec<u8>,
    bit_len: usize, // 書き込み済みビット数
}

impl BitWriter {
    fn new() -> Self {
        Self { buf: Vec::new(), bit_len: 0 }
    }

    fn push_bit(&mut self, b: u8) {
        let byte_idx = self.bit_len / 8;
        let bit_idx = self.bit_len % 8;
        if byte_idx >= self.buf.len() {
            self.buf.push(0);
        }
        if (b & 1) != 0 {
            self.buf[byte_idx] |= 1u8 << (7 - bit_idx);
        }
        self.bit_len += 1;
    }

    fn push_bits(&mut self, value: u64, n: usize) {
        // MSB first
        for i in (0..n).rev() {
            self.push_bit(((value >> i) & 1) as u8);
        }
    }

    fn into_parts(self) -> (Vec<u8>, usize) {
        (self.buf, self.bit_len)
    }
}

struct BitReader<'a> {
    buf: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, bit_pos: 0 }
    }

    fn read_bit(&mut self) -> u8 {
        let byte_idx = self.bit_pos / 8;
        let bit_idx = self.bit_pos % 8;
        let v = (self.buf[byte_idx] >> (7 - bit_idx)) & 1;
        self.bit_pos += 1;
        v
    }

    fn read_bits(&mut self, n: usize) -> u64 {
        let mut v = 0u64;
        for _ in 0..n {
            v = (v << 1) | self.read_bit() as u64;
        }
        v
    }
}

// ─────────────────────────────────────────────────────────────────────
// ブロック単体コーデック
// ─────────────────────────────────────────────────────────────────────

/// 単一ブロック (128 byte) を圧縮ビット列に変換し、ビット数を返す。
fn encode_block(bytes: &[u8; BLOCK_BYTES]) -> (Vec<u8>, usize) {
    let tag = bytes[BLOCK_BYTES - 1];
    let final_flag = (tag & FINAL_FLAG) != 0;
    let used = (tag & USED_MASK) as usize;

    let mut w = BitWriter::new();
    // [final:1][used:7]
    w.push_bit(if final_flag { 1 } else { 0 });
    w.push_bits(used as u64, 7);

    // payload byte 0..used を見て all-ASCII 判定
    let payload = &bytes[..used];
    let all_ascii = payload.iter().all(|&b| b < 0x80);
    w.push_bit(if all_ascii { 1 } else { 0 });

    if all_ascii {
        for &b in payload {
            w.push_bits(b as u64, 7);
        }
    } else {
        for &b in payload {
            w.push_bits(b as u64, 8);
        }
    }
    w.into_parts()
}

/// 圧縮ビット列から [u8;128] を完全復元。
fn decode_block(buf: &[u8]) -> [u8; BLOCK_BYTES] {
    let mut r = BitReader::new(buf);
    let final_flag = r.read_bit() != 0;
    let used = r.read_bits(7) as usize;
    let all_ascii = r.read_bit() != 0;

    let mut out = [0u8; BLOCK_BYTES];
    for i in 0..used {
        out[i] = if all_ascii {
            r.read_bits(7) as u8
        } else {
            r.read_bits(8) as u8
        };
    }
    let tag = (if final_flag { FINAL_FLAG } else { 0 }) | (used as u8);
    out[BLOCK_BYTES - 1] = tag;
    out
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
                if take {
                    out.push(p);
                }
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

struct Stat {
    blocks: u64,
    raw_bits: u64,
    enc_bits: u64,
    rt_ok: u64,
    rt_fail: u64,
    ascii_blocks: u64,
    final_blocks: u64,
}

impl Stat {
    fn new() -> Self {
        Self { blocks: 0, raw_bits: 0, enc_bits: 0, rt_ok: 0, rt_fail: 0, ascii_blocks: 0, final_blocks: 0 }
    }
    fn add(&mut self, other: &Stat) {
        self.blocks += other.blocks;
        self.raw_bits += other.raw_bits;
        self.enc_bits += other.enc_bits;
        self.rt_ok += other.rt_ok;
        self.rt_fail += other.rt_fail;
        self.ascii_blocks += other.ascii_blocks;
        self.final_blocks += other.final_blocks;
    }
}

fn analyse(label: &str, files: &[PathBuf]) -> Stat {
    println!("─── {} ({} files) ───", label, files.len());
    let mut s = Stat::new();

    for f in files {
        let text = read_text(f);
        let toks = encode(&text);
        for tok in &toks {
            let bytes = token_to_bytes(tok);
            s.blocks += 1;
            s.raw_bits += (BLOCK_BYTES * 8) as u64;
            let (buf, bits) = encode_block(&bytes);
            s.enc_bits += bits as u64;

            // タグ判定
            let tag = bytes[BLOCK_BYTES - 1];
            let used = (tag & USED_MASK) as usize;
            let payload_all_ascii = bytes[..used].iter().all(|&b| b < 0x80);
            if payload_all_ascii {
                s.ascii_blocks += 1;
            }
            if (tag & FINAL_FLAG) != 0 {
                s.final_blocks += 1;
            }

            // round-trip
            let back = decode_block(&buf);
            if back == bytes {
                s.rt_ok += 1;
            } else {
                s.rt_fail += 1;
                if s.rt_fail <= 3 {
                    eprintln!(
                        "  ROUND-TRIP FAIL: file={:?} block#={} tag=0x{:02x}",
                        f.file_name(), s.blocks, tag
                    );
                }
            }
        }
    }

    if s.blocks == 0 {
        println!("  (空)");
        return s;
    }
    let saved = (s.raw_bits as i64) - (s.enc_bits as i64);
    let ratio_per_mille = if s.raw_bits > 0 { (saved * 1000) / s.raw_bits as i64 } else { 0 };
    let ascii_pct = (s.ascii_blocks * 10000) / s.blocks;
    let final_pct = (s.final_blocks * 10000) / s.blocks;

    println!("  blocks       = {}", s.blocks);
    println!("  raw_bits     = {} ({} byte)", s.raw_bits, s.raw_bits / 8);
    println!("  encoded_bits = {} ({} byte)", s.enc_bits, (s.enc_bits + 7) / 8);
    println!(
        "  saved        = {} bit  ({}.{}% 圧縮)",
        saved, ratio_per_mille / 10, ratio_per_mille.abs() % 10
    );
    println!(
        "  全 ASCII ブロック = {} ({}.{:02}%) / 終端 ブロック = {} ({}.{:02}%)",
        s.ascii_blocks, ascii_pct / 100, ascii_pct % 100,
        s.final_blocks, final_pct / 100, final_pct % 100
    );
    println!("  round-trip:  OK = {} / FAIL = {}", s.rt_ok, s.rt_fail);
    s
}

fn run_self_tests() -> bool {
    // 1) 空入力
    let toks = encode("");
    let b0 = token_to_bytes(&toks[0]);
    let (buf, _bits) = encode_block(&b0);
    let back = decode_block(&buf);
    if back != b0 {
        eprintln!("self-test FAIL: empty");
        return false;
    }

    // 2) ASCII フル
    let s: String = std::iter::repeat('a').take(127).collect();
    let toks = encode(&s);
    let b1 = token_to_bytes(&toks[0]);
    let (buf, _) = encode_block(&b1);
    if decode_block(&buf) != b1 {
        eprintln!("self-test FAIL: ASCII full");
        return false;
    }

    // 3) UTF-8 多バイト混在
    let s = "AB🦀CD漢字EF";
    let toks = encode(s);
    for tok in &toks {
        let b = token_to_bytes(tok);
        let (buf, _) = encode_block(&b);
        if decode_block(&buf) != b {
            eprintln!("self-test FAIL: mixed UTF-8");
            return false;
        }
    }

    // 4) 0xFF を used 範囲だけ詰めた非 ASCII 極端ブロック
    //    nibble4 不変条件: bytes[used..127] = 0, bytes[127] = tag
    let used4 = 50usize;
    let mut b4 = [0u8; BLOCK_BYTES];
    for i in 0..used4 { b4[i] = 0xFF; }
    b4[BLOCK_BYTES - 1] = FINAL_FLAG | (used4 as u8);
    let (buf, _) = encode_block(&b4);
    if decode_block(&buf) != b4 {
        eprintln!("self-test FAIL: 0xFF dense (used={})", used4);
        return false;
    }

    println!("  self-tests: 4/4 PASS");
    true
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E173-OUT-START 1024bit ブロック可逆コーデック試作 ===");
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

    let mut total = Stat::new();
    total.add(&s1);
    total.add(&s2);
    total.add(&s3);
    println!("══════ 集計 (3 コーパス合算) ══════");
    let saved = (total.raw_bits as i64) - (total.enc_bits as i64);
    let r = if total.raw_bits > 0 { (saved * 1000) / total.raw_bits as i64 } else { 0 };
    println!("  blocks       = {}", total.blocks);
    println!("  raw_bits     = {}", total.raw_bits);
    println!("  encoded_bits = {}", total.enc_bits);
    println!(
        "  saved        = {} bit  ({}.{}% 圧縮)  [E169 理論上限 5.6% との比較]",
        saved, r / 10, r.abs() % 10
    );
    println!("  round-trip:  OK = {} / FAIL = {}", total.rt_ok, total.rt_fail);
    println!("=== E173-OUT-END ===");

    if total.rt_fail == 0 && total.blocks > 0 {
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    }
}
