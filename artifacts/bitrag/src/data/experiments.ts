export type ExpStatus = "done" | "adopted" | "rejected" | "partial" | "in_progress" | "pending";

export interface Experiment {
  id: string;
  layer: number;
  title: string;
  finding?: string;
  metric?: string;
  deps: string[];
  status: ExpStatus;
  hypothesis?: string;
}

export interface Layer {
  id: number;
  label: string;
  color: string;
  bgColor: string;
}

export const LAYERS: Layer[] = [
  { id: 1, label: "虚構挿入・仮想トークン", color: "#22c55e", bgColor: "#22c55e15" },
  { id: 2, label: "グラフ伝播・PPR・ハブ抑制", color: "#3b82f6", bgColor: "#3b82f615" },
  { id: 3, label: "高速化・統合", color: "#f59e0b", bgColor: "#f59e0b15" },
  { id: 4, label: "深化・解析・検証", color: "#8b5cf6", bgColor: "#8b5cf615" },
  { id: 5, label: "bloom 探索・最強パイプライン", color: "#ef4444", bgColor: "#ef444415" },
  { id: 6, label: "CPU命令・ANDNOT探索", color: "#06b6d4", bgColor: "#06b6d415" },
];

export const EXPERIMENTS: Experiment[] = [
  {
    id: "E11", layer: 1, title: "虚構挿入 α補間",
    finding: "α*=0.66で相転移、α=0.98で+22文最大爆発",
    metric: "到達: 49%→98.6%",
    deps: [], status: "adopted",
    hypothesis: "アンカー補間 Gv(α)=α·IDF_w+(1-α)·IDF_e で文書間を走れる",
  },
  {
    id: "E12", layer: 1, title: "α相転移の3相構造",
    finding: "停滞期(0-0.64)→点火期(0.66-0.82)→爆発期(0.84-1.00)",
    metric: "Gv拡張倍率: 326×",
    deps: ["E11"], status: "adopted",
  },
  {
    id: "E13", layer: 1, title: "仮想トークン空間",
    finding: "アンカー固有gramの直積97.8%が仮想対",
    metric: "VT候補: 25,446対",
    deps: ["E12"], status: "adopted",
  },
  {
    id: "E14", layer: 1, title: "VT²冪乗識別",
    finding: "片側ゼロで全体ゼロ→強識別。bitsetで∞倍高速化",
    metric: "HashSet→Bitset: ∞×",
    deps: ["E13"], status: "adopted",
  },
  {
    id: "E15", layer: 1, title: "k=2アンカー自動構築",
    finding: "k=2でα=0.1から到達文書が動き出す(停滞期消滅)",
    metric: "VT候補: 48,958対",
    deps: ["E14", "E12"], status: "adopted",
  },
  {
    id: "E16", layer: 2, title: "M²類似度行列冪乗",
    finding: "2ホップでcorpus 90.5%到達、OOV救済成功",
    metric: "M_doc: 9ms構築",
    deps: ["E15"], status: "adopted",
  },
  {
    id: "E17", layer: 2, title: "M^k波面追跡",
    finding: "k≥4でハブ文書が支配(公比≈3.75→発散)",
    metric: "M²: 190/210文書到達",
    deps: ["E16"], status: "adopted",
  },
  {
    id: "E18", layer: 2, title: "高頻度gramマスク",
    finding: "0.2%のgramマスクでハブ度半減、Gini=0.82",
    metric: "avg: 3.376→1.840",
    deps: ["E17"], status: "adopted",
  },
  {
    id: "E19", layer: 2, title: "PPR収束保証",
    finding: "行正規化でρ=1固定→PPR収束保証",
    metric: "ρ: 3.76→1.000",
    deps: ["E18"], status: "adopted",
  },
  {
    id: "E20", layer: 2, title: "条件付きエントロピー最小化",
    finding: "H(D|g)=log(df(g))最小化≡IDF最大化(数学的等価)",
    metric: "IDF²≈ハードマスク",
    deps: ["E19", "E18"], status: "adopted",
  },
  {
    id: "E21", layer: 3, title: "shift+popcount高速化",
    finding: "trailing_zeros走査でBTreeSet比19.7×高速化",
    metric: "M_doc: 254ms→23ms",
    deps: ["E20"], status: "adopted",
  },
  {
    id: "E22", layer: 3, title: "語彙シフト畳み込み",
    finding: "B<<kで接頭辞近似一致(「後悔」→「後悔し」)",
    metric: "Gini最良: K=1,d=0.3",
    deps: ["E21"], status: "adopted",
  },
  {
    id: "E23", layer: 3, title: "xcorr相互相関関数",
    finding: "xcorr peak形状が類似度を表す(鋭鋒=自己,肩広=類似)",
    metric: "OOV: score 2.1×改善",
    deps: ["E22"], status: "adopted",
  },
  {
    id: "E24", layer: 3, title: "3レベル統合",
    finding: "local+shift+global統合で完全OOV到達1→210",
    metric: "完全OOV: 1→210文書",
    deps: ["E23", "E20"], status: "adopted",
  },
  {
    id: "E25", layer: 4, title: "α*解析式導出",
    finding: "α*はコーパス語彙構造の関数",
    deps: ["E11", "E12"], status: "adopted",
  },
  {
    id: "E26", layer: 4, title: "双方向伝播の経路設計",
    finding: "v_fwd×v_bwdで橋渡しgram選出、3経路再現",
    metric: "Gini: 0.45-0.56 (k=2)",
    deps: ["E15"], status: "adopted",
  },
  {
    id: "E27", layer: 4, title: "M^k収束先=主題ベクトル",
    finding: "収束k=35、Jaccard=0.70(ソフト化で採択)",
    metric: "Pearson=0.42, |Δv|<1e-6",
    deps: ["E17"], status: "adopted",
  },
  {
    id: "E28", layer: 4, title: "xcorr集中度とハブ度",
    finding: "R²=0.001→1/(1+h)モデル棄却。集中度はvocab分散に依存",
    metric: "R²=0.0011",
    deps: ["E23", "E18"], status: "rejected",
  },
  {
    id: "E29", layer: 4, title: "最適decay導出",
    finding: "decay*≈-0.31+8.2·IDF分散+0.19·Zipf指数(R²=0.57)",
    metric: "最適decay=0.60",
    deps: ["E22"], status: "adopted",
  },
  {
    id: "E30", layer: 4, title: "Sparseベンチマーク",
    finding: "疎Jaccard 0.18µs, 疎Shift 0.42µs",
    deps: ["E22"], status: "adopted",
  },
  {
    id: "E31", layer: 4, title: "Wikipedia少量版スパース",
    finding: "SparseDocBits変換成立(ソフト化で採択)",
    metric: "n_docs=10, vocab=896",
    deps: ["E21"], status: "adopted",
  },
  {
    id: "E33", layer: 4, title: "α*普遍性検証",
    finding: "全体棄却(30.6%<50%)。修正仮説: J>0.02でα*∈[0.60,0.80]",
    metric: "mean=0.59±0.23",
    deps: ["E25"], status: "adopted",
  },
  {
    id: "E37", layer: 5, title: "n-bitハッシュgram",
    finding: "n=12(4096bit)がスイートスポット: 13×高速化, r=0.952",
    metric: "r=0.952, 0.5KB/doc",
    deps: ["E24"], status: "adopted",
  },
  {
    id: "E38", layer: 5, title: "マルチgramハッシュ化",
    finding: "2+3gramが最良(r=0.956)。4gram追加は衝突で逆効果",
    metric: "衝突率5%, r=0.956",
    deps: ["E37"], status: "adopted",
  },
  {
    id: "E39", layer: 5, title: "パーティション vs 混在",
    finding: "同ビット数では混在≈分割。2g/3gは情報重複で分割効果なし",
    metric: "r: merged=0.956",
    deps: ["E38"], status: "adopted",
  },
  {
    id: "E40", layer: 5, title: "バイトgramブルーム",
    finding: "byte 1..8で言語非依存r=0.982。UTF-8デコード不要",
    metric: "r=0.982, 3.4×高速",
    deps: ["E39"], status: "adopted",
  },
  {
    id: "E41", layer: 5, title: "バイトgram n_min最適化",
    finding: "n_min=1が最良。低ビット時はn_min=5が有利",
    deps: ["E40"], status: "adopted",
  },
  {
    id: "E42", layer: 5, title: "bloom→exact再ランク",
    finding: "K=20でPrec@10=1.000、7.3×高速化",
    metric: "Prec@10=1.000",
    deps: ["E41"], status: "adopted",
    hypothesis: "bloomで候補絞り→exact再ランクで精度維持",
  },
  {
    id: "E43", layer: 5, title: "bloom×M^k自然修復",
    finding: "bloom近似誤差はM^kで自動修復(k=8でr≈1.0)",
    metric: "k=8: r=0.997",
    deps: ["E42"], status: "adopted",
  },
  {
    id: "E44", layer: 5, title: "★最強パイプライン確定",
    finding: "bloom PPR(λ=0.85)+top-50 exact=Prec@10=1.000",
    metric: "Prec@10=1.000 🏆",
    deps: ["E43"], status: "adopted",
    hypothesis: "bloom PPR + exact再ランクの最適組合せ",
  },
  {
    id: "E45", layer: 5, title: "OOV救済: 仮想トークン",
    finding: "OOV≥95%で仮想tok有効。OOV<95%ではE44が優位",
    metric: "完全OOV→score回復",
    deps: ["E44"], status: "adopted",
  },
  {
    id: "E46", layer: 5, title: "統合フレームワーク",
    finding: "PPR不可欠。S_aug≈M_idf。完全OOVで24×改善",
    metric: "Prec@10=1.000",
    deps: ["E44", "E45"], status: "adopted",
  },
  {
    id: "E47", layer: 6, title: "A行列×仮想トークン",
    finding: "ATA_PPR最高0.860<E44(1.000)。A_mean≥A_max",
    metric: "Prec@10=0.860",
    deps: ["E46"], status: "rejected",
  },
  {
    id: "E48", layer: 6, title: "A×M_idf双方向伝播",
    finding: "後ろ向き(A×M^T)>前向き。row_PPR_max=0.860最強",
    metric: "bwd>fwd (Δ=0.04)",
    deps: ["E47"], status: "partial",
  },
  {
    id: "E49", layer: 6, title: "IDF整数化→32bit展開",
    finding: "bloom-1bitがu32符号化を超える! スロット占有確率≈自動IDF",
    metric: "bloom r=0.986 🔬",
    deps: ["E46"], status: "adopted",
    hypothesis: "IDF整数化32bit展開でbitwise IDF-Jaccard近似",
  },
  {
    id: "E50", layer: 6, title: "PEXT/包除原理/ANDNOT",
    finding: "PEXT=3.4×遅い(AMD)。ANDNOT=37%高速!",
    metric: "ANDNOT: 0.63×",
    deps: ["E44"], status: "partial",
    hypothesis: "BMI2 PEXTでOR命令排除→高速化",
  },
  {
    id: "E51", layer: 6, title: "TZCNT疎走査 vs POPCNT",
    finding: "全充填率でpopcountが勝利。CTZは位置列挙のみ有効",
    metric: "dense: 10-79×速い",
    deps: ["E50"], status: "rejected",
  },
  {
    id: "E52", layer: 6, title: "SHIFT±1位置トレランス",
    finding: "Prec@10維持(1.000)だが8.7×遅い。多様性↑",
    metric: "α=0.5: r=0.975",
    deps: ["E50"], status: "partial",
  },
  {
    id: "E53", layer: 6, title: "ANDNOT生クエリ検索",
    finding: "クエリbloom超スパース(13bit)→deficit弁別力不足",
    metric: "deficit≈0.9(定数)",
    deps: ["E50"], status: "rejected",
  },
  {
    id: "E54", layer: 6, title: "ANDNOT+アンカー接続",
    finding: "アンカー接続でdeficit弁別力回復。説明生成に有効",
    metric: "deficit: 0.0-0.93",
    deps: ["E53"], status: "adopted",
  },
  {
    id: "E55", layer: 5, title: "RAG全アルゴリズム評価ベンチ",
    finding: "bloom PPR→top50 = Exact Jaccard(NDCG=1.000)。λ不問。bloom単体-11.8%",
    metric: "A6: NDCG@10=1.000",
    deps: ["E44", "E47"], status: "adopted",
    hypothesis: "7アルゴリズムをNDCG/Prec/MRRで横並び比較",
  },
  {
    id: "E56", layer: 1, title: "仮想gram→疑似文書生成",
    finding: "gi_only gramは全hapax→スコア均一化。手法Cはアンカー文書自体を返す",
    metric: "最高Jacc=0.667(=W直接)",
    deps: ["E13", "E55"], status: "rejected",
    hypothesis: "仮想gramを並べて作った疑似文書はクエリとして機能するか",
  },
  {
    id: "E57", layer: 1, title: "gram温度サンプリング疑似文書クエリ",
    finding: "高温ほど精度↑(τ=20で最高0.326)。仮説全棄却。W直接=0.411に届かない",
    metric: "τ=20: P=0.326 < W直接=0.411",
    deps: ["E56"], status: "rejected",
    hypothesis: "softmax温度τで多様なgramをサンプル→疑似クエリ",
  },
  {
    id: "E58", layer: 6, title: "クエリインデルノイズ耐性",
    finding: "A6はδ=20%まで0.976維持。Ins最強(0.976@40%)。A_expand逆効果",
    metric: "Indel δ=40%: A6=0.104, A_expand=0.000",
    deps: ["E54", "E55"], status: "adopted",
    hypothesis: "Del/Ins/Indel/Subノイズ×4アルゴリズムの耐性比較",
  },
  {
    id: "E59", layer: 2, title: "gram類似度行列^k 伝播",
    finding: "k=0が最優秀(P@10=0.502≈A6の85%)。冪乗するほど精度低下。仮想gram逆効果",
    metric: "k=0: MRR=0.951, A6: MRR=1.000",
    deps: ["E47", "E55"], status: "rejected",
    hypothesis: "gramグラフのk-hop伝播が文書レベルPPRを超えるか",
  },
  {
    id: "E60", layer: 5, title: "CART決定木リランク",
    finding: "DT(depth=6): PPR<CART<Exact J. 最重要特徴量=g_and(9回)。bloom_jacc=0回",
    metric: "P@10: PPR=0.476 < DT=0.509 < Jacc=0.535",
    deps: ["E55", "E59"], status: "partial",
    hypothesis: "gram特徴量×CART決定木でExact Jaccardを超えられるか",
  },
];

export const STATUS_COLORS: Record<ExpStatus, string> = {
  done: "#6b7280",
  adopted: "#22c55e",
  rejected: "#ef4444",
  partial: "#f59e0b",
  in_progress: "#3b82f6",
  pending: "#9ca3af",
};

export const STATUS_LABELS: Record<ExpStatus, string> = {
  done: "完了",
  adopted: "採択",
  rejected: "棄却",
  partial: "部分採択",
  in_progress: "進行中",
  pending: "未着手",
};
