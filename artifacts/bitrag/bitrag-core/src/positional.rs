/// 位置シフト類似度
///
/// ## 概念
///
/// 語彙シフト (xcorr) は gram の語彙インデックス (アルファベット順) のずれを許容する。
/// 位置シフトはテキスト内の gram 出現位置 (文字インデックス) のずれを使う。
///
/// ```text
/// xcorr:    A.vocab_idx と B.vocab_idx の差が k 以内なら一致
/// pos_sim:  A.char_pos  と B.char_pos  の差が小さいほど高スコア
/// ```
///
/// ## アルゴリズム
///
/// 1. 文書テキストから gram → 出現文字位置リスト を構築
/// 2. クエリの gram × 文書の gram ペアを走査
/// 3. score += idf(g)² × 1/(1 + min_dist) for g ∈ Q ∩ D
/// 4. 正規化: / union_idf
///
/// 計算量: O(|Q| × avg_positions)   ← O(|Q|×|D|) に対応

use std::collections::HashMap;
use crate::ngram::ngrams;
use crate::idf::Vocab;

/// テキストから gram → [文字開始位置] マップを構築する
///
/// 同一 gram が複数箇所に現れる場合、全位置をリストに格納する。
/// n=2,3,4 の gram を全て登録し、位置は文字インデックス (char offset)。
pub fn gram_positions(text: &str) -> HashMap<String, Vec<usize>> {
    let mut map: HashMap<String, Vec<usize>> = HashMap::new();
    for n in [2usize, 3, 4] {
        // ngrams() が返す gram のインデックス i は文字列内の開始オフセットと等しい
        for (i, g) in ngrams(text, n).into_iter().enumerate() {
            map.entry(g).or_default().push(i);
        }
    }
    map
}

/// クエリテキストから (文字位置, gram) の順序付きリストを返す
pub fn query_ordered_grams(text: &str) -> Vec<(usize, String)> {
    let mut result = Vec::new();
    for n in [2usize, 3, 4] {
        let grams_n = ngrams(text, n);
        for (i, g) in grams_n.into_iter().enumerate() {
            result.push((i, g));
        }
    }
    result
}

/// 位置シフト類似度 (IDF² 加重)
///
/// score = Σ_{g ∈ Q} idf(g)² × 1/(1 + min_{p ∈ pos(g,D)} |q_pos - p|)
///         / union_idf
///
/// クエリの各 gram 出現位置と、文書内の同 gram の最近傍位置との距離を計算。
/// 距離 0 (完全位置一致) → weight=1.0
/// 距離 d → weight=1/(1+d)
///
/// ## 正規化の注意点
///
/// 分子: クエリ gram の出現回数 (occurrence) ベースで積算するため、
///       同一 gram が複数位置に現れるクエリはスコアが大きくなる。
///       分母 (union_idf) は gram_set ベース (集合) のため非対称。
///       これは高頻度クエリ gram の寄与を強調する設計上の選択であり、
///       他手法 (xcorr: set ベース分子) との直接比較では留意が必要。
pub fn positional_sim(
    query_text: &str,
    doc_pos_map: &HashMap<String, Vec<usize>>,
    vocab: &Vocab,
    union_idf: f32,
) -> f32 {
    if union_idf < 1e-9 {
        return 0.0;
    }
    let q_ordered = query_ordered_grams(query_text);
    let mut score = 0.0f32;

    for (q_pos, gram) in &q_ordered {
        if let Some(d_positions) = doc_pos_map.get(gram.as_str()) {
            let idf = vocab.idx.get(gram.as_str())
                .map(|&i| vocab.idf_sq[i])
                .unwrap_or(0.0);
            if idf < 1e-9 {
                continue;
            }
            let min_dist = d_positions.iter()
                .map(|&p| (*q_pos as i64 - p as i64).unsigned_abs() as usize)
                .min()
                .unwrap_or(usize::MAX);
            score += idf / (1.0 + min_dist as f32);
        }
    }

    score / union_idf
}

/// 文書の union_idf を計算する (クエリ gram_set ∪ 文書 gram_set)
pub fn union_idf_for_doc(
    query_text: &str,
    doc_pos_map: &HashMap<String, Vec<usize>>,
    vocab: &Vocab,
) -> f32 {
    use std::collections::BTreeSet;
    use crate::ngram::gram_set;

    let q_grams = gram_set(query_text);
    let d_grams: BTreeSet<String> = doc_pos_map.keys().cloned().collect();

    let mut seen = std::collections::HashSet::new();
    let mut u = 0.0f32;

    for g in q_grams.iter().chain(d_grams.iter()) {
        if seen.insert(g.as_str()) {
            if let Some(&i) = vocab.idx.get(g.as_str()) {
                u += vocab.idf_sq[i];
            }
        }
    }
    u
}
