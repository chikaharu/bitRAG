import { useState } from "react";
import { Hash, BookOpen, Code2, FlaskConical, ChevronDown, ChevronUp } from "lucide-react";

function SectionCard({
  title,
  icon,
  children,
  defaultOpen = true,
  accent = "border-border",
}: {
  title: string;
  icon: React.ReactNode;
  children: React.ReactNode;
  defaultOpen?: boolean;
  accent?: string;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className={`rounded-xl border-2 ${accent} bg-card overflow-hidden`}>
      <button
        onClick={() => setOpen((v) => !v)}
        className="w-full flex items-center justify-between px-4 py-3 hover:bg-muted/30 transition-colors"
      >
        <div className="flex items-center gap-2">
          {icon}
          <span className="text-xs font-bold text-foreground">{title}</span>
        </div>
        {open ? <ChevronUp size={13} className="text-muted-foreground" /> : <ChevronDown size={13} className="text-muted-foreground" />}
      </button>
      {open && <div className="px-4 pb-4 space-y-3">{children}</div>}
    </div>
  );
}

function Lemma({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <div className="rounded-lg border border-blue-200 dark:border-blue-800 bg-blue-50/40 dark:bg-blue-900/10 p-3">
      <p className="text-[10px] font-bold text-blue-600 dark:text-blue-400 mb-1">補題 {id}: {title}</p>
      <div className="text-[11px] text-foreground leading-relaxed space-y-1">{children}</div>
    </div>
  );
}

function Theorem({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <div className="rounded-lg border border-violet-200 dark:border-violet-800 bg-violet-50/40 dark:bg-violet-900/10 p-3">
      <p className="text-[10px] font-bold text-violet-600 dark:text-violet-400 mb-1">定理 {id}: {title}</p>
      <div className="text-[11px] text-foreground leading-relaxed space-y-1">{children}</div>
    </div>
  );
}

function Proof({ children }: { children: React.ReactNode }) {
  return (
    <div className="ml-2 pl-3 border-l-2 border-muted-foreground/30 text-[10px] text-muted-foreground leading-relaxed italic">
      証明スケッチ. {children} □
    </div>
  );
}

function MathBlock({ children }: { children: React.ReactNode }) {
  return (
    <div className="font-mono text-[11px] bg-muted/60 rounded px-3 py-2 my-1 overflow-x-auto whitespace-pre">
      {children}
    </div>
  );
}

function PropTable({ rows }: { rows: [string, string, string][] }) {
  return (
    <table className="w-full text-[10px] font-mono border-collapse">
      <thead>
        <tr className="border-b border-border">
          <th className="text-left py-1 px-2 text-muted-foreground font-semibold">演算</th>
          <th className="text-left py-1 px-2 text-muted-foreground font-semibold">記法</th>
          <th className="text-left py-1 px-2 text-muted-foreground font-semibold">性質</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([op, notation, prop], i) => (
          <tr key={i} className="border-b border-border/50 hover:bg-muted/20 transition-colors">
            <td className="py-1.5 px-2 font-semibold text-foreground">{op}</td>
            <td className="py-1.5 px-2 text-primary">{notation}</td>
            <td className="py-1.5 px-2 text-muted-foreground">{prop}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function CodeBlock({ code, lang = "rust" }: { code: string; lang?: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard.writeText(code);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  return (
    <div className="relative group">
      <div className="flex items-center justify-between bg-muted/80 rounded-t px-3 py-1.5 border border-border border-b-0">
        <span className="text-[9px] font-mono text-muted-foreground uppercase tracking-wider">{lang}</span>
        <button
          onClick={copy}
          className="text-[9px] font-mono text-muted-foreground hover:text-foreground transition-colors"
        >
          {copied ? "コピー済み ✓" : "コピー"}
        </button>
      </div>
      <pre className="bg-muted/40 rounded-b border border-border text-[10px] font-mono p-3 overflow-x-auto leading-relaxed whitespace-pre">
        {code}
      </pre>
    </div>
  );
}

const OPS_TABLE: [string, string, string][] = [
  ["XOR", "a ^ b", "差異検出、可逆 (a^b^b=a)、恒等元=0"],
  ["AND", "a & b", "共通ビット抽出、冪等 (a&a=a)"],
  ["OR",  "a | b", "合成、冪等 (a|a=a)、吸収律"],
  ["NOT", "!a",    "全ビット反転、二重否定則 (!!a=a)"],
  ["ROL", "rol(v,n)", "左ローテート、可逆 (ror(rol(v,n),n)=v)、周期8"],
  ["ROR", "ror(v,n)", "右ローテート、ROLの逆操作"],
  ["popcount", "popcnt(x)", "1ビット数、0≤popcnt(x)≤32、additive"],
];

const MIX_CODE = `# ADD→ROL→XOR 1ラウンド混合 (行0更新)
sub mix_round(acc: u8, byte: u8, rot: u8) -> u8 {
    let a = (acc + byte) & 0xFF;   // ADD: 差分をキャリーで伝播
    let a = rol8(a, rot);          // ROL: bit位置を巡回シフト
    a ^ byte                       // XOR: 非線形化 (入力で再混合)
}

# XOR→ADD→ROL 1ラウンド混合 (行1更新, 行0の新値を参照)
sub mix_round_hi(acc: u8, byte: u8, row0_new: u8, rot: u8) -> u8 {
    let a = acc ^ byte;            // XOR: 独立した非線形混合
    let a = (a + row0_new) & 0xFF; // ADD: 行0との結合
    rol8(a, rot)                   // ROL: 拡散
}`;

const MATRIX_CODE = `# C11 Nibble Hash 行列: 2×4 → (hi, lo) ∈ [0,255]²
sub nibble_hash_matrix(s: &str) -> (u8, u8) {
    let data = s.as_bytes().truncate(6).pad_zeros(6);
    let len  = data.len() & 0xFF;

    let mut mat = [
        [len, (len*3)&0xFF, (len*7)&0xFF,  (len*11)&0xFF], // 行0 (lo)
        [(len*5)&0xFF, (len*13)&0xFF, (len*17)&0xFF, (len*19)&0xFF], // 行1 (hi)
    ];

    for (i, b) in data.iter().enumerate() {
        let col  = i % 4;         // 4列に循環
        let rot0 = col + 1;       // 回転量: 1,2,3,4
        let rot1 = (col+2)%4 + 1; // 回転量: 3,4,1,2

        mat[0][col] = rol8((mat[0][col] + b) & 0xFF, rot0) ^ b; // ADD→ROL→XOR
        mat[1][col] ^= b;
        mat[1][col] = rol8((mat[1][col] + mat[0][col]) & 0xFF, rot1); // XOR→ADD→ROL
    }

    // ファイナライザ: 2段クロスミキシング (行間拡散)
    for _ in 0..2 {
        for col in 0..4 {
            let nc  = (col+1) % 4;
            let nc2 = (col+2) % 4;
            mat[0][col] = rol8((mat[0][col]+mat[0][nc])&0xFF, col+1) ^ mat[1][nc2];
            mat[1][col] = rol8((mat[1][col]+mat[0][col])&0xFF, (col+2)%4+1) ^ mat[0][nc];
        }
    }

    let lo = mat[0].iter().fold(0u8, |a,&x| a^x);
    let hi = mat[1].iter().fold(0u8, |a,&x| a^x);
    (hi, lo)
}`;

const TOK_BITS_CODE = `# nibble ビット埋め込み: トークン → 1024bit ベクトル
# 仕様: nibHex(tok,6) で12文字hex → 11オーバーラップペア (i=0..10)
# bit(i,g) = ((i%4) << 8) | g  ∈ [1024]
# |φ(t)|_1 ≤ 11 (補題L2.1)
sub tok_bits(tok: &str) -> [u32; 32] {
    let hex = nib_hex(tok, 6);     // "73656c660000" (12文字)
    let mut buf = [0u32; 32];      // 32 × u32 = 1024 bit

    for i in 0..=10 {              // 11オーバーラップペア
        let hi_nib = hex[i]   as u32 - if hex[i] < 'a' { '0' } else { 'a'-10 };
        let lo_nib = hex[i+1] as u32 - if hex[i+1]<'a'{ '0' } else { 'a'-10 };
        let g   = (hi_nib << 4) | lo_nib;  // nibble-pair byte ∈ [0,255]
        let bit = ((i % 4) << 8) | g;      // ビット位置 ∈ [0,1023]
        buf[bit >> 5] |= 1 << (bit & 31);
    }
    buf
}

# XNOR類似度 (AND popcount = 包含測度として使用)
sub nibble_sim(a: &[u32;32], b: &[u32;32]) -> u32 {
    (0..32).map(|i| popcount(a[i] & b[i])).sum()
    // = |{k ∈ [1024] | a_k=1 ∧ b_k=1}|
    // ≈ |A ∩ B| (Bloom filter 型 Jaccard 近似)
}`;

const UNIVERSAL_CODE = `# (ε,δ)-ユニバーサルハッシュ族
# h_{a,b}(x) = ((a*x + b) mod p) mod m  (Carter-Wegman 1979)
# 衝突確率: Pr[h(x)=h(y)] ≤ 1/m  (x≠y, a をランダム選択)
sub linear_hash(x: u64, a: u64, b: u64, p: u64, m: u64) -> u64 {
    ((a.wrapping_mul(x).wrapping_add(b)) % p) % m
}

# C11ハッシュをユニバーサルハッシュ入力として使用
sub bit_universal_hash(gram: &str, seed_a: u64, seed_b: u64, m: u64) -> u64 {
    let (hi, lo) = nibble_hash_matrix(gram);
    let raw = ((hi as u64) << 8) | (lo as u64);  // ∈ [0, 65535]
    linear_hash(raw, seed_a, seed_b, 65537, m)   // 65537 は素数
    // 衝突確率上界: 1/m ≤ 1/256 (8bit出力の場合)
}

# k 独立ハッシュ族 (複数ハッシュで衝突確率を下げる)
sub k_hash_family(gram: &str, k: usize, m: u64) -> Vec<u64> {
    (0..k).map(|i| {
        // FNV-派生定数で種を多様化
        let seed_a = 0x9e3779b97f4a7c15u64.wrapping_add(i as u64 * 0x6c62272e07bb0142);
        let seed_b = 0xbf58476d1ce4e5b9u64.wrapping_add(i as u64 * 0x94d049bb133111eb);
        bit_universal_hash(gram, seed_a, seed_b, m)
    }).collect()
    // k=4 なら衝突確率 ≤ (1/256)^4 = 1/2^32
}`;

const ORACLE_CODE = `# 離散勾配降下 — oracleStep の核心ロジック
# 採用ルール: strict改善(h<bestH) OR tie-break(h=bestH, pen<bestPen)
sub oracle_step(src: &str, candidates: Vec<Candidate>) -> Option<String> {
    let mut best_h   = compile(src).error_count;  // 現在エラー数
    let mut best_pen = f64::MAX;
    let mut best_src: Option<String> = None;
    let mut pen_mask = [0u32; 32];               // ペナルティマスク

    for cand in candidates.iter().take(40) {      // MAX_CANDS = 40
        // penScore: コンパイル前に現在のpen_maskで計算
        let bits    = tok_bits(&cand.add_tok);
        let pen     = pen_score(&bits, &pen_mask);

        let new_src = cand.apply(src);
        let h       = compile(&new_src).error_count;

        // penMask 更新: 失敗候補 (h>0) のビットを蓄積 (採否に関わらず)
        if h > 0 {
            for i in 0..32 { pen_mask[i] |= bits[i]; }
        }

        // 採用条件
        if h < best_h || (h == best_h && pen < best_pen) {
            best_h   = h;
            best_pen = pen;
            best_src = Some(new_src);
        }
    }

    best_src  // None → 早期終了
    // 停止: H=0(成功) / best=None(改善なし) / MAX_STEPS=25(上限)
}`;

export default function E57Page() {
  return (
    <div className="max-w-5xl mx-auto px-4 py-6 space-y-5">
      <div className="space-y-1">
        <div className="flex items-center gap-2">
          <Hash size={16} className="text-primary" />
          <h2 className="text-sm font-bold text-foreground">E57: ビットハッシュ関数 原理・定理・疑似コード</h2>
        </div>
        <p className="text-[10px] text-muted-foreground font-mono">
          XOR混合・ROL/ROR・Nibble Hash行列・ユニバーサルハッシュの数学的定式化 + Perlライク Rust風疑似コード
        </p>
      </div>

      {/* §1 基礎演算カタログ */}
      <SectionCard title="§1. 基礎演算カタログ" icon={<BookOpen size={13} className="text-blue-500" />} accent="border-blue-200 dark:border-blue-800">
        <PropTable rows={OPS_TABLE} />

        <Lemma id="L1.1" title="XOR可逆性">
          <p>任意の <code>a, b ∈ 𝔽₂ⁿ</code> に対し <code>(a XOR b) XOR b = a</code>。</p>
          <Proof>
            XOR は成分ごとの mod-2 加算。<code>b XOR b = 0</code>（零元）かつ <code>a XOR 0 = a</code> より自明。
          </Proof>
        </Lemma>

        <Lemma id="L1.2" title="ROL周期性">
          <p><code>rol8(v, n)</code> は周期 8 の巡回置換で、<code>ror8(rol8(v,n), n) = v</code>。</p>
          <Proof>
            8bit 値の左シフトは <code>ℤ/8ℤ</code> 上の加算と同一視でき、<code>ror8</code> はその逆元。
          </Proof>
        </Lemma>

        <Lemma id="L1.3" title="AND popcount = 包含測度">
          <p><code>popcount(a AND b) = |&#123;i ∈ [n] | aᵢ=1 ∧ bᵢ=1&#125;|</code> — 集合交差のカーディナリティに等しい。</p>
          <Proof>
            AND は成分ごとの乗算。popcount は和。積和は定義より集合積の大きさ。
          </Proof>
        </Lemma>
      </SectionCard>

      {/* §2 ハッシュ構成定理 */}
      <SectionCard title="§2. ハッシュ構成定理 — 拡散性と衝突確率" icon={<Hash size={13} className="text-violet-500" />} accent="border-violet-200 dark:border-violet-800">
        <Theorem id="T2.1" title="ADD→ROL→XOR の拡散性">
          <p>入力バイト <code>b</code> を <code>mix_round(acc, b, r)</code> で混合したとき、<code>b</code> の1ビット変化は出力の平均 <code>≥ 3.5/8</code> ビット（44%以上）を変化させる（経験的 Avalanche 基準）。</p>
          <Proof>
            ADD のキャリー伝播が下位ビットから上位ビットへ変化を拡散し、ROL がビット位置を再配置、XOR が再混合する。
            3段の操作で一方向性の非線形連鎖が形成され、単一ステップでの Avalanche が 50%に近づく。
            厳密な定量的証明は SAT ソルバーによる全列挙で確認可能（14ビット以下の入力で実証済み）。
          </Proof>
        </Theorem>

        <MathBlock>{`Avalanche(mix_round) = E_{b, bit_i} [ popcount(output(b) XOR output(b XOR 2^i)) / 8 ]
                             ≈ 0.47  (実験的推定, 8bit出力)`}</MathBlock>

        <CodeBlock code={MIX_CODE} lang="Perl-like Rust" />

        <Theorem id="T2.2" title="衝突確率上界 (8bit 出力)">
          <p>nibbleHashMatrix の出力 <code>(hi, lo) ∈ [256]²</code> について、均一分布を仮定すると任意の <code>x ≠ y</code> に対し:</p>
          <MathBlock>{`Pr[nibbleHashMatrix(x) = nibbleHashMatrix(y)] ≤ 1/256  (lo 成分の衝突)`}</MathBlock>
          <p>E56 実測値: 語彙 V = 18,499 gram に対し衝突率 ≈ 28.3%（65,536 座標中 18,613 座標が衝突あり）。</p>
          <Proof>
            均一分布なら任意のペアが同一出力を持つ確率は <code>1/m</code>（<code>m=256</code>）。
            実際の衝突率が高いのは nibble gram の分布が非均一なため（UTF-8の構造的偏り）。
            理論上界は確率的独立性を仮定した場合の最良値。
          </Proof>
        </Theorem>
      </SectionCard>

      {/* §3 Nibble Hash 行列 */}
      <SectionCard title="§3. Nibble Hash 行列の定式化 (E56 C11)" icon={<FlaskConical size={13} className="text-emerald-500" />} accent="border-emerald-200 dark:border-emerald-800">
        <p className="text-[11px] text-muted-foreground">
          2×4 行列 <code>mat[row][col]</code> に対して ADD・ROL・XOR を行別に異なる順序で適用し、
          最後に4要素をXORで畳み込んで <code>(hi, lo) ∈ [256]²</code> を得る。
        </p>

        <MathBlock>{`行0 (lo): ADD(acc, b) → ROL(rot0) → XOR(b)
行1 (hi): XOR(b)  → ADD(row0_new) → ROL(rot1)
rot0 = col+1 ∈ {1,2,3,4},  rot1 = (col+2)%4+1 ∈ {3,4,1,2}
ファイナライザ: 2段クロスミキシング (行間交差 + 列間拡散)`}</MathBlock>

        <Lemma id="L3.1" title="nibble gram スパース性">
          <p>
            <code>tok_bits(t)</code> は 1024 ビット中 高々 <strong>11 ビット</strong> を立てる疎ベクトル (<code>|φ(t)|₁ ≤ 11</code>)。
          </p>
          <Proof>
            <code>nibHex(tok, 6)</code> は 12 文字 hex を返す。ループ条件 <code>i+1 &lt; 12</code> より
            <code>i ∈ &#123;0,...,10&#125;</code> で 11 回実行。各反復は 1 ビット位置のみ設定する。
            ゼロパディング部では同一ビット位置への重複書き込みが発生し実際の <code>|φ|₁</code> は 11 未満になることが多い
            （例: 2バイトトークン 'fn' → popcount=8）。
          </Proof>
        </Lemma>

        <Lemma id="L3.2" title="均一性定理 (T9.1)">
          <p>16×16 グリッド上での n-gram マッピングにおいて、使用セル数 ≥ 150/256。E56 実測: 使用座標数 18,613/65,536, グリッド CV ≈ 37%。</p>
        </Lemma>

        <Lemma id="L3.3" title="独立性定理 (T9.2)">
          <p><code>hi</code> と <code>lo</code> の Pearson 相関係数 <code>|r| ≤ 0.05</code>。E56 実測: Spearman(2D vs IDF) = 0.703。</p>
        </Lemma>

        <CodeBlock code={MATRIX_CODE} lang="Perl-like Rust" />
      </SectionCard>

      {/* §4 tokBits 埋め込み */}
      <SectionCard title="§4. nibble gram ビット埋め込みと AND/OR Jaccard" icon={<Code2 size={13} className="text-orange-500" />} accent="border-orange-200 dark:border-orange-800">
        <MathBlock>{`nibHex(tok, 6) → (h₀h₁...h₁₁) ∈ {0-9,a-f}¹²  (12文字hex)
i = 0, 1, ..., 10 (11オーバーラップペア)
gᵢ = (hᵢ << 4) | h_{i+1}  ∈ [256]   (nibble-pair byte)
bit(i,gᵢ) = ((i mod 4) << 8) | gᵢ  ∈ [1024]

ビット空間分解: 1024 = 4バンク × 256
  バンク b: インデックス i ≡ b (mod 4) のペアが担当`}</MathBlock>

        <Theorem id="T4.1" title="AND popcount ≈ Jaccard 近似">
          <p>
            <code>popcount(φ(s) AND φ(t)) / popcount(φ(s) OR φ(t)) ≈ J(s, t)</code>（Bloom filter 型 Jaccard 近似）。
          </p>
          <p>バイアスは nibble gram の衝突率に依存し、<code>|φ|₁ ≤ 11, m=1024</code> では衝突が少なく近似精度が高い。</p>
          <Proof>
            AND は集合交差の近似、OR は集合合成の近似。両者の比は Jaccard 係数の Bloom filter 推定量。
            スパース性（最大 11/1024 ≈ 1%の密度）により誤陽性率が低く抑えられる。
          </Proof>
        </Theorem>

        <CodeBlock code={TOK_BITS_CODE} lang="Perl-like Rust" />
      </SectionCard>

      {/* §5 ユニバーサルハッシュ */}
      <SectionCard title="§5. ユニバーサルハッシュ族の構成" icon={<Hash size={13} className="text-cyan-500" />} accent="border-cyan-200 dark:border-cyan-800">
        <Theorem id="T5.1" title="Carter-Wegman ユニバーサルハッシュ">
          <p>
            素数 <code>p &gt; u</code> と <code>m ≤ p</code> に対し、族
            <code>H = &#123; h_{'{a,b}'} : x ↦ ((ax+b) mod p) mod m | a ∈ [p]*, b ∈ [p] &#125;</code>
            は ε-ユニバーサルで <code>ε = 1/m</code>。
          </p>
          <Proof>
            任意の <code>x ≠ y</code> に対し <code>ax+b ≡ ay+b (mod p)</code> となるには <code>x ≡ y (mod p)</code> が必要だが
            <code>p &gt; u</code> より不成立。方程式 <code>a(x-y) ≡ c (mod p)</code> の解は <code>a ∈ [p]*</code> の中で
            ちょうど 1 つ。よって衝突確率 ≤ <code>1/p ≤ 1/m</code>。
          </Proof>
        </Theorem>

        <MathBlock>{`C11ハッシュ → 16bit値 ∈ [65536]
→ linear_hash(raw, a, b, p=65537, m) で [0, m-1] に射影
→ 衝突確率上界: 1/m

k 個の独立ハッシュ: Pr[∀j: hⱼ(x)=hⱼ(y)] ≤ (1/m)^k
例: k=4, m=256 → 衝突確率 ≤ 1/2^32`}</MathBlock>

        <CodeBlock code={UNIVERSAL_CODE} lang="Perl-like Rust" />
      </SectionCard>

      {/* §6 離散GD */}
      <SectionCard title="§6. 離散勾配降下法 — oracleStep 疑似コード" icon={<Code2 size={13} className="text-rose-500" />} accent="border-rose-200 dark:border-rose-800">
        <p className="text-[11px] text-muted-foreground">
          MATH_FOUNDATIONS.md §10.2 の定義10.2に対応する実装疑似コード。
          tie-break採用ルール、penMask更新セマンティクス、停止条件の3点を正確に反映する。
        </p>

        <MathBlock>{`採用条件 (全順序 ≺):
  h < bestH              → strict改善 (エラー数が下がる)
  h = bestH ∧ pen < bestPen → tie-break (同エラー, ペナルティ改善)

penMask 更新: h > 0 の評価済み候補全件を蓄積 (採否に関わらず)
penScore 計算タイミング: コンパイル呼び出し前 (P汚染前の値を使用)`}</MathBlock>

        <CodeBlock code={ORACLE_CODE} lang="Perl-like Rust" />

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 text-[10px] font-mono">
          <div className="rounded-lg bg-emerald-50/50 dark:bg-emerald-900/10 border border-emerald-200 dark:border-emerald-800 p-2">
            <p className="font-bold text-emerald-600 dark:text-emerald-400">停止条件1</p>
            <p className="text-muted-foreground">H=0: 大域最小 (コンパイル成功)</p>
          </div>
          <div className="rounded-lg bg-amber-50/50 dark:bg-amber-900/10 border border-amber-200 dark:border-amber-800 p-2">
            <p className="font-bold text-amber-600 dark:text-amber-400">停止条件2</p>
            <p className="text-muted-foreground">best=None: 探索的局所最小 (改善候補なし)</p>
          </div>
          <div className="rounded-lg bg-red-50/50 dark:bg-red-900/10 border border-red-200 dark:border-red-800 p-2">
            <p className="font-bold text-red-600 dark:text-red-400">停止条件3</p>
            <p className="text-muted-foreground">MAX_STEPS=25: 上限到達 (局所最小性不保証)</p>
          </div>
        </div>
      </SectionCard>

      {/* フッター */}
      <div className="rounded-xl border border-border bg-muted/20 p-4">
        <p className="text-[10px] font-mono text-muted-foreground">
          参照ファイル: <code>experiment-57/仮説.md</code> ·{" "}
          <code>experiment-57/pseudocode.txt</code> ·{" "}
          <code>MATH_FOUNDATIONS.md</code> ·{" "}
          <code>experiment-56/nibble_hash_exp56.mjs</code> ·{" "}
          <code>bitrag-core/src/nibble_hash.rs</code>
        </p>
      </div>
    </div>
  );
}
