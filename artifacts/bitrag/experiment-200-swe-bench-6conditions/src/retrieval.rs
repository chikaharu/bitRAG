// E200 retrieval.rs — 1024-bit DocBits + nibble (u4) gram + ハミング距離
// 公理 A0 遵守: f32/f64 一切なし。距離 u32、集計 u64。
//
// 設計: gold_cycle::to_nib_seq + bit_addr(i,g)=(4i+g) mod 1024 の縮約版。
// MVP は n=3 gram のみ (本実装後に bitrag-core を直接依存に切り替え)。

use crate::corpus::Doc;

pub const DOC_BITS: usize = 1024;
pub const DOC_WORDS: usize = DOC_BITS / 64;

#[derive(Clone, Debug)]
pub struct DocBits {
    pub words: [u64; DOC_WORDS],
}

impl DocBits {
    pub fn new() -> Self {
        Self { words: [0u64; DOC_WORDS] }
    }
    #[inline]
    pub fn set(&mut self, bit: usize) {
        let b = bit & (DOC_BITS - 1);
        self.words[b >> 6] |= 1u64 << (b & 63);
    }
    /// ハミング距離 (xnor_l1 と同等の意味で対称差ビット数)
    #[inline]
    pub fn hamming(&self, other: &DocBits) -> u32 {
        let mut acc: u32 = 0;
        for i in 0..DOC_WORDS {
            acc = acc.wrapping_add((self.words[i] ^ other.words[i]).count_ones());
        }
        acc
    }
}

/// バイト列を nibble 列 (u4 × 2 = 1 byte) に展開
fn to_nib_seq(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 2);
    for &b in data {
        out.push(b >> 4);
        out.push(b & 0x0f);
    }
    out
}

/// n=3 gram を 12-bit 値 (u16, 上位 4bit unused) として列挙
fn nib3_grams(nibs: &[u8]) -> impl Iterator<Item = u16> + '_ {
    nibs.windows(3).map(|w| {
        ((w[0] as u16) << 8) | ((w[1] as u16) << 4) | (w[2] as u16)
    })
}

/// DocBits 構築: bit_addr(i, g) = (4*i + g) mod 1024
/// i = gram の出現位置, g = gram 値 (12-bit を 0..4096 で uniform に投影)
pub fn build_doc_bits(bytes: &[u8]) -> DocBits {
    let nibs = to_nib_seq(bytes);
    let mut db = DocBits::new();
    for (i, g) in nib3_grams(&nibs).enumerate() {
        let addr = (4usize.wrapping_mul(i).wrapping_add(g as usize)) & (DOC_BITS - 1);
        db.set(addr);
    }
    db
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub doc_id: String,
    pub sample_id: String,
    pub distance: u32,
}

/// query を corpus 全件と照合し、ハミング距離昇順 top-k を返す
pub fn nibble_retrieve(corpus: &[Doc], query: &[u8], k: usize) -> Vec<Hit> {
    let q_bits = build_doc_bits(query);
    let mut scored: Vec<Hit> = corpus
        .iter()
        .map(|d| {
            let db = build_doc_bits(&d.bytes);
            Hit {
                doc_id: d.id.clone(),
                sample_id: d.sample_id.clone(),
                distance: q_bits.hamming(&db),
            }
        })
        .collect();
    scored.sort_by_key(|h| h.distance);
    scored.truncate(k);
    scored
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::{Doc, DocKind};

    fn d(id: &str, kind: DocKind, bytes: &[u8]) -> Doc {
        Doc {
            id: id.to_string(),
            sample_id: id.to_string(),
            kind,
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn identical_distance_is_zero() {
        let a = build_doc_bits(b"hello world");
        let b = build_doc_bits(b"hello world");
        assert_eq!(a.hamming(&b), 0);
    }

    #[test]
    fn different_distance_positive() {
        let a = build_doc_bits(b"alpha");
        let b = build_doc_bits(b"omega");
        assert!(a.hamming(&b) > 0);
    }

    #[test]
    fn topk_orders_ascending() {
        let corpus = vec![
            d("x", DocKind::Fixed, b"abcdefgh"),
            d("y", DocKind::Fixed, b"qrstuvwxyz"),
            d("z", DocKind::Fixed, b"abcdefgh!"),
        ];
        let top = nibble_retrieve(&corpus, b"abcdefgh", 3);
        assert_eq!(top.len(), 3);
        assert!(top[0].distance <= top[1].distance);
        assert!(top[1].distance <= top[2].distance);
        assert_eq!(top[0].sample_id, "x"); // 完全一致
    }
}
