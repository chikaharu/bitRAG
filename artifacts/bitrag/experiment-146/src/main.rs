// E146: Token OR-NOT 補トークン (純 bit 演算 bitRAG)
//
// 構造:
//   全 n4 hash 空間 U = 2^16 = 65536 を bitmap [u64; 1024] で具現化
//   各法律 L_i = bitmap, 補集合 ~L_i = bitwise NOT (1 命令)
//   OR NOT 演算: Q ∨ ¬L = ¬(¬Q ∧ L) = L → Q (論理含意)
//
//  bit 演算による集合論:
//    AND   = ∩    intersect
//    OR    = ∪    union
//    NOT   = ᶜ    complement
//    a∨¬b  = b→a  implication
//    a⊕b   = △    symmetric difference (XOR)
//    popcount = | · |
//
//  bitRAG での意義:
//    肯定 bitmap と否定 bitmap が双対 (完全に等情報)
//    法律分類は recall (Q∩L)/|Q| または含意 |Q→L|/U で測れる
//    全六法 OR の補 = 「非法律語彙」を直接 1 命令で得る

use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;
const WORDS: usize = 1024;          // 65536 bits / 64 = 1024 u64
const UNIVERSE: u32 = 65536;

type Bitmap = [u64; WORDS];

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

fn build_bitmap(text: &str) -> Bitmap {
    let chars: Vec<char> = text.chars().collect();
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N {
        set_bit(&mut b, nhm_u16(&chars[i..i + N]));
    }
    b
}

#[inline]
fn pop(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }

#[inline]
fn and(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS { r[i] = a[i] & b[i]; }
    r
}

#[inline]
fn or(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS { r[i] = a[i] | b[i]; }
    r
}

#[inline]
fn not(a: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS { r[i] = !a[i]; }
    r
}

// a OR NOT b = a ∨ ¬b = b → a    (含意, implication)
#[inline]
fn or_not(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS { r[i] = a[i] | !b[i]; }
    r
}

#[inline]
fn xor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS];
    for i in 0..WORDS { r[i] = a[i] ^ b[i]; }
    r
}

fn main() {
    println!("=== E146-OUT-START Token OR-NOT 補トークン (純 bit bitRAG) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    let bitmaps: Vec<Bitmap> = laws.iter().map(|(id, _)| {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        build_bitmap(&text)
    }).collect();

    // ─── 各法律の |L| と |~L| ───
    println!("─── 法律 bitmap 統計 (U = 2^16 = {}) ───", UNIVERSE);
    println!("{:<8} | {:>8} | {:>10} | {:>8}", "法律", "|L_i|", "|~L_i|", "fill%");
    println!("{}", "─".repeat(50));
    for (i, (_, l)) in laws.iter().enumerate() {
        let p = pop(&bitmaps[i]);
        println!("{:<8} | {:>8} | {:>10} | {:>5}.{:>02}%", l, p, UNIVERSE - p, p * 100 / UNIVERSE, (p * 10000 / UNIVERSE) % 100);
    }
    println!();

    // ─── 全六法和 L_total と非法律語彙 ~L_total ───
    let mut l_total = [0u64; WORDS];
    for b in &bitmaps { l_total = or(&l_total, b); }
    let p_total = pop(&l_total);
    let p_nonlegal = UNIVERSE - p_total;
    println!("─── 全六法 OR (語彙合併) ───");
    println!("  |L_憲∪L_民∪…∪L_刑訴| = {}  ({:.2}% of U)", p_total, p_total as f64 * 100.0 / UNIVERSE as f64);
    println!("  |~L_total| = 非法律 hash 空間 = {}  ({:.2}% of U)", p_nonlegal, p_nonlegal as f64 * 100.0 / UNIVERSE as f64);
    let l_nonlegal = not(&l_total);
    println!();

    // ─── 各法律の単独固有 hash (= L_i ∩ ~(others OR)) ───
    println!("─── 単独法律固有 hash: L_i ∩ ¬(⋃_{{j≠i}} L_j) ───");
    println!("{:<8} | {:>10} | 説明", "法律", "uniq hash");
    println!("{}", "─".repeat(50));
    for (i, (_, l)) in laws.iter().enumerate() {
        let mut others = [0u64; WORDS];
        for (j, b) in bitmaps.iter().enumerate() {
            if j != i { others = or(&others, b); }
        }
        let uniq = and(&bitmaps[i], &not(&others));
        let p = pop(&uniq);
        println!("{:<8} | {:>10} | この hash は {} だけに出る", l, p, l);
    }
    println!();

    // ─── 法律ペア XOR (symmetric difference = 識別 hash) ───
    println!("─── 法律ペア XOR: L_i △ L_j = (L_i ∪ L_j) \\ (L_i ∩ L_j) ───");
    println!("{:<14} | {:>8} | {:>8} | {:>8}", "pair", "AND", "XOR", "ratio");
    println!("{}", "─".repeat(60));
    for i in 0..NUM_LAWS {
        for j in (i+1)..NUM_LAWS {
            let a = pop(&and(&bitmaps[i], &bitmaps[j]));
            let x = pop(&xor(&bitmaps[i], &bitmaps[j]));
            let ratio = if a + x > 0 { (a * 100) / (a + x) } else { 0 };
            println!("{:<14} | {:>8} | {:>8} | {:>5}%", format!("{}↔{}", laws[i].1, laws[j].1), a, x, ratio);
        }
    }
    println!();

    // ─── クエリ判定 ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリ × 法律: hit, miss, coverage, implication ───");
    println!("  hit(Q,L)  = |Q ∩ L|        Q が L 本文に存在する hash 数");
    println!("  miss(Q,L) = |Q ∩ ¬L|       Q の L 本文外 hash 数  ★補トークン演算");
    println!("  cov(Q|L)  = hit/|Q|        Q の L 包含率");
    println!("  impl(Q,L) = |Q ∨ ¬L|/U     Q → L 含意の真理値率 (= 1 - miss/U)");
    println!();
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let q_size = pop(&q);
        if q_size == 0 { continue; }
        let q_nonlegal = pop(&and(&q, &l_nonlegal));
        println!("  [{}] {}  (|Q|={}, Q ∩ 非法律 = {})", label, text, q_size, q_nonlegal);
        println!("    {:<8} | {:>4} | {:>4} | {:>6} | {:>10} | {:>10}", "法律", "hit", "miss", "cov%", "Q∨¬L", "impl%");
        let mut best_cov = 0u32;
        let mut best_law = "";
        for (i, (_, l)) in laws.iter().enumerate() {
            let h = pop(&and(&q, &bitmaps[i]));
            let m = q_size - h;  // Q AND ~L = |Q| - hit
            let cov = if q_size > 0 { h * 1000 / q_size } else { 0 };  // permille
            let impl_bm = pop(&or_not(&q, &bitmaps[i]));   // |Q ∪ ¬L|
            let impl_pct = impl_bm * 1000 / UNIVERSE;       // permille
            if cov > best_cov { best_cov = cov; best_law = l; }
            println!("    {:<8} | {:>4} | {:>4} | {:>3}.{:>02}% | {:>10} | {:>3}.{:>02}%",
                     l, h, m, cov / 10, cov % 10, impl_bm, impl_pct / 10, impl_pct % 10);
        }
        println!("    → MLE coverage: {} ({}.{:>02}%)", best_law, best_cov / 10, best_cov % 10);
        println!();
    }

    // ─── 補トークンによる「非法律性」スコア ───
    println!("─── 補トークン応用: クエリの「非法律語彙率」 ───");
    println!("  q_nonlegal_pct = |Q ∩ ¬L_total| / |Q|");
    println!("  → 高い = 法律 corpus 全体に存在しないトークンが多い = OOD 確度");
    println!();
    println!("  {:<10} | {:<35} | {:>4} | {:>10} | {:>8}", "label", "query", "|Q|", "Q∩¬L_tot", "OOD%");
    println!("  {}", "─".repeat(80));
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let q_size = pop(&q);
        if q_size == 0 { continue; }
        let nl = pop(&and(&q, &l_nonlegal));
        let pct = nl * 1000 / q_size;
        let mark = if pct >= 500 { " ★OOD" } else if pct >= 200 { " ?" } else { "" };
        println!("  {:<10} | {:<35} | {:>4} | {:>10} | {:>3}.{:>02}%{}",
                 label, text, q_size, nl, pct / 10, pct % 10, mark);
    }
    println!();

    // ─── 補集合双対の検算: |L| + |~L| = U ───
    println!("─── 双対検算: |L| + |~L| = U = {} ───", UNIVERSE);
    for (i, (_, l)) in laws.iter().enumerate() {
        let p = pop(&bitmaps[i]);
        let np = pop(&not(&bitmaps[i]));
        let ok = if p + np == UNIVERSE { "✓" } else { "✗" };
        println!("  {}: {} + {} = {} {}", l, p, np, p + np, ok);
    }

    println!("\n=== E146-OUT-END ===");
}
