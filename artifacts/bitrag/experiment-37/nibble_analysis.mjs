// nibble (u4) ベース スコープカウンタ n-gram 解析
//
// テキスト → UTF-8 バイト列 → nibble (4bit) 列
// スコープ ({ }) でカウンタをリセット
// gram = nibble n個の16進数 + "_" + スコープ内出現回数
// 例: `&mut ` → "266d757420_1" (初出), "_2" (2回目 = 二重可変借用!)

import { readFileSync } from 'fs';

const OPEN  = 0x7B;  // '{'
const CLOSE = 0x7D;  // '}'

// ── nibble gram セット構築 ────────────────────────────────────────
// nSizes: nibble 窓サイズ列 (4=2バイト, 6=3バイト, 8=4バイト, 10=5バイト)
// スコープ境界 ({ }) で nibble バッファをフラッシュ + カウンタをリセット
function nibbleGrams(text, nSizes = [4, 6, 8, 10]) {
  const bytes  = Buffer.from(text, 'utf8');
  const grams  = new Set();

  // scopeStack: Map<gramKey, count> のスタック
  const scopeStack = [new Map()];
  const nibBuf = [];  // 現在スコープの nibble バッファ

  for (const b of bytes) {
    // スコープ境界
    if (b === OPEN) {
      nibBuf.length = 0;               // バッファフラッシュ
      scopeStack.push(new Map());      // 新スコープ (カウンタ 0 から)
    } else if (b === CLOSE) {
      nibBuf.length = 0;
      if (scopeStack.length > 1) scopeStack.pop();
    }

    // 常に nibble を追加 (スコープ記号自体も記録)
    nibBuf.push((b >> 4) & 0xF);
    nibBuf.push(b & 0xF);

    const cur = scopeStack[scopeStack.length - 1];

    // 各窓サイズで gram を生成
    for (const n of nSizes) {
      if (nibBuf.length >= n) {
        const window = nibBuf.slice(nibBuf.length - n);
        const key = window.map(v => v.toString(16)).join('');
        const count = (cur.get(key) || 0) + 1;
        cur.set(key, count);
        grams.add(`${key}_${count}`);
      }
    }
  }
  return grams;
}

// ── コーパス読み込み ──────────────────────────────────────────────
const BORROW_CORPUS_RAW = [
  `fn read_only(x: &str) -> usize { x.len() }`,
  `fn mutate(x: &mut Vec<i32>) { x.push(1); }`,
  `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { if x.len() > y.len() { x } else { y } }`,
  `fn first_word<'a>(s: &'a str) -> &'a str { &s[..s.find(' ').unwrap_or(s.len())] }`,
  `struct Important<'a> { part: &'a str }`,
  `impl<'a> Important<'a> { fn level(&self) -> &str { self.part } }`,
  `fn announce<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { println!("{}", y); x }`,
  `fn get<'a>(map: &'a HashMap<String, String>, key: &str) -> Option<&'a String> { map.get(key) }`,
  `fn get_greeting() -> &'static str { "hello" }`,
  `fn increment(n: &mut i32) { *n += 1; }`,
  `fn swap(a: &mut i32, b: &mut i32) { let tmp = *a; *a = *b; *b = tmp; }`,
  `{ let r = &mut v; r.push(42); } v.push(99);`,
  `struct Ctx<'a> { query: &'a str, limit: usize }`,
  `impl<'a> Ctx<'a> { fn new(query: &'a str) -> Self { Ctx { query, limit: 10 } } }`,
  `pub fn retrieve<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> { vec![] }`,
  `let s = String::from("hello"); let t = s.clone();`,
  `fn take(s: String) -> String { s }`,
  `let r = &v; println!("{}", r);`,
  `let r = &mut v; r.push(1);`,
  `let a = &v; let b = &v; println!("{} {}", a, b);`,
  `{ let a = &mut v; a.push(1); } let b = &mut v; b.push(2);`,
];

const projectRaw = readFileSync(
  new URL('./corpus.txt', import.meta.url).pathname, 'utf-8'
).trim().split('\n').filter(l =>
  /(&mut|&'[a-z]|'static|'_|<'[a-z]|fn.*->.*&)/.test(l)
);

const allRaw = [...BORROW_CORPUS_RAW, ...projectRaw];

// known gram 集合
const known = new Set();
for (const doc of allRaw) for (const g of nibbleGrams(doc)) known.add(g);

console.log(`corpus: ${allRaw.length} docs`);
console.log(`known nibble-grams: ${known.size}`);

// nibble キーをASCIIデコードして可読表示
function decodeNibKey(key) {
  const hex = key.replace(/_\d+$/, '');
  const count = key.match(/_(\d+)$/)?.[1] ?? '?';
  let decoded = '';
  for (let i = 0; i < hex.length; i += 2) {
    const byte = parseInt(hex.slice(i, i + 2), 16);
    decoded += (byte >= 0x20 && byte < 0x7F) ? String.fromCharCode(byte) : `\\x${hex.slice(i,i+2)}`;
  }
  return `"${decoded}"×${count}`;
}

// ── NOT 解析 ─────────────────────────────────────────────────────
function notAnalyze(label, code, note = '') {
  const qg = nibbleGrams(code);
  const alien = new Set([...qg].filter(g => !known.has(g)));
  const errRate = alien.size / qg.size;
  const bar = '█'.repeat(Math.round(errRate * 30));

  // count=2 以上の alien gram = スコープ内重複パターン
  const multiAlien = [...alien].filter(g => {
    const m = g.match(/_(\d+)$/);
    return m && parseInt(m[1]) >= 2;
  });
  // count=1 の alien gram (未知パターン)
  const newAlien = [...alien].filter(g => g.endsWith('_1'));

  console.log(`\n【${label}】  error_rate=${(errRate*100).toFixed(1)}%  ${bar}`);
  if (note) console.log(`  ※ ${note}`);
  console.log(`  total grams: ${qg.size}  alien: ${alien.size}`);

  if (multiAlien.length > 0) {
    console.log(`  ★ 重複 alien (count≥2): ${
      multiAlien.slice(0,5).map(decodeNibKey).join('  ')
    }`);
  }
  if (newAlien.length > 0) {
    console.log(`  ○ 未知 alien (count=1): ${
      newAlien.slice(0,4).map(decodeNibKey).join('  ')
    }`);
  }
}

// ── テストケース ──────────────────────────────────────────────────
console.log('\n══ ✅ 正例 ══');
notAnalyze('正常: 単純借用',       `fn read_only(x: &str) -> usize { x.len() }`);
notAnalyze('正常: 可変借用',       `fn mutate(x: &mut Vec<i32>) { x.push(1); }`);
notAnalyze('正常: 寿命アノテーション', `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`);
notAnalyze('正常: 連続不変借用',   `let a = &v; let b = &v; println!("{} {}", a, b);`);

console.log('\n══ ❌ 借用違反 ══');
notAnalyze('❌ 二重可変借用',
  `let a = &mut v; let b = &mut v; a.push(1);`,
  '&mut が同一スコープに2回');
notAnalyze('❌ 不変借用中に変更',
  `let r = &v; v.push(1); println!("{}", r);`,
  '&v を保持したまま v.push');
notAnalyze('❌ ムーブ後に使用',
  `let s = String::from("hi"); let t = s; println!("{}", s);`,
  's はムーブ済み');
notAnalyze('❌ ダングリング参照',
  `fn dangle() -> &String { let s = String::new(); &s }`,
  'ローカルへの参照を返す');

console.log('\n══ ⚠️ 寿命エラー ══');
notAnalyze('⚠️ 寿命省略の曖昧さ',
  `fn pick(x: &str, y: &str) -> &str { x }`,
  '戻り値の寿命が不明');
notAnalyze('⚠️ 寿命より短い変数',
  `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`,
  'tmp は関数終了で drop');
notAnalyze('⚠️ &mut と & の競合',
  `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`,
  '不変スライスを保持したまま push');

// ── サマリ ────────────────────────────────────────────────────────
console.log('\n══ サマリ ══');
const cases = [
  ['✅ 正常: 単純借用',       `fn read_only(x: &str) -> usize { x.len() }`],
  ['✅ 正常: 可変借用',       `fn mutate(x: &mut Vec<i32>) { x.push(1); }`],
  ['✅ 正常: 寿命付き',       `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`],
  ['✅ 正常: 連続不変借用',   `let a = &v; let b = &v; println!("{} {}", a, b);`],
  ['❌ 二重可変借用',         `let a = &mut v; let b = &mut v; a.push(1);`],
  ['❌ 不変借用中に変更',     `let r = &v; v.push(1); println!("{}", r);`],
  ['❌ ムーブ後使用',         `let s = String::from("hi"); let t = s; println!("{}", s);`],
  ['❌ ダングリング参照',     `fn dangle() -> &String { let s = String::new(); &s }`,],
  ['⚠️ 寿命省略の曖昧さ',    `fn pick(x: &str, y: &str) -> &str { x }`],
  ['⚠️ 寿命より短い変数',    `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`],
  ['⚠️ &mut と& の競合',     `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`],
];
for (const [label, code] of cases) {
  const qg = nibbleGrams(code);
  const al = [...qg].filter(g => !known.has(g)).length;
  const mul = [...qg].filter(g => !known.has(g) && parseInt(g.match(/_(\d+)$/)?.[1]??0) >= 2).length;
  const er  = (al / qg.size * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(al/qg.size*30)).padEnd(30);
  const mulMark = mul > 0 ? ` [重複×${mul}]` : '';
  console.log(`  ${er.padStart(5)}%  ${bar}  ${label}${mulMark}`);
}
