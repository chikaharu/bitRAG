// NOT analysis: query AND NOT(known_universe) = alien grams = 構文エラー指紋
// pseudo=on で遷移トークンも含む

import { readFileSync } from 'fs';

// ── pseudo-gram 実装 (Rust 側と同じロジック) ─────────────────────
function gramSet(text, pseudo = true) {
  const chars = [...text.toLowerCase()];
  const grams = new Set();

  // 通常 n-gram (n=2,3,4)
  for (const n of [2, 3, 4]) {
    for (let i = 0; i <= chars.length - n; i++) {
      grams.add(chars.slice(i, i + n).join(''));
    }
  }

  if (!pseudo) return grams;

  // pseudo-gram: XOR bigram slot + 遷移トークン
  const slotCount = new Array(8).fill(0);
  let prevCp = 0;

  for (const ch of chars) {
    const currCp = ch.codePointAt(0) & 0xff;
    const slot = (prevCp ^ currCp) % 8;

    if (slotCount[slot] === 0) {
      grams.add(`§p${slot}`);          // presence token
    } else {
      const n = Math.min(slotCount[slot], 255);
      grams.add(`§c${slot}_${n}`);     // counter token
    }
    slotCount[slot] = Math.min(slotCount[slot] + 1, 255);

    // 遷移トークン (案B): §{bg1}→{bg2}
    if (prevCp !== 0) {
      const bg1 = String.fromCodePoint(prevCp & 0xff);
      const bg2 = String.fromCodePoint(currCp & 0xff);
      grams.add(`§${bg1}→${bg2}`);
    }

    prevCp = currCp;
  }
  return grams;
}

// ── コーパス読み込み ───────────────────────────────────────────────
const corpusPath = new URL('./corpus.txt', import.meta.url).pathname;
const docs = readFileSync(corpusPath, 'utf-8').trim().split('\n');

// known_universe = OR(all corpus gram sets)
const known = new Set();
for (const doc of docs) {
  for (const g of gramSet(doc, true)) known.add(g);
}
console.log(`corpus: ${docs.length} docs, ${known.size} known grams\n`);

// ── クエリ定義 ────────────────────────────────────────────────────
const queries = [
  { label: 'Q1 正常',         code: 'fn gram_set(text: &str, pseudo: bool) -> BTreeSet<String> { let chars: Vec<char> = text.chars().collect();' },
  { label: 'Q2 引数順逆転',   code: 'fn gram_set(pseudo: bool, text: &str) -> BTreeSet<String> { let chars: Vec<char> = text.chars().collect();' },
  { label: 'Q3 型注釈なし',   code: 'fn gram_set(text: &str) { let chars = text.chars().collect();' },
  { label: 'Q4 SQL文',        code: 'SELECT * FROM users WHERE id = 42 ORDER BY name DESC LIMIT 10' },
  { label: 'Q5 存在しない fn', code: 'fn compress_mode_x(input_json: *const c_char, out_buf: *mut c_char, out_len: usize) -> i32 {' },
  { label: 'Q6 括弧逆転',     code: 'fn foo( ) -> Vec<String> { result.push(x; }' },
  { label: 'Q7 ; 忘れ',       code: 'let x = 42 let y = x + 1;' },
];

// ── NOT 解析 ──────────────────────────────────────────────────────
console.log('══ NOT Analysis: query AND NOT(known_universe) ══\n');

for (const { label, code } of queries) {
  const qGrams  = gramSet(code, true);
  const alien   = new Set([...qGrams].filter(g => !known.has(g)));
  const covered = qGrams.size - alien.size;
  const errRate = alien.size / qGrams.size;

  // alien gram を種別に分類
  const alienNormal     = [...alien].filter(g => !g.startsWith('§'));
  const alienSlot       = [...alien].filter(g => g.startsWith('§p') || g.startsWith('§c'));
  const alienTransition = [...alien].filter(g => g.startsWith('§') && g.includes('→'));

  console.log(`【${label}】`);
  console.log(`  query grams : ${qGrams.size}`);
  console.log(`  covered     : ${covered}  (known)`);
  console.log(`  alien       : ${alien.size}  error_rate = ${(errRate * 100).toFixed(1)}%`);

  if (alienNormal.length > 0) {
    console.log(`  ├─ alien n-gram     : ${alienNormal.slice(0,8).join(' | ')}${alienNormal.length > 8 ? ' ...' : ''}`);
  }
  if (alienSlot.length > 0) {
    console.log(`  ├─ alien slot       : ${alienSlot.slice(0,6).join(' | ')}`);
  }
  if (alienTransition.length > 0) {
    console.log(`  └─ alien transition : ${alienTransition.slice(0,8).join(' | ')}${alienTransition.length > 8 ? ' ...' : ''}`);
  }
  console.log();
}

// ── 差分比較: Q1 vs Q2 の alien 遷移トークン差 ────────────────────
console.log('══ Q1 vs Q2 差分: NOT で引数順逆転を特定 ══\n');
const g1 = gramSet(queries[0].code, true);
const g2 = gramSet(queries[1].code, true);

// Q2 にあって Q1 にない gram = 逆順が生み出した新規 gram
const q2only = [...g2].filter(g => !g1.has(g));
// Q1 にあって Q2 にない gram = 正順でのみ現れる gram
const q1only = [...g1].filter(g => !g2.has(g));

console.log('Q2のみ (逆順固有):');
q2only.filter(g=>g.includes('→')).slice(0,10).forEach(g => console.log('  +', g));
console.log('Q1のみ (正順固有):');
q1only.filter(g=>g.includes('→')).slice(0,10).forEach(g => console.log('  -', g));
