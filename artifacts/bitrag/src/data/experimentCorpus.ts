// bitRAGフォーマット実験コーパス
// 各エントリは1行: E番号|タイトル|仮説|結果|考察|採否
// n-gram検索対応 + デコーダーで構造化表示

export interface ExpEntry {
  id: string;
  title: string;
  hypothesis: string;
  result: string;
  analysis: string;
  verdict: "採択" | "棄却" | "保留" | "採択△";
  raw: string;
}

export const RAW_EXPERIMENTS: string[] = [
  "E11|α補間相転移|仮説:α>α*でGvにコーパス文書が突然出現する|結果:α*=0.66-0.75 Gini=0.82 到達80文書|考察:虚構挿入が臨界点で検索空間を不連続拡張する|採択",
  "E12|不連続爆発|仮説:相転移は不連続で境界が鋭い|結果:α=0.98で+22文書 Gini急変 閾値明確|考察:αを微増すると到達文書数が段階的でなく爆発的に増加する|採択",
  "E13|仮想トークン未共起|仮説:仮想トークン対の97%は実コーパスで未共起|結果:97.8%が未共起 有効ペア確認|考察:VTペアは希少性が高くIDF重みが強く働く|採択",
  "E14|VT²橋渡し識別|仮説:VT²でOOV橋渡しgramを識別できる|結果:片側ゼロで積がゼロ 橋渡し経路を可視化|考察:M¹×M_doc積がOOVを介した2ホップ経路を表現する|採択",
  "E15|k=2停滞期消滅|仮説:k=2アンカーで停滞期なしに全コーパス到達|結果:停滞期消滅 連続到達確認|考察:2段ホップが疎なグラム重複を橋渡しする|採択",
  "E16|M²OOV救済|仮説:M²[q][j]=ΣM¹×M_docでOOVクエリが文書に届く|結果:90.5%コーパス到達 到達190文書|考察:1ホップ伝播でほぼ全文書をカバー 残り9.5%はハブ依存|採択",
  "E17|k≥4ハブ支配|仮説:k≥4でハブ文書が支配的になり多様性が消える|結果:公比3.75で発散 上位3文書が全スコアを吸収|考察:高次ホップでべき乗則が出現しk制限が不可欠|採択",
  "E18|mask+Gini改善|仮説:mask(df>N/10)でハブを除去してGini改善|結果:ハブ到達0.543× Gini=0.82 多様性回復|考察:高頻度gramを除外することで文書固有の信号が浮上|採択",
  "E19|行正規化PPR収束|仮説:行正規化によりPPRが収束し固有ベクトルに到達|結果:ρ:3.76→1.000 収束確認 L1安定|考察:列和が1になる確率行列でPPRがマルコフ連鎖収束する|採択",
  "E20|IDF情報量等価|仮説:H(D|g)=log(df(g))≡IDF最大化と数学的に等価|結果:条件付きエントロピーとIDF式の一致を証明|考察:情報理論とIDF重みの等価性が統一的解釈を与える|採択",
  "E21|shift+popcount高速化|仮説:trailing_zeros走査でBTreeSet比高速bitset実装|結果:単ペア19.7× M_doc全体11× 誤差1.6e-9|考察:u64配列とビット走査がキャッシュ効率でBTreeSetを圧倒|採択",
  "E22|語彙シフト近似一致|仮説:B<<kで語彙隣接gramの近似一致が取れる|結果:K=1 decay=0.3 Gini=0.467 接頭辞共有のみ有効|考察:語彙順シフトは文字接頭辞のみ捕捉し意味的近傍ではない|採択△",
  "E23|xcorr形状類似度|仮説:xcorr[k]=popcount(A&(B<<k))の形状が類似度を表す|結果:自己一致集中度0.363 類似対0.099 OOV+2.1×top-1|考察:自己一致は鋭鋒 類似文書は肩が広い xcorrがOOV部分一致を補完|採択",
  "E24|3レベル統合スコア|仮説:local+shift+globalの統合でOOV全段階を補完|結果:完全OOV到達1→2→210 部分OOV到達2→9→210 速度9.2×|考察:各レベルが異なるOOVシナリオを段階的に補完するが精度再現トレードオフが生じる|採択",
  "E26|k=4経路の意図的設計|仮説:双方向伝播交差でk=2〜4の意味経路を意図的設計できる|結果:3経路再現(恋しい→別れ,悲しい→涙を,美しい→薔薇) k=2で全210文書到達 橋渡しdf:avg=19 idf:avg=3.63|考察:v_fwd×v_bwdの積が橋渡しgramを同定 2経路共通gram「悲し」が感情経路の中心 H1〜H4ヒューリスティックを定式化|採択",
  "E27|M^k収束先＝主題ベクトル|仮説:べき乗法の収束先固有ベクトルがコーパス主題分布と相関する|結果:収束k=31 タグJaccard=0.70 Pearson=0.42 収束先一意(|Δv|<1e-6)|考察:上位文書が悲・涙・泣テーマに偏在しコーパス全体分布と中程度相関 収束先は出発点依存なし|採択△",
  "E31|Wikipedia少量版スパース読込|仮説:少量WikipediaコーパスをSparseDocBits+InvertedIndexで読めば既存芥川コーパスと同じ疎検索系に載る|結果:Wikipedia抄録10件をw001〜w010として追加し sparse変換可能を確認|考察:実文学コーパスとWikipedia補助コーパスを同一スパース基盤で扱う足場ができた|採択△",
  "E32|疎検索ベンチ|仮説:SparseDocBits+InvertedIndexは密DocBitsより高速で、JaccardとShiftの両方で実用時間を満たす|結果:疎Jaccard 0.18µs、疎Shift 0.42µs、密Shift比1377×、Wiki外挿で0.45ms想定|考察:疎化でスコア一致と高速化を両立し、Wikipedia規模でもリアルタイム検索が可能|採択",
  "E28|xcorr集中度とハブ度の定式化|仮説:集中度=1/(1+ハブ度)としてxcorrピーク幅からハブ文書を検出できる|結果:全21945ペア計算 行和/列和/到達数の最良R²=0.0005 仮説モデルR²=0.0011 仮説棄却|考察:xcorr集中度はM_docハブ度とほぼ無相関 集中度はvocab分散度に依存しハブ度では説明できない 非線形多変数モデルが必要|棄却",
];

export function decodeEntry(raw: string): ExpEntry | null {
  const parts = raw.split("|");
  if (parts.length < 6) return null;
  const [id, title, hyp, res, ana, verdict] = parts;
  return {
    id,
    title,
    hypothesis: hyp.replace(/^仮説:/, ""),
    result: res.replace(/^結果:/, ""),
    analysis: ana.replace(/^考察:/, ""),
    verdict: (verdict.trim() as ExpEntry["verdict"]) ?? "保留",
    raw,
  };
}

export const EXPERIMENTS: ExpEntry[] = RAW_EXPERIMENTS
  .map(decodeEntry)
  .filter(Boolean) as ExpEntry[];
