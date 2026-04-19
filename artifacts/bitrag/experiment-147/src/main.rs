// E147: 三項論理 bitmap (Kleene K3) — 補トークンを「未知」へ昇格
//
// 各法律 L を 2 bitmap pair (T, F) で表現:
//   T = L                              (positive evidence: L 本文にある)
//   F = L_total ∩ ¬L                   (active negation: 他法律にはあるが L には無い)
//   U = ¬T ∩ ¬F = ¬L_total             (unknown: どこにも無い証拠なし領域)
//
// Kleene K3 真理値:
//   (T,F) = (1,0) → TRUE
//   (T,F) = (0,1) → FALSE  ← active negation
//   (T,F) = (0,0) → UNKNOWN ← E146 の補トークン領域に対応
//   (T,F) = (1,1) は構造上発生しない (T ∩ F = ∅)
//
// Kleene 演算 (純 bit):
//   ¬a   : (a.T, a.F) → (a.F, a.T)
//   a∧b  : (T_a∧T_b,  F_a∨F_b)
//   a∨b  : (T_a∨T_b,  F_a∧F_b)
//
// クエリ判定 (3 値スコア):
//   T(Q,L) = |Q ∩ T(L)|   positive hits
//   F(Q,L) = |Q ∩ F(L)|   active negation hits  (他法律本文に有 ⇒ L で「ない」と確証)
//   U(Q,L) = |Q ∩ U|      unknown hits          (全 corpus 外, OOD)
//   score = T − F          (確信度, U は中立)

use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;
const WORDS: usize = 1024;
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

#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
fn build_bitmap(text: &str) -> Bitmap {
    let chars: Vec<char> = text.chars().collect();
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}

#[inline] fn pop(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap { let mut r=[0u64;WORDS]; for i in 0..WORDS{r[i]=a[i]&b[i];} r }
#[inline] fn bor (a: &Bitmap, b: &Bitmap) -> Bitmap { let mut r=[0u64;WORDS]; for i in 0..WORDS{r[i]=a[i]|b[i];} r }
#[inline] fn bnot(a: &Bitmap) -> Bitmap            { let mut r=[0u64;WORDS]; for i in 0..WORDS{r[i]=!a[i];}      r }

#[derive(Clone)]
struct Tri { t: Bitmap, f: Bitmap }

impl Tri {
    fn unk(&self) -> Bitmap { bnot(&bor(&self.t, &self.f)) }
    fn k_not(&self) -> Tri  { Tri { t: self.f, f: self.t } }
    fn k_and(&self, b: &Tri) -> Tri { Tri { t: band(&self.t, &b.t), f: bor (&self.f, &b.f) } }
    fn k_or (&self, b: &Tri) -> Tri { Tri { t: bor (&self.t, &b.t), f: band(&self.f, &b.f) } }
}

fn main() {
    println!("=== E147-OUT-START 三項論理 bitmap (Kleene K3) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    let bitmaps: Vec<Bitmap> = laws.iter().map(|(id, _)| {
        let text = fs::read_to_string(format!("../experiment-135/data/{}.txt", id)).unwrap();
        build_bitmap(&text)
    }).collect();

    let mut l_total = [0u64; WORDS];
    for b in &bitmaps { l_total = bor(&l_total, b); }
    let l_unk = bnot(&l_total);  // 全 corpus 外 = unknown 領域

    // ─── 三項論理化: 各法律 L → (T, F) ───
    let tris: Vec<Tri> = bitmaps.iter().map(|l| Tri {
        t: *l,
        f: band(&l_total, &bnot(l)),  // 他法律本文 ∩ ¬L = active negation
    }).collect();

    println!("─── 各法律の (T, F, U) 分割 ───");
    println!("{:<8} | {:>8} | {:>8} | {:>8} | sum", "法律", "|T|", "|F|", "|U|");
    println!("{}", "─".repeat(60));
    for (i, (_, l)) in laws.iter().enumerate() {
        let t = pop(&tris[i].t);
        let f = pop(&tris[i].f);
        let u = pop(&tris[i].unk());
        println!("{:<8} | {:>8} | {:>8} | {:>8} | {} {}", l, t, f, u, t+f+u,
            if t+f+u == UNIVERSE { "✓" } else { "✗" });
    }
    println!("  → 全法律で |T|+|F|+|U| = U = {} (検算 ✓)", UNIVERSE);
    println!("  → |U| は全法律で同じ = {} (= ¬L_total)", pop(&l_unk));
    println!();

    // ─── Kleene 演算検証: ¬¬L = L ───
    println!("─── Kleene 公理検証 ───");
    for (i, (_, l)) in laws.iter().enumerate() {
        let nn = tris[i].k_not().k_not();
        let ok = pop(&band(&nn.t, &bnot(&tris[i].t))) == 0
              && pop(&band(&nn.f, &bnot(&tris[i].f))) == 0;
        println!("  ¬¬{} = {}  {}", l, l, if ok { "✓ 巻戻 OK" } else { "✗" });
    }
    let de_morgan_lhs = tris[1].k_and(&tris[5]).k_not();    // ¬(民法 ∧ 刑訴)
    let de_morgan_rhs = tris[1].k_not().k_or(&tris[5].k_not());  // ¬民法 ∨ ¬刑訴
    let dm_t_diff = pop(&band(&de_morgan_lhs.t, &bnot(&de_morgan_rhs.t)));
    let dm_f_diff = pop(&band(&de_morgan_lhs.f, &bnot(&de_morgan_rhs.f)));
    println!("  ド・モルガン ¬(民∧刑訴) = ¬民∨¬刑訴   T-diff={}, F-diff={}  {}",
             dm_t_diff, dm_f_diff,
             if dm_t_diff == 0 && dm_f_diff == 0 { "✓" } else { "✗" });
    println!();

    // ─── Kleene AND/OR 例: 民法 ∧ 刑訴, 民法 ∨ 憲法 ───
    let m_and_ks = tris[1].k_and(&tris[5]);
    let m_or_k   = tris[1].k_or(&tris[0]);
    println!("─── Kleene AND/OR 演算結果 ───");
    println!("  民法 ∧ 刑訴: |T|={}, |F|={}, |U|={}", pop(&m_and_ks.t), pop(&m_and_ks.f), pop(&m_and_ks.unk()));
    println!("    → T = 民∩刑訴 (両法律本文に存在), F = 民∪刑訴 の補集合内で他法律にあるもの");
    println!("  民法 ∨ 憲法: |T|={}, |F|={}, |U|={}", pop(&m_or_k.t), pop(&m_or_k.f), pop(&m_or_k.unk()));
    println!();

    // ─── クエリ 3 値判定 ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリ Kleene 3 値判定 (T-F=score) ───");
    println!("  T = positive hit, F = active negation, U = OOD");
    println!();
    for (label, text) in &queries {
        let q = build_bitmap(text);
        let q_size = pop(&q);
        if q_size == 0 { continue; }
        let q_unk = pop(&band(&q, &l_unk));
        println!("  [{}] {}  (|Q|={}, U_global={})", label, text, q_size, q_unk);
        println!("    {:<8} | {:>3} | {:>3} | {:>3} | {:>5} | judge", "law", "T", "F", "U", "T-F");
        let mut best: Option<(i32, &str)> = None;
        for (i, (_, l)) in laws.iter().enumerate() {
            let t = pop(&band(&q, &tris[i].t)) as i32;
            let f = pop(&band(&q, &tris[i].f)) as i32;
            let u = pop(&band(&q, &tris[i].unk())) as i32;
            let score = t - f;
            let jdg = if t as u32 == q_size && f == 0 { "ALL TRUE ★" }
                      else if score >= q_size as i32 / 2 { "supports" }
                      else if score < 0 { "rejects" }
                      else { "neutral" };
            if best.is_none() || score > best.unwrap().0 { best = Some((score, *l)); }
            println!("    {:<8} | {:>3} | {:>3} | {:>3} | {:>5} | {}", l, t, f, u, score, jdg);
        }
        let (s, l) = best.unwrap();
        let verdict = if q_unk * 2 >= q_size { "OOD ★ (U≥半分)" }
                      else if s > 0 && s as u32 == q_size { "STRONG MLE" }
                      else if s > 0 { "MLE" }
                      else { "AMBIGUOUS" };
        println!("    → MLE: {} (score={})  verdict: {}", l, s, verdict);
        println!();
    }

    // ─── 含意 a→b in K3: ¬a ∨ b ───
    println!("─── K3 含意: 法律→法律 (¬L_i ∨ L_j の T 量) ───");
    println!("  T 量 = 「L_i が真であるどの hash でも L_j が真」の hash 数");
    println!();
    print!("{:<8}", "from\\to");
    for (_, l) in &laws { print!(" | {:>5}", l); }
    println!();
    println!("{}", "─".repeat(70));
    for i in 0..NUM_LAWS {
        print!("{:<8}", laws[i].1);
        for j in 0..NUM_LAWS {
            let imp = tris[i].k_not().k_or(&tris[j]);
            let t_size = pop(&imp.t);
            print!(" | {:>5}", t_size);
        }
        println!();
    }
    println!("  → 対角は ¬L ∨ L = 全 hash が T である hash 数 = U-|U(L)| = |L_total|");

    println!("\n=== E147-OUT-END ===");
}
