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

export function bitArrayToString(bits: Uint8Array, maxLen = 40): string {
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
