// E200 corpus.rs — 6 条件のコーパス構築
// 公理 A0: f32/f64 禁止。距離 u32, 集計 u64。

#[derive(Clone, Copy, Debug)]
pub enum CorpusMode {
    A, // buggy のみ
    B, // fixed のみ
    C, // 両方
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

/// 6 条件のコーパスを構築する。
/// `with_query=false` のとき、`qid` に一致するサンプルの buggy/fixed を除外する。
pub fn build_corpus(
    samples: &[Sample],
    mode: CorpusMode,
    with_query: bool,
    qid: &str,
) -> Vec<Doc> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        let is_query = s.id == qid;
        if is_query && !with_query {
            continue;
        }
        match mode {
            CorpusMode::A => {
                out.push(Doc {
                    id: format!("{}#buggy", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Buggy,
                    bytes: s.buggy.clone(),
                });
            }
            CorpusMode::B => {
                out.push(Doc {
                    id: format!("{}#fixed", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Fixed,
                    bytes: s.fixed.clone(),
                });
            }
            CorpusMode::C => {
                out.push(Doc {
                    id: format!("{}#buggy", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Buggy,
                    bytes: s.buggy.clone(),
                });
                out.push(Doc {
                    id: format!("{}#fixed", s.id),
                    sample_id: s.id.clone(),
                    kind: DocKind::Fixed,
                    bytes: s.fixed.clone(),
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
        let c = build_corpus(&xs, CorpusMode::A, false, "b");
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|d| d.sample_id != "b"));
    }

    #[test]
    fn b1_includes_query() {
        let xs = vec![s("a"), s("b")];
        let c = build_corpus(&xs, CorpusMode::B, true, "a");
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|d| d.kind == DocKind::Fixed));
    }

    #[test]
    fn c0_two_per_sample_minus_query() {
        let xs = vec![s("a"), s("b"), s("c")];
        let c = build_corpus(&xs, CorpusMode::C, false, "b");
        assert_eq!(c.len(), 4); // a#bug, a#fix, c#bug, c#fix
    }
}
