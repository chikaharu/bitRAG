// E200 corpus.rs — 6 条件のコーパス構築
// 公理 A0: f32/f64 禁止。距離 u32, 集計 u64。

#[derive(Clone, Copy, Debug)]
pub enum CorpusMode {
    A, // buggy のみ
    B, // fixed のみ
    C, // 両方
}

/// クエリを corpus に追加するときのビット演算変換
/// (-0 では適用されない; -1 でのみ意味を持つ)
#[derive(Clone, Copy, Debug)]
pub enum QueryAugment {
    Raw,  // そのまま追加
    Not,  // 各 byte b → ~b
    Nor,  // (b[i], b[i+1 mod n]) ペアで ~(a | b)
    Xnor, // 同上で ~(a ^ b)
    Xor,  // 同上で a ^ b
}

impl QueryAugment {
    pub fn label(self) -> &'static str {
        match self {
            QueryAugment::Raw => "raw",
            QueryAugment::Not => "not",
            QueryAugment::Nor => "nor",
            QueryAugment::Xnor => "xnor",
            QueryAugment::Xor => "xor",
        }
    }
}

fn pairwise_rot1<F: Fn(u8, u8) -> u8>(q: &[u8], f: F) -> Vec<u8> {
    if q.is_empty() {
        return Vec::new();
    }
    let n = q.len();
    (0..n).map(|i| f(q[i], q[(i + 1) % n])).collect()
}

pub fn apply_augment(q: &[u8], aug: QueryAugment) -> Vec<u8> {
    match aug {
        QueryAugment::Raw => q.to_vec(),
        QueryAugment::Not => q.iter().map(|b| !b).collect(),
        QueryAugment::Nor => pairwise_rot1(q, |a, b| !(a | b)),
        QueryAugment::Xnor => pairwise_rot1(q, |a, b| !(a ^ b)),
        QueryAugment::Xor => pairwise_rot1(q, |a, b| a ^ b),
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub id: String,
    pub buggy: Vec<u8>,
    pub fixed: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub id: String,        // "<sample_id>#buggy" or "#fixed"
    pub sample_id: String, // 元 sample id
    pub kind: DocKind,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocKind {
    Buggy,
    Fixed,
}

/// 6 条件 + augment のコーパスを構築する。
/// `with_query=false` のとき、`qid` に一致するサンプルの buggy/fixed を除外する (augment は無視)。
/// `with_query=true` のとき、qid 一致サンプルの bytes に `aug` を適用してから corpus に入れる。
pub fn build_corpus(
    samples: &[Sample],
    mode: CorpusMode,
    with_query: bool,
    qid: &str,
    aug: QueryAugment,
) -> Vec<Doc> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        let is_query = s.id == qid;
        if is_query && !with_query {
            continue;
        }
        let (buggy_bytes, fixed_bytes) = if is_query {
            (apply_augment(&s.buggy, aug), apply_augment(&s.fixed, aug))
        } else {
            (s.buggy.clone(), s.fixed.clone())
        };
        match mode {
            CorpusMode::A => {
                out.push(Doc {
                    id: format!("{}#buggy", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Buggy,
                    bytes: buggy_bytes,
                });
            }
            CorpusMode::B => {
                out.push(Doc {
                    id: format!("{}#fixed", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Fixed,
                    bytes: fixed_bytes,
                });
            }
            CorpusMode::C => {
                out.push(Doc {
                    id: format!("{}#buggy", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Buggy,
                    bytes: buggy_bytes,
                });
                out.push(Doc {
                    id: format!("{}#fixed", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Fixed,
                    bytes: fixed_bytes,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(id: &str) -> Sample {
        Sample {
            id: id.to_string(),
            buggy: format!("BUG{}", id).into_bytes(),
            fixed: format!("FIX{}", id).into_bytes(),
        }
    }

    #[test]
    fn a0_excludes_query() {
        let xs = vec![s("a"), s("b"), s("c")];
        let c = build_corpus(&xs, CorpusMode::A, false, "b", QueryAugment::Raw);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|d| d.sample_id != "b"));
    }

    #[test]
    fn b1_includes_query() {
        let xs = vec![s("a"), s("b")];
        let c = build_corpus(&xs, CorpusMode::B, true, "a", QueryAugment::Raw);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|d| d.kind == DocKind::Fixed));
    }

    #[test]
    fn c0_two_per_sample_minus_query() {
        let xs = vec![s("a"), s("b"), s("c")];
        let c = build_corpus(&xs, CorpusMode::C, false, "b", QueryAugment::Raw);
        assert_eq!(c.len(), 4); // a#bug, a#fix, c#bug, c#fix
    }

    #[test]
    fn augment_not_inverts_bytes() {
        let q = vec![0x00u8, 0xFF, 0xAA];
        let g = apply_augment(&q, QueryAugment::Not);
        assert_eq!(g, vec![0xFF, 0x00, 0x55]);
    }

    #[test]
    fn augment_xor_pair_rot1() {
        let q = vec![0x12u8, 0x34, 0x56];
        let g = apply_augment(&q, QueryAugment::Xor);
        // (0x12^0x34, 0x34^0x56, 0x56^0x12)
        assert_eq!(g, vec![0x12 ^ 0x34, 0x34 ^ 0x56, 0x56 ^ 0x12]);
    }

    #[test]
    fn augment_b1_with_not_changes_bytes() {
        let xs = vec![s("a"), s("b")];
        let raw = build_corpus(&xs, CorpusMode::B, true, "a", QueryAugment::Raw);
        let notted = build_corpus(&xs, CorpusMode::B, true, "a", QueryAugment::Not);
        let q_raw = raw.iter().find(|d| d.sample_id == "a").unwrap();
        let q_not = notted.iter().find(|d| d.sample_id == "a").unwrap();
        assert_ne!(q_raw.bytes, q_not.bytes);
        // 他サンプルは変わらない
        let other_raw = raw.iter().find(|d| d.sample_id == "b").unwrap();
        let other_not = notted.iter().find(|d| d.sample_id == "b").unwrap();
        assert_eq!(other_raw.bytes, other_not.bytes);
    }
}
