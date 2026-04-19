use std::fs;

const N: usize = 4;
const BLOOM_BITS: usize = 65536;
const BLOOM_BYTES: usize = BLOOM_BITS / 8;

type Bloom = Box<[u8; BLOOM_BYTES]>;
fn new_bloom() -> Bloom { Box::new([0u8; BLOOM_BYTES]) }

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

fn build_bloom(text: &str) -> (Bloom, usize) {
    let chars: Vec<char> = text.chars().collect();
    let mut bloom = new_bloom();
    let mut n_hashes = 0usize;
    if chars.len() < N {
        return (bloom, 0);
    }
    for i in 0..=chars.len() - N {
        let h = nhm_u16(&chars[i..i + N]);
        let bit = (h as usize) % BLOOM_BITS;
        bloom[bit / 8] |= 1 << (bit % 8);
        n_hashes += 1;
    }
    (bloom, n_hashes)
}

fn popcount(b: &Bloom) -> u32 {
    b.iter().map(|x| x.count_ones()).sum()
}
fn xnor_pop(a: &Bloom, b: &Bloom) -> u32 {
    a.iter().zip(b.iter()).map(|(x, y)| (!(x ^ y)).count_ones()).sum()
}
fn nor_pop(a: &Bloom, b: &Bloom) -> u32 {
    a.iter().zip(b.iter()).map(|(x, y)| (!(x | y)).count_ones()).sum()
}
fn and_pop(a: &Bloom, b: &Bloom) -> u32 {
    a.iter().zip(b.iter()).map(|(x, y)| (x & y).count_ones()).sum()
}

fn main() {
    println!("=== E135-OUT-START ===");
    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"),
        ("minpo", "民法"),
        ("shoho", "商法"),
        ("keiho", "刑法"),
        ("minso", "民訴"),
        ("keiso", "刑訴"),
    ];

    let mut files: Vec<(&str, &str, Bloom, usize, usize, u32)> = Vec::new();
    let _ = BLOOM_BITS;
    for (id, label) in &laws {
        let text = fs::read_to_string(format!("data/{}.txt", id)).expect("read");
        let (b, n) = build_bloom(&text);
        let pop = popcount(&b);
        let cc = text.chars().count();
        files.push((*id, *label, b, cc, n, pop));
        println!(
            "{:>6} ({}): chars={:>7} n4_windows={:>7} bloom_pop={:>5}/65536 ({}%)",
            id,
            label,
            cc,
            n,
            pop,
            (pop as usize * 100) / BLOOM_BITS
        );
    }

    println!("\n--- Part A: 六法 corpus の集合演算 ---");
    let mut union_b = new_bloom();
    let mut inter_b: Bloom = Box::new([0xffu8; BLOOM_BYTES]);
    for (_, _, b, _, _, _) in &files {
        for i in 0..BLOOM_BYTES {
            union_b[i] |= b[i];
            inter_b[i] &= b[i];
        }
    }
    let mut all_absent = new_bloom();
    for i in 0..BLOOM_BYTES {
        all_absent[i] = !union_b[i];
    }
    println!("OR  (六法和集合)         popcount = {:>5}/65536", popcount(&union_b));
    println!("AND (六法共通出現)       popcount = {:>5}/65536", popcount(&inter_b));
    println!("NOR (六法共通不在 = !OR) popcount = {:>5}/65536", popcount(&all_absent));

    println!("\n--- Part B: 法律間 NOR matrix (両者とも未出現の bit 数 / 65536) ---");
    print!("{:>6}", "");
    for (_, l, _, _, _, _) in &files {
        print!("{:>7}", l);
    }
    println!();
    for (_, la, ba, _, _, _) in &files {
        print!("{:>6}", la);
        for (_, _, bb, _, _, _) in &files {
            print!("{:>7}", nor_pop(ba, bb));
        }
        println!();
    }

    println!("\n--- Part C: 法律間 AND matrix (共通出現 bit / 類似度本体) ---");
    print!("{:>6}", "");
    for (_, l, _, _, _, _) in &files {
        print!("{:>7}", l);
    }
    println!();
    for (_, la, ba, _, _, _) in &files {
        print!("{:>6}", la);
        for (_, _, bb, _, _, _) in &files {
            print!("{:>7}", and_pop(ba, bb));
        }
        println!();
    }
    let _ = xnor_pop(&new_bloom(), &new_bloom());

    println!("\n--- Part D: クエリ × 法律 (AND popcount = 含有度) ---");
    let queries = vec![
        "所有権者", "懲役刑罰", "日本国民", "株式会社", "婚姻関係", "天皇陛下",
        "公訴提起", "債権譲渡", "契約解除", "罰金科料", "損害賠償", "刑事訴追",
        "差押命令", "相続放棄", "取締役会",
    ];
    print!("{:>8} |", "query");
    for (_, l, _, _, _, _) in &files {
        print!(" {:>4}", l);
    }
    println!("   qpop");
    println!("{}", "-".repeat(8 + 2 + 5 * 6 + 7));
    for q in &queries {
        let (qb, _) = build_bloom(q);
        let qpop = popcount(&qb);
        print!("{:>8} |", q);
        for (_, _, b, _, _, _) in &files {
            print!(" {:>4}", and_pop(&qb, b));
        }
        println!("   {:>3}", qpop);
    }

    println!("\n--- Part E: NOR 補集合検索 (各法律の独自 bit) ---");
    println!(
        "  この法律 AND NOT(他 5 法律 OR) = 「他 5 法律全てに無くこの法律にだけある」bit 数"
    );
    for (idx, (_, la, ba, _, _, pop_a)) in files.iter().enumerate() {
        let mut other_or = new_bloom();
        for (j, (_, _, bj, _, _, _)) in files.iter().enumerate() {
            if j == idx {
                continue;
            }
            for k in 0..BLOOM_BYTES {
                other_or[k] |= bj[k];
            }
        }
        let mut unique = new_bloom();
        for k in 0..BLOOM_BYTES {
            unique[k] = ba[k] & !other_or[k];
        }
        let u = popcount(&unique);
        println!(
            "  {}: unique = {:>3} bits (self_pop={:>3}, 独自率={}%)",
            la,
            u,
            pop_a,
            if *pop_a > 0 { (u * 100) / *pop_a } else { 0 }
        );
    }

    println!("\n--- Part F: NOR 否定クエリ (「X を含み Y を含まない」法律ランキング) ---");
    let neg_queries: Vec<(&str, &str)> = vec![
        ("所有権者", "懲役刑罰"),
        ("懲役刑罰", "所有権者"),
        ("日本国民", "株式会社"),
        ("婚姻関係", "罰金科料"),
        ("契約解除", "公訴提起"),
        ("損害賠償", "刑事訴追"),
    ];
    for (pos, neg) in &neg_queries {
        let (qp, _) = build_bloom(pos);
        let (qn, _) = build_bloom(neg);
        println!("  '{}' を含み '{}' を含まない法律:", pos, neg);
        let mut scored: Vec<(&str, i32)> = files
            .iter()
            .map(|(_, l, b, _, _, _)| {
                let pos_score = and_pop(&qp, b) as i32;
                let neg_score = and_pop(&qn, b) as i32;
                (*l, pos_score - neg_score)
            })
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1));
        for (l, s) in &scored {
            println!("    {}: net={}", l, s);
        }
    }

    println!("=== E135-OUT-END ===");
}
