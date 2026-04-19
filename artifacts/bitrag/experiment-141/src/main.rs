// E141: G = XᵀDX の固有値分解 → 全固有値を 1 に置換して再構成
//
// 構造:
//   X: |hashes| × NUM_LAWS の 0/1 メンバーシップ行列
//   D = diag(idf_i²) where idf_i = NUM_LAWS - df_i  (E140 の整数 IDF)
//   G = XᵀDX: NUM_LAWS × NUM_LAWS の重み付き法律グラム行列 (E140 出力 M)
//
// 操作:
//   G = U Λ Uᵀ  (Jacobi 固有値分解, 対称)
//   Λ → I  (全固有値を 1 に置換)
//   G' = U I Uᵀ = U Uᵀ = I  (理論)
//
// 意味: 法律の主成分軸 U を保持しつつ、各軸の長さを 1 に正規化
//       = 法律空間の等方化 (whitening)
//       クエリ q を U で投影すると「法律の独立成分」分解が得られる
//
// 注: Jacobi 反復のみ float (f64) を使用。これは数学検証実験であり、
//     bitRAG 本体の整数原則は維持 (D, X, G の構築は全て整数演算)。

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

fn build_set(text: &str) -> HashSet<u16> {
    let chars: Vec<char> = text.chars().collect();
    let mut s = HashSet::new();
    if chars.len() < N { return s; }
    for i in 0..=chars.len() - N {
        s.insert(nhm_u16(&chars[i..i + N]));
    }
    s
}

// Jacobi 固有値分解 (対称行列, in-place)
// returns (eigenvalues, eigenvectors as columns of u)
fn jacobi(g: &[[f64; NUM_LAWS]; NUM_LAWS]) -> ([f64; NUM_LAWS], [[f64; NUM_LAWS]; NUM_LAWS]) {
    let mut a = *g;
    let mut u = [[0.0f64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS { u[i][i] = 1.0; }

    for _iter in 0..200 {
        // find max |off-diagonal|
        let mut p = 0; let mut q = 1; let mut max_off = 0.0;
        for i in 0..NUM_LAWS {
            for j in (i+1)..NUM_LAWS {
                let v = a[i][j].abs();
                if v > max_off { max_off = v; p = i; q = j; }
            }
        }
        if max_off < 1e-12 { break; }

        // Givens rotation angle
        let app = a[p][p]; let aqq = a[q][q]; let apq = a[p][q];
        let theta = if (app - aqq).abs() < 1e-30 {
            std::f64::consts::FRAC_PI_4 * apq.signum()
        } else {
            0.5 * (2.0 * apq / (app - aqq)).atan()
        };
        let c = theta.cos(); let s = theta.sin();

        // Rotate columns/rows p, q of A
        for i in 0..NUM_LAWS {
            if i != p && i != q {
                let aip = a[i][p]; let aiq = a[i][q];
                a[i][p] = c * aip + s * aiq;
                a[p][i] = a[i][p];
                a[i][q] = -s * aip + c * aiq;
                a[q][i] = a[i][q];
            }
        }
        let app_new = c * c * app + 2.0 * s * c * apq + s * s * aqq;
        let aqq_new = s * s * app - 2.0 * s * c * apq + c * c * aqq;
        a[p][p] = app_new;
        a[q][q] = aqq_new;
        a[p][q] = 0.0;
        a[q][p] = 0.0;

        // Accumulate U
        for i in 0..NUM_LAWS {
            let uip = u[i][p]; let uiq = u[i][q];
            u[i][p] = c * uip + s * uiq;
            u[i][q] = -s * uip + c * uiq;
        }
    }

    let mut eig = [0.0f64; NUM_LAWS];
    for i in 0..NUM_LAWS { eig[i] = a[i][i]; }
    (eig, u)
}

// matrix multiply: A B
fn matmul(a: &[[f64; NUM_LAWS]; NUM_LAWS], b: &[[f64; NUM_LAWS]; NUM_LAWS]) -> [[f64; NUM_LAWS]; NUM_LAWS] {
    let mut c = [[0.0f64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS {
        for j in 0..NUM_LAWS {
            let mut s = 0.0;
            for k in 0..NUM_LAWS { s += a[i][k] * b[k][j]; }
            c[i][j] = s;
        }
    }
    c
}

fn transpose(a: &[[f64; NUM_LAWS]; NUM_LAWS]) -> [[f64; NUM_LAWS]; NUM_LAWS] {
    let mut t = [[0.0; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS { for j in 0..NUM_LAWS { t[i][j] = a[j][i]; } }
    t
}

fn print_matrix(label: &str, m: &[[f64; NUM_LAWS]; NUM_LAWS], laws: &[(&str,&str)]) {
    println!("─── {} ───", label);
    print!("{:<8}", "");
    for (_, l) in laws { print!(" | {:>9}", l); }
    println!();
    println!("{}", "─".repeat(80));
    for (i, (_, l)) in laws.iter().enumerate() {
        print!("{:<8}", l);
        for j in 0..NUM_LAWS { print!(" | {:>9.3}", m[i][j]); }
        println!();
    }
    println!();
}

fn main() {
    println!("=== E141-OUT-START G = XᵀDX 固有値分解 → 全 λ→1 再構成 ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    // Step 1: 各法律の hash 集合 (= X 行列の列)
    let mut sets: Vec<HashSet<u16>> = Vec::new();
    for (id, _) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        sets.push(build_set(&text));
    }

    // Step 2: DF テーブル (D = diag((NUM_LAWS - df_i)^2))
    let mut df: HashMap<u16, u32> = HashMap::new();
    for s in &sets {
        for h in s { *df.entry(*h).or_insert(0) += 1; }
    }
    let idf_w = |h: u16| -> u32 {
        let d = df.get(&h).copied().unwrap_or(0);
        NUM_LAWS as u32 - d
    };

    // Step 3: G = XᵀDX を整数で構築 (= E140 の M)
    let mut g_int = [[0u64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS {
        for j in i..NUM_LAWS {
            let v: u64 = sets[i].iter()
                .filter(|h| sets[j].contains(*h))
                .map(|h| idf_w(*h) as u64 * idf_w(*h) as u64)  // D は idf², 平方を入れる
                .sum();
            // 注: E140 は √D の単純重み付け (Σw)、E141 は D=diag(idf²) なので Σw²
            g_int[i][j] = v;
            g_int[j][i] = v;
        }
    }

    // float コピー (Jacobi 用)
    let mut g_f = [[0.0f64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS { for j in 0..NUM_LAWS { g_f[i][j] = g_int[i][j] as f64; } }

    print_matrix("G = XᵀDX (D = diag(idf²), 整数で構築)", &g_f, &laws);

    // Step 4: Jacobi 固有値分解 G = U Λ Uᵀ
    let (eig, u_mat) = jacobi(&g_f);

    println!("─── 固有値 λ_i (G の主成分強度) ───");
    let mut indexed: Vec<(usize, f64)> = eig.iter().enumerate().map(|(i, v)| (i, *v)).collect();
    indexed.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    println!("{:<5} | {:>16} | {:>10} | bar", "rank", "eigenvalue", "ratio");
    println!("{}", "─".repeat(70));
    let max_eig = indexed[0].1;
    for (rank, (idx, val)) in indexed.iter().enumerate() {
        let ratio = val / max_eig;
        let bar_len = (ratio * 40.0).round() as usize;
        let bar = "█".repeat(bar_len);
        println!("{:<5} | λ_{} = {:>10.0} | {:>9.4} | {}", rank, idx, val, ratio, bar);
    }
    println!();

    println!("─── 固有ベクトル U (列が主成分軸) ───");
    println!("    各列は 1 つの主成分軸 = 法律空間の独立基底");
    println!("    成分の符号と大きさが「法律のクラスタ構造」を表す");
    print!("{:<8}", "");
    for r in 0..NUM_LAWS { print!(" | {:>9}", format!("PC{}", r)); }
    println!();
    println!("{}", "─".repeat(80));
    for (i, (_, l)) in laws.iter().enumerate() {
        print!("{:<8}", l);
        for r in 0..NUM_LAWS {
            let (idx, _) = indexed[r];
            print!(" | {:>+9.4}", u_mat[i][idx]);
        }
        println!();
    }
    println!();

    // Step 5: 全固有値を 1 に置換して再構成: G' = U I Uᵀ = U Uᵀ
    let u_t = transpose(&u_mat);
    let g_reconstructed = matmul(&u_mat, &u_t);

    print_matrix("G' = U·I·Uᵀ (全 λ→1 で再構成 ⇒ 理論上 = 単位行列)", &g_reconstructed, &laws);

    // 単位行列との誤差 (Jacobi 反復精度の確認)
    let mut max_err = 0.0f64;
    for i in 0..NUM_LAWS {
        for j in 0..NUM_LAWS {
            let target = if i == j { 1.0 } else { 0.0 };
            let err = (g_reconstructed[i][j] - target).abs();
            if err > max_err { max_err = err; }
        }
    }
    println!("─── 検証: ||G' - I||_∞ = {:.2e} (Jacobi 反復精度) ───\n", max_err);

    // Step 6: クエリの主成分空間投影と whitening
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリの主成分空間投影 (q' = Uᵀ x, x = 法律別 idf² hit ベクトル) ───");
    println!("    PC0 = 共通成分 (六法に均等な汎用法律性)");
    println!("    PC1+ = 識別軸 (民事 vs 刑事, 実体 vs 手続 など)");
    print!("{:<10} | {:<35} |", "label", "query");
    for r in 0..NUM_LAWS { print!(" {:>+8}", format!("PC{}", r)); }
    println!(" | ‖q‖² | ‖q'‖²(white)");
    println!("{}", "─".repeat(150));

    for (label, text) in &queries {
        let qs = build_set(text);
        // x_j = Σ_{h ∈ Q ∩ L_j} idf(h)²
        let mut x = [0.0f64; NUM_LAWS];
        for j in 0..NUM_LAWS {
            x[j] = qs.iter()
                .filter(|h| sets[j].contains(*h))
                .map(|h| { let w = idf_w(*h) as f64; w * w })
                .sum();
        }
        // q' = Uᵀ x
        let mut q_pc = [0.0f64; NUM_LAWS];
        for r in 0..NUM_LAWS {
            let (idx, _) = indexed[r];
            for i in 0..NUM_LAWS { q_pc[r] += u_mat[i][idx] * x[i]; }
        }

        // 元の score 二乗和
        let norm_x: f64 = x.iter().map(|v| v * v).sum();
        // whitening 適用後: 各 PC を √λ で割って単位スケール
        // 全 λ → 1 なので q'_white = q' (自己同型) → ‖q'_white‖² = ‖q'‖² = ‖x‖² (等長)
        // 但し whitening の効果は「相対比」 = 各 PC の独立寄与
        let norm_qpc: f64 = q_pc.iter().map(|v| v * v).sum();

        print!("{:<10} | {:<35} |", label, text);
        for r in 0..NUM_LAWS { print!(" {:>+8.1}", q_pc[r]); }
        println!(" | {:>6.0} | {:>11.0}", norm_x, norm_qpc);
    }
    println!();

    // Step 7: PC1 (第二主成分) で「民事 vs 刑事」軸が出るか観察
    let (idx_pc1, _) = indexed[1];
    println!("─── PC1 軸 (固有ベクトル 2 番目) の解釈 ───");
    println!("    PC1 成分が同符号の法律 = 同じクラスタ");
    let mut pc1: Vec<(&str, f64)> = laws.iter().enumerate()
        .map(|(i, (_, l))| (*l, u_mat[i][idx_pc1])).collect();
    pc1.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    for (l, v) in &pc1 {
        let bar = if *v >= 0.0 {
            format!("{:>20}{}", "", "█".repeat((v * 40.0).abs() as usize))
        } else {
            let n = (v * 40.0).abs() as usize;
            format!("{:>w$}{}|", "", "█".repeat(n.min(20)), w = 20 - n.min(20))
        };
        println!("  {:<6} {:>+7.4}  {}", l, v, bar);
    }

    println!("\n=== E141-OUT-END ===");
}
