// 2bit サイン埋込
//
// 1 値 = 2bit:
//   01 (=1) → +1
//   00 (=0) →  0
//   10 (=2) → -1
//   11 (=3) → スペア (予約)
//
// 1024bit = [u64;16] = 128byte に 512 値が詰まる。

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign2 {
    Plus,
    Zero,
    Minus,
    Spare,
}

impl Sign2 {
    /// 2bit 表現に変換 (0..=3)。
    #[inline]
    pub const fn to_bits(self) -> u8 {
        match self {
            Sign2::Plus => 0b01,
            Sign2::Zero => 0b00,
            Sign2::Minus => 0b10,
            Sign2::Spare => 0b11,
        }
    }

    /// 2bit (下位 2bit のみ参照) から復元。
    #[inline]
    pub const fn from_bits(b: u8) -> Self {
        match b & 0b11 {
            0b01 => Sign2::Plus,
            0b00 => Sign2::Zero,
            0b10 => Sign2::Minus,
            _ => Sign2::Spare,
        }
    }

    /// 整数 -1 / 0 / +1 への投影 (Spare は 0)。
    #[inline]
    pub const fn to_i8(self) -> i8 {
        match self {
            Sign2::Plus => 1,
            Sign2::Zero => 0,
            Sign2::Minus => -1,
            Sign2::Spare => 0,
        }
    }
}

impl fmt::Display for Sign2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = match self {
            Sign2::Plus => '+',
            Sign2::Zero => '0',
            Sign2::Minus => '-',
            Sign2::Spare => '*',
        };
        write!(f, "{c}")
    }
}

/// 1024bit = 512 値のサイン2bit ブロック。
pub const VALUES_PER_BLOCK: usize = 512;
pub const BLOCK_BYTES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sign2Block(pub [u64; 16]);

impl Sign2Block {
    pub const ZERO: Sign2Block = Sign2Block([0u64; 16]);

    /// 値 i (0..512) を取り出す。byte = i/4, シフト = (i%4)*2 (LSB から)。
    #[inline]
    pub fn get(&self, i: usize) -> Sign2 {
        debug_assert!(i < VALUES_PER_BLOCK);
        let byte = self.byte_at(i / 4);
        let shift = (i % 4) * 2;
        Sign2::from_bits(byte >> shift)
    }

    /// 値 i (0..512) を書き込む。
    #[inline]
    pub fn set(&mut self, i: usize, v: Sign2) {
        debug_assert!(i < VALUES_PER_BLOCK);
        let bi = i / 4;
        let shift = (i % 4) * 2;
        let mut bytes = self.to_bytes();
        let cleared = bytes[bi] & !(0b11u8 << shift);
        bytes[bi] = cleared | (v.to_bits() << shift);
        *self = Self::from_bytes(&bytes);
    }

    fn byte_at(&self, bi: usize) -> u8 {
        let w = self.0[bi / 8];
        let j = bi % 8;
        ((w >> (56 - j * 8)) & 0xff) as u8
    }

    fn to_bytes(&self) -> [u8; BLOCK_BYTES] {
        let mut buf = [0u8; BLOCK_BYTES];
        for i in 0..16 {
            let w = self.0[i];
            for j in 0..8 {
                buf[i * 8 + j] = ((w >> (56 - j * 8)) & 0xff) as u8;
            }
        }
        buf
    }

    fn from_bytes(buf: &[u8; BLOCK_BYTES]) -> Self {
        let mut words = [0u64; 16];
        for i in 0..16 {
            let mut w = 0u64;
            for j in 0..8 {
                w = (w << 8) | (buf[i * 8 + j] as u64);
            }
            words[i] = w;
        }
        Sign2Block(words)
    }
}

/// Sign2 列を Sign2Block 列にパック (1 ブロック 512 値、末尾は Spare 埋め)。
pub fn pack(values: &[Sign2]) -> Vec<Sign2Block> {
    let mut blocks = Vec::with_capacity(values.len().div_ceil(VALUES_PER_BLOCK));
    for chunk in values.chunks(VALUES_PER_BLOCK) {
        let mut blk = Sign2Block::ZERO;
        for (i, v) in chunk.iter().enumerate() {
            blk.set(i, *v);
        }
        for i in chunk.len()..VALUES_PER_BLOCK {
            blk.set(i, Sign2::Spare);
        }
        blocks.push(blk);
    }
    blocks
}

/// Sign2Block 列を `len` 個の Sign2 値にアンパック。
pub fn unpack(blocks: &[Sign2Block], len: usize) -> Vec<Sign2> {
    let mut out = Vec::with_capacity(len);
    'outer: for blk in blocks {
        for i in 0..VALUES_PER_BLOCK {
            if out.len() == len {
                break 'outer;
            }
            out.push(blk.get(i));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_roundtrip() {
        for v in [Sign2::Plus, Sign2::Zero, Sign2::Minus, Sign2::Spare] {
            assert_eq!(Sign2::from_bits(v.to_bits()), v);
        }
        assert_eq!(Sign2::Plus.to_bits(), 0b01);
        assert_eq!(Sign2::Zero.to_bits(), 0b00);
        assert_eq!(Sign2::Minus.to_bits(), 0b10);
        assert_eq!(Sign2::Spare.to_bits(), 0b11);
    }

    #[test]
    fn to_i8_projection() {
        assert_eq!(Sign2::Plus.to_i8(), 1);
        assert_eq!(Sign2::Zero.to_i8(), 0);
        assert_eq!(Sign2::Minus.to_i8(), -1);
        assert_eq!(Sign2::Spare.to_i8(), 0);
    }

    #[test]
    fn block_get_set_each_position() {
        let mut blk = Sign2Block::ZERO;
        for i in 0..VALUES_PER_BLOCK {
            let v = match i % 4 {
                0 => Sign2::Plus,
                1 => Sign2::Zero,
                2 => Sign2::Minus,
                _ => Sign2::Spare,
            };
            blk.set(i, v);
        }
        for i in 0..VALUES_PER_BLOCK {
            let expected = match i % 4 {
                0 => Sign2::Plus,
                1 => Sign2::Zero,
                2 => Sign2::Minus,
                _ => Sign2::Spare,
            };
            assert_eq!(blk.get(i), expected, "pos {i}");
        }
    }

    #[test]
    fn pack_unpack_roundtrip() {
        let mut values: Vec<Sign2> = Vec::new();
        for i in 0..1500 {
            values.push(match i % 4 {
                0 => Sign2::Plus,
                1 => Sign2::Zero,
                2 => Sign2::Minus,
                _ => Sign2::Spare,
            });
        }
        let packed = pack(&values);
        assert_eq!(packed.len(), 3); // 1500 < 3*512
        let back = unpack(&packed, values.len());
        assert_eq!(back, values);
    }

    #[test]
    fn capacity_512_per_block() {
        assert_eq!(VALUES_PER_BLOCK, 512);
        assert_eq!(BLOCK_BYTES * 4, VALUES_PER_BLOCK);
    }
}
