import { ALL_TAGS } from "./corpus";

const TAG_INDEX = new Map<string, number>(ALL_TAGS.map((t, i) => [t, i]));

export function setToBitArray(tagSet: Set<string>): Uint8Array {
  const bits = new Uint8Array(ALL_TAGS.length);
  for (const tag of tagSet) {
    const idx = TAG_INDEX.get(tag);
    if (idx !== undefined) bits[idx] = 1;
  }
  return bits;
}

/**
 * gram集合 → 64bit固定サイズのハッシュフィンガープリント
 * 各gramを多項式ハッシュで 0..size-1 にマップし対応ビットを立てる
 */
export function gramSetToBitArray(grams: Set<string>, size = 64): Uint8Array {
  const bits = new Uint8Array(size);
  for (const g of grams) {
    let h = 5381;
    for (const c of Array.from(g)) {
      h = ((h << 5) + h + c.charCodeAt(0)) & 0x7fffffff;
    }
    bits[Math.abs(h) % size] = 1;
    // 2本目のハッシュで分散を改善
    let h2 = 0;
    for (const c of Array.from(g)) {
      h2 = (h2 * 31 + c.charCodeAt(0)) & 0x7fffffff;
    }
    bits[Math.abs(h2) % size] = 1;
  }
  return bits;
}

export function bitArrayToString(bits: Uint8Array, maxLen = 64): string {
  return Array.from(bits.slice(0, maxLen)).join("") + (bits.length > maxLen ? "…" : "");
}

export function hammingWeight(bits: Uint8Array): number {
  return bits.reduce((s, b) => s + b, 0);
}

export function tagIndexFor(tag: string): number {
  return TAG_INDEX.get(tag) ?? -1;
}

export function ALL_TAG_LIST(): string[] {
  return ALL_TAGS;
}
