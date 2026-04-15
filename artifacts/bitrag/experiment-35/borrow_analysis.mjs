// 借用・寿命の NOT 解析 — トークンレベル n-gram 版
// 文字 n-gram → トークン n-gram (n=2,3,4) に変更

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

// ── トークナイザ (正規化前の生コードに適用) ──────────────────────
function tokenize(rawCode) {
  return rawCode.match(
    /'[a-zA-Z_][a-zA-Z0-9_]*|"[^"]*"|\b\d+\b|[a-zA-Z_][a-zA-Z0-9_]*|[&*:;,<>(){}\[\].!=+\-\/|^%@#~?]/g
  ) || [];
}

// 識別子を観測順で v0, v1, v2 ... に番号付け
// キーワード・型・マクロはそのまま保持
function normalize(code) {
  const raw = tokenize(code);
  const idMap = new Map();   // 識別子 → v{n}
  let counter = 0;

  return raw.map(tok => {
    // 文字列リテラル
    if (tok.startsWith('"')) return 'STR';
    // 数値リテラル
    if (/^\d+$/.test(tok)) return 'NUM';
    // 寿命アノテーション ('a, 'static, '_)
    if (tok.startsWith("'")) return tok;
    // 演算子・区切り文字 (1文字の記号)
    if (!/[a-zA-Z_]/.test(tok)) return tok;
    // Rust キーワード・プリミティブ型・標準型・マクロ → そのまま
    if (KEYWORDS.has(tok) || PRIM_TYPES.has(tok) || STD_TYPES.has(tok) || STD_MACROS.has(tok)) return tok;
    // ユーザー定義型 (先頭大文字) → TYPE{n}
    if (/^[A-Z]/.test(tok)) {
      if (!idMap.has(tok)) idMap.set(tok, counter++);
      return `T${idMap.get(tok)}`;
    }
    // ユーザー識別子 → v{n} (観測順)
    if (!idMap.has(tok)) idMap.set(tok, counter++);
    return `v${idMap.get(tok)}`;
  }).join(' ');
}

// ── トークン n-gram + pseudo 遷移 ────────────────────────────────
function gramSet(code, pseudo = true) {
  const tokens = normalize(code).split(' ').filter(Boolean);
  const grams = new Set();

  // トークン n-gram (n=2,3,4)
  for (const n of [2, 3, 4]) {
    for (let i = 0; i <= tokens.length - n; i++) {
      grams.add(tokens.slice(i, i + n).join(' '));
    }
  }

  // pseudo: 隣接トークンペアの遷移 (§T1→T2)
  if (pseudo) {
    for (let i = 0; i < tokens.length - 1; i++) {
      grams.add(`§${tokens[i]}→${tokens[i+1]}`);
    }
  }

  return grams;
}

// ── 借用・寿命の正例コーパス ──────────────────────────────────────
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
  // 正例: 非 mut の二回借用 (これは合法)
  `let a = &v; let b = &v; println!("{} {}", a, b);`,
  // 正例: ブロックで借用を切る
  `{ let a = &mut v; a.push(1); } let b = &mut v; b.push(2);`,
];

const projectRaw = readFileSync(
  new URL('./corpus.txt', import.meta.url).pathname, 'utf-8'
).trim().split('\n').filter(l =>
  /(&mut|&'[a-z]|'static|'_|<'[a-z]|fn.*->.*&)/.test(l)
);

const allRaw = [...BORROW_CORPUS_RAW, ...projectRaw];
const known = new Set();
for (const doc of allRaw) for (const g of gramSet(doc)) known.add(g);
console.log(`corpus: ${allRaw.length} docs (正例${BORROW_CORPUS_RAW.length} + project${projectRaw.length})`);
console.log(`known token-grams: ${known.size}\n`);

// ── NOT 解析 ─────────────────────────────────────────────────────
function notAnalyze(label, code, note = '') {
  const norm = normalize(code);
  const tokens = norm.split(' ').filter(Boolean);
  const qGrams = gramSet(code);
  const alien = new Set([...qGrams].filter(g => !known.has(g)));
  const errRate = alien.size / qGrams.size;

  const alienTrans = [...alien].filter(g => g.startsWith('§'));
  const alienGram  = [...alien].filter(g => !g.startsWith('§'));
  const bar = '█'.repeat(Math.round(errRate * 30));

  console.log(`【${label}】  error_rate=${(errRate*100).toFixed(1)}%  ${bar}`);
  if (note) console.log(`  ※ ${note}`);
  console.log(`  tokens    : ${tokens.join(' ')}`);
  console.log(`  alien gram: ${alienGram.slice(0,5).join(' | ') || '(なし)'}`);
  console.log(`  alien →   : ${alienTrans.slice(0,8).join(' | ') || '(なし)'}`);
  console.log();
}

console.log('══ ✅ 正例 ══\n');
notAnalyze('正常: 単純借用',       `fn read_only(x: &str) -> usize { x.len() }`);
notAnalyze('正常: 可変借用',       `fn mutate(x: &mut Vec<i32>) { x.push(1); }`);
notAnalyze('正常: 寿命アノテーション', `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`);
notAnalyze('正常: 連続不変借用',   `let a = &v; let b = &v; println!("{} {}", a, b);`);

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
  "戻り値は &'a だが y は &'b");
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
  ['✅ 正常: 連続不変借用',   `let a = &v; let b = &v; println!("{} {}", a, b);`],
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
  const qg = gramSet(code);
  const al = [...qg].filter(g => !known.has(g)).length;
  const er = (al / qg.size * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(al/qg.size*30)).padEnd(30);
  console.log(`  ${er.padStart(5)}%  ${bar}  ${label}`);
}
