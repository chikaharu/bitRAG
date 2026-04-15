// 借用・寿命の NOT 解析 — 識別子正規化版
// 関数名 → FN, 変数名 → 型カテゴリ (INT / STR / VEC / BOOL / VAR)

import { readFileSync } from 'fs';

// ── 識別子正規化 ──────────────────────────────────────────────────
const KEYWORDS = new Set([
  'fn','let','mut','pub','impl','struct','enum','for','if','else','return',
  'where','use','mod','self','Self','super','crate','match','while','loop',
  'break','continue','in','as','type','trait','dyn','move','unsafe','async',
  'await','static','const','ref','true','false',
]);
const PRIM_TYPES = new Set([
  'i8','i16','i32','i64','i128','isize',
  'u8','u16','u32','u64','u128','usize',
  'f32','f64','bool','char','str',
]);
const STD_TYPES = new Set([
  'String','Vec','Box','Option','Result','Some','None','Ok','Err',
  'HashMap','BTreeMap','BTreeSet','HashSet','Arc','Rc','Cow',
]);
const STD_MACROS = new Set([
  'println','eprintln','format','panic','assert','assert_eq','vec','todo',
  'unimplemented','unreachable','dbg','write','writeln',
]);

// 変数名をその型カテゴリに対応したトークンへ置換
// ヒューリスティック: 直後の型アノテーションや初期化式から推定
function normalize(code) {
  // まず fn 直後の識別子を FN へ
  let s = code.replace(/\bfn\s+([a-z_][a-zA-Z0-9_]*)/g, 'fn FN');

  // トークン単位で置換
  s = s.replace(/\b([a-zA-Z_][a-zA-Z0-9_]*)\b/g, (match) => {
    if (KEYWORDS.has(match))   return match;   // Rust キーワード: そのまま
    if (PRIM_TYPES.has(match)) return match;   // プリミティブ型: そのまま
    if (STD_TYPES.has(match))  return match;   // 標準ライブラリ型: そのまま
    if (STD_MACROS.has(match)) return match;   // 標準マクロ: そのまま
    if (match === 'FN')        return 'FN';    // 正規化済み関数名
    if (/^[A-Z]/.test(match))  return 'TYPE';  // ユーザー定義型 → TYPE
    // ユーザー変数・引数: 小文字スネークケース → INT (汎用スカラー)
    return 'INT';
  });

  // 数値リテラルも INT へ
  s = s.replace(/\b\d+\b/g, 'INT');
  // 文字列リテラルは STR へ
  s = s.replace(/"[^"]*"/g, 'STR');
  // 寿命 'a 'b 'static は保持
  // lifetime 'identifier はそのまま (' はマッチしない)

  return s;
}

// ── gram 抽出 (pseudo=on) ─────────────────────────────────────────
function gramSet(text, pseudo = true) {
  const chars = [...text.toLowerCase()];
  const grams = new Set();
  for (const n of [2, 3, 4]) {
    for (let i = 0; i <= chars.length - n; i++)
      grams.add(chars.slice(i, i + n).join(''));
  }
  if (!pseudo) return grams;
  const slotCount = new Array(8).fill(0);
  let prevCp = 0;
  for (const ch of chars) {
    const currCp = ch.codePointAt(0) & 0xff;
    const slot = (prevCp ^ currCp) % 8;
    grams.add(slotCount[slot] === 0 ? `§p${slot}` : `§c${slot}_${Math.min(slotCount[slot],255)}`);
    slotCount[slot] = Math.min(slotCount[slot] + 1, 255);
    if (prevCp !== 0) grams.add(`§${String.fromCodePoint(prevCp&0xff)}→${String.fromCodePoint(currCp&0xff)}`);
    prevCp = currCp;
  }
  return grams;
}

// ── 借用・寿命の正例コーパス (正規化後に登録) ────────────────────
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
  `const MSG: &'static str = "constant";`,
  `fn increment(n: &mut i32) { *n += 1; }`,
  `fn swap(a: &mut i32, b: &mut i32) { let tmp = *a; *a = *b; *b = tmp; }`,
  `{ let r = &mut v; r.push(42); } v.push(99);`,
  `struct Ctx<'a> { query: &'a str, limit: usize }`,
  `impl<'a> Ctx<'a> { fn new(query: &'a str) -> Self { Ctx { query, limit: 10 } } }`,
  `pub fn retrieve<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> { vec![] }`,
  `fn top_k<'a>(scores: &[f32], texts: &[&'a str], k: usize) -> Vec<(f32, &'a str)> { vec![] }`,
  `let s = String::from("hello"); let t = s.clone(); println!("{} {}", s, t);`,
  `fn take(s: String) -> String { s }`,
  `let r = &v; println!("{}", r);`,
  `let r = &mut v; r.push(1);`,
];

// プロジェクト corpus から借用・寿命関連フラグメント
const projectRaw = readFileSync(
  new URL('./corpus.txt', import.meta.url).pathname, 'utf-8'
).trim().split('\n').filter(l =>
  /(&mut|&'[a-z]|'static|'_|<'[a-z]|fn.*->.*&)/.test(l)
);

// 全コーパスを正規化して登録
const allRaw = [...BORROW_CORPUS_RAW, ...projectRaw];
const known = new Set();
for (const doc of allRaw) {
  for (const g of gramSet(normalize(doc))) known.add(g);
}
console.log(`corpus: ${allRaw.length} docs (正例${BORROW_CORPUS_RAW.length} + project${projectRaw.length})`);
console.log(`known grams: ${known.size}\n`);

// ── NOT 解析 ─────────────────────────────────────────────────────
function notAnalyze(label, code, note = '') {
  const norm = normalize(code);
  const qGrams = gramSet(norm);
  const alien = new Set([...qGrams].filter(g => !known.has(g)));
  const errRate = alien.size / qGrams.size;

  const alienTrans = [...alien].filter(g => g.includes('→'));
  const alienNgram = [...alien].filter(g => !g.startsWith('§'));
  const bar = '█'.repeat(Math.round(errRate * 20));

  console.log(`【${label}】  error_rate=${(errRate*100).toFixed(1)}%  ${bar}`);
  if (note) console.log(`  ※ ${note}`);
  console.log(`  正規化後: ${norm.slice(0, 90)}`);
  console.log(`  alien n-gram     : ${alienNgram.slice(0,6).join(' | ') || '(なし)'}`);
  console.log(`  alien transition : ${alienTrans.slice(0,8).join(' | ') || '(なし)'}`);
  console.log();
}

console.log('══ ✅ 正例 ══\n');
notAnalyze('正常: 単純借用',     `fn read_only(x: &str) -> usize { x.len() }`);
notAnalyze('正常: 可変借用',     `fn mutate(x: &mut Vec<i32>) { x.push(1); }`);
notAnalyze('正常: 寿命アノテーション', `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`);

console.log('══ ❌ 借用違反 ══\n');
notAnalyze('❌ 二重可変借用',
  `let a = &mut v; let b = &mut v; a.push(1);`,
  '同一変数への &mut が2回');
notAnalyze('❌ 不変借用中に変更',
  `let r = &v; v.push(1); println!("{}", r);`,
  '&v (不変) を保持したまま v.push');
notAnalyze('❌ ムーブ後に使用',
  `let s = String::from("hi"); let t = s; println!("{}", s);`,
  's はムーブ済み');
notAnalyze('❌ ダングリング参照',
  `fn dangle() -> &String { let s = String::new(); &s }`,
  'ローカル変数への参照を返す');

console.log('══ ⚠️ 寿命エラー ══\n');
notAnalyze('⚠️ 寿命省略の曖昧さ',
  `fn pick(x: &str, y: &str) -> &str { x }`,
  '戻り値の寿命が不明');
notAnalyze('⚠️ 寿命パラメータ不一致',
  `fn mismatch<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { y }`,
  '戻り値は &\'a だが y は &\'b');
notAnalyze('⚠️ 寿命より短い変数を借用',
  `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`,
  'tmp は関数終了で drop');
notAnalyze('⚠️ &mut と & の競合',
  `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`,
  '不変スライス r を保持したまま push');

// ── サマリ ────────────────────────────────────────────────────────
console.log('══ サマリ ══');
const cases = [
  ['✅ 正常: 単純借用',       `fn read_only(x: &str) -> usize { x.len() }`],
  ['✅ 正常: 可変借用',       `fn mutate(x: &mut Vec<i32>) { x.push(1); }`],
  ['✅ 正常: 寿命付き',       `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`],
  ['❌ 二重可変借用',         `let a = &mut v; let b = &mut v; a.push(1);`],
  ['❌ 不変借用中に変更',     `let r = &v; v.push(1); println!("{}", r);`],
  ['❌ ムーブ後使用',         `let s = String::from("hi"); let t = s; println!("{}", s);`],
  ['❌ ダングリング参照',     `fn dangle() -> &String { let s = String::new(); &s }`],
  ['⚠️ 寿命省略の曖昧さ',    `fn pick(x: &str, y: &str) -> &str { x }`],
  ['⚠️ 寿命不一致',          `fn mismatch<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { y }`],
  ['⚠️ 寿命より短い変数',    `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`],
  ['⚠️ &mut と& の競合',     `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`],
];
for (const [label, code] of cases) {
  const qg = gramSet(normalize(code));
  const al = [...qg].filter(g => !known.has(g)).length;
  const er = (al / qg.size * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(al/qg.size*30)).padEnd(30);
  console.log(`  ${er.padStart(5)}%  ${bar}  ${label}`);
}
