// E139: Tagged Packed Bloom — 1 byte に 6 法律 + 重複度を詰める
//
// 動機: 個別 bloom 6 個 (48 KB) を 1 つの packed bloom (8 KB) に圧縮し、
//      1 byte あたりの「答えられる問いの数」を 6 倍にする。
//
// セル設計 (1 byte = 8 bit):
//   bit 0..5: 各法律 (憲/民/商/刑/民訴/刑訴) のメンバーシップ
//   bit 6..7: popcount(bit 0..5) を 2 bit で粗量子化 (0/1-2/3-4/5-6)
//
// → 1 lookup で「どの法律にあるか」「いくつの法律に出るか」が同時に分かる

use std::collections::HashSet;
use std::fs;

const N: usize = 4;
const PACKED_BYTES: usize = 8192; // 65536 cells / 8 = 8 KB
const PACKED_CELLS: usize = PACKED_BYTES; // 1 cell = 1 byte
const NUM_LAWS: usize = 6;
const LAW_MASK: u8 = 0b00111111;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

type Packed = Box<[u8; PACKED_BYTES]>;

fn build_packed(laws_chars: &[(&str, &str, Vec<char>)]) -> Packed {
    let mut p: Packed = Box::new([0u8; PACKED_BYTES]);
    // Stage 1: メンバーシップ bit を立てる
    for (law_id, (_, _, chars)) in laws_chars.iter().enumerate() {
        let bit = 1u8 << law_id;
        if chars.len() < N { continue; }
        for i in 0..=chars.len() - N {
            let h = nhm_u16(&chars[i..i + N]);
            let cell = (h as usize) % PACKED_CELLS;
            p[cell] |= bit;
        }
    }
    // Stage 2: 各セルの popcount(law bits) を bit 6..7 に量子化埋め込み
    //   pc=0     → 00 (法律外)
    //   pc=1-2   → 01
    //   pc=3-4   → 10
    //   pc=5-6   → 11 (汎用語)
    for cell in p.iter_mut() {
        let pc = (*cell & LAW_MASK).count_ones();
        let q: u8 = match pc {
            0 => 0b00,
            1..=2 => 0b01,
            3..=4 => 0b10,
            _ => 0b11,
        };
        *cell = (*cell & LAW_MASK) | (q << 6);
    }
    p
}

fn count_law(p: &Packed, law_id: usize) -> u32 {
    let mask = 1u8 << law_id;
    p.iter().filter(|c| **c & mask != 0).count() as u32
}

fn count_and(p: &Packed, a: usize, b: usize) -> u32 {
    let mask = (1u8 << a) | (1u8 << b);
    p.iter().filter(|c| **c & mask == mask).count() as u32
}

fn count_or(p: &Packed, a: usize, b: usize) -> u32 {
    let mask = (1u8 << a) | (1u8 << b);
    p.iter().filter(|c| **c & mask != 0).count() as u32
}

fn count_nor_all(p: &Packed) -> u32 {
    p.iter().filter(|c| **c & LAW_MASK == 0).count() as u32
}

fn count_and_all(p: &Packed) -> u32 {
    p.iter().filter(|c| **c & LAW_MASK == LAW_MASK).count() as u32
}

fn count_or_all(p: &Packed) -> u32 {
    p.iter().filter(|c| **c & LAW_MASK != 0).count() as u32
}

// 量子化 popcount 値で「何法律に出る hash か」を即答
fn count_by_quant(p: &Packed) -> [u32; 4] {
    let mut counts = [0u32; 4];
    for c in p.iter() {
        let q = (*c >> 6) as usize;
        counts[q] += 1;
    }
    counts
}

// クエリ: 主文 hash 列について「最も近い法律」を packed 1 つから判定
fn query_law_membership(p: &Packed, query: &str) -> [u32; NUM_LAWS] {
    let chars: Vec<char> = query.chars().collect();
    let mut hits = [0u32; NUM_LAWS];
    if chars.len() < N { return hits; }
    for i in 0..=chars.len() - N {
        let h = nhm_u16(&chars[i..i + N]);
        let cell = p[(h as usize) % PACKED_CELLS];
        for k in 0..NUM_LAWS {
            if cell & (1u8 << k) != 0 {
                hits[k] += 1;
            }
        }
    }
    hits
}

fn main() {
    println!("=== E139-OUT-START Tagged Packed Bloom (情報密度 6 倍) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    let mut data: Vec<(&str, &str, Vec<char>)> = Vec::new();
    let mut total_chars = 0usize;
    for (id, label) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        let chars: Vec<char> = text.chars().collect();
        total_chars += chars.len();
        data.push((*id, *label, chars));
    }

    // 個別 bloom (E135 互換) を作って真値とする
    let mut indiv_blooms: Vec<HashSet<u16>> = Vec::new();
    for (_, _, chars) in &data {
        let mut s = HashSet::new();
        for i in 0..=chars.len().saturating_sub(N) {
            s.insert(nhm_u16(&chars[i..i + N]));
        }
        indiv_blooms.push(s);
    }
    let indiv_total_bytes = indiv_blooms.iter().map(|s| s.len() * 2).sum::<usize>();

    // Packed 構築
    let packed = build_packed(&data);

    // ─── サイズ比較 ───
    println!("─── サイズ比較 ───");
    println!("  個別 HashSet<u16> × 6 法律 = {:>8} byte (E135/E136 比較対象)", indiv_total_bytes);
    println!("  個別 Bloom 8KB × 6 法律    = {:>8} byte (E138 比較対象)", 8192 * 6);
    println!("  Tagged Packed Bloom 1 個   = {:>8} byte ★ {:.2}× 圧縮", PACKED_BYTES, (8192 * 6) as f64 / PACKED_BYTES as f64);
    println!();

    // ─── 各法律の hash 数 (個別 vs packed 集計) ───
    println!("─── 各法律のメンバーシップ count: 個別 (真値) vs Packed (衝突あり) ───");
    println!("{:<8} | {:>8} | {:>8} | {:>9} | {:>7}", "法律", "個別", "Packed", "差", "誤差%");
    println!("{}", "─".repeat(60));
    for (i, (_, label, _)) in data.iter().enumerate() {
        let true_count = indiv_blooms[i].len() as u32;
        let packed_count = count_law(&packed, i);
        let diff = packed_count as i64 - true_count as i64;
        let err_pct = (diff as f64) / (true_count as f64) * 100.0;
        println!("{:<8} | {:>8} | {:>8} | {:>+9} | {:>+6.2}%", label, true_count, packed_count, diff, err_pct);
    }
    println!();

    // ─── AND/OR matrix from packed (1 lookup loop で全行列) ───
    println!("─── AND popcount マトリックス (packed 1 つから算出) ───");
    print!("{:<8}", "");
    for (_, l) in &laws { print!(" | {:>6}", l); }
    println!();
    println!("{}", "─".repeat(60));
    for (i, (_, l1)) in laws.iter().enumerate() {
        print!("{:<8}", l1);
        for j in 0..NUM_LAWS {
            print!(" | {:>6}", count_and(&packed, i, j));
        }
        println!();
    }
    println!();

    // ─── 全六法演算 ───
    println!("─── 全六法集合演算 (packed) ───");
    println!("  OR  (六法 union)        = {:>5} / {} cells", count_or_all(&packed), PACKED_CELLS);
    println!("  AND (六法共通)          = {:>5} / {} cells", count_and_all(&packed), PACKED_CELLS);
    println!("  NOR (六法どこにも無い)  = {:>5} / {} cells", count_nor_all(&packed), PACKED_CELLS);
    println!();

    // ─── 量子化 popcount 統計 ───
    let q = count_by_quant(&packed);
    println!("─── bit 6..7 量子化 popcount 分布 ───");
    println!("  q=00 (0 法律, 法律外)        : {:>5} cells ({:.1}%)", q[0], q[0] as f64 / PACKED_CELLS as f64 * 100.0);
    println!("  q=01 (1-2 法律, 専門語彙)    : {:>5} cells ({:.1}%)", q[1], q[1] as f64 / PACKED_CELLS as f64 * 100.0);
    println!("  q=10 (3-4 法律, 横断語彙)    : {:>5} cells ({:.1}%)", q[2], q[2] as f64 / PACKED_CELLS as f64 * 100.0);
    println!("  q=11 (5-6 法律, 汎用定型語)  : {:>5} cells ({:.1}%)", q[3], q[3] as f64 / PACKED_CELLS as f64 * 100.0);
    println!();

    // ─── 情報密度比較 ───
    println!("─── 情報密度 (bit per char of 全六法 corpus) ───");
    println!("  個別 HashSet × 6  : {:>6.4} bit/char", (indiv_total_bytes as f64) * 8.0 / total_chars as f64);
    println!("  個別 Bloom 8K × 6 : {:>6.4} bit/char", (8192.0 * 6.0) * 8.0 / total_chars as f64);
    println!("  Packed 8K (1 個)  : {:>6.4} bit/char ★", (PACKED_BYTES as f64) * 8.0 / total_chars as f64);
    println!("  Packed 32B (極限) : {:>6.4} bit/char ★ (256 cell に 6 法律 bit-pack)", 32.0 * 8.0 / total_chars as f64);
    println!();
    println!("  情報密度の意味: 1 byte あたりの「答えられる問いの数」");
    println!("    個別 bloom 1 byte = 1 法律のメンバーシップ × 8 hash bit = 8 query/byte");
    println!("    packed 1 byte    = 6 法律のメンバーシップ × 1 hash cell = 6 query/byte");
    println!("    → 解像度は落ちるが、複数法律を 1 lookup で同時判定 = 演算 6 倍密度");
    println!();

    // ─── クエリ: 主文を packed 1 つで法律分類 ───
    println!("─── 主文 hit count (packed 1 個から全法律同時判定) ───");
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
    ];
    print!("{:<10} | {:<32} |", "label", "query");
    for (_, l) in &laws { print!(" {:>4}", l); }
    println!(" | best");
    println!("{}", "─".repeat(100));
    for (label, q) in &queries {
        let hits = query_law_membership(&packed, q);
        print!("{:<10} | {:<32} |", label, q);
        for h in &hits { print!(" {:>4}", h); }
        let (best_idx, best_val) = hits.iter().enumerate().max_by_key(|(_, v)| *v).unwrap();
        println!(" | {} ({})", laws[best_idx].1, best_val);
    }

    println!("\n=== E139-OUT-END ===");
}
