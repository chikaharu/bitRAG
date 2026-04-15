// 借用・寿命の NOT 解析
// corpus: プロジェクト Rust コード + 手動追加の正例パターン
// query:  各種借用・寿命の違反パターン

import { readFileSync } from 'fs';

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

// ── 借用・寿命の正例コーパス ──────────────────────────────────────
const BORROW_CORPUS = [
  // 基本借用
  `fn read_only(x: &str) -> usize { x.len() }`,
  `fn mutate(x: &mut Vec<i32>) { x.push(1); }`,
  `let r = &v; println!("{}", r);`,
  `let r = &mut v; r.push(1);`,

  // 寿命アノテーション
  `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { if x.len() > y.len() { x } else { y } }`,
  `fn first_word<'a>(s: &'a str) -> &'a str { &s[..s.find(' ').unwrap_or(s.len())] }`,
  `struct Important<'a> { part: &'a str }`,
  `impl<'a> Important<'a> { fn level(&self) -> &str { self.part } }`,
  `fn announce<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { println!("{}", y); x }`,

  // 複数引数の寿命
  `fn get<'a>(map: &'a HashMap<String, String>, key: &str) -> Option<&'a String> { map.get(key) }`,
  `fn join<'a>(a: &'a str, b: &'a str) -> String { format!("{}{}", a, b) }`,

  // 'static
  `fn get_greeting() -> &'static str { "hello" }`,
  `const MSG: &'static str = "constant";`,
  `fn store(s: &'static str) { println!("{}", s); }`,

  // &mut 正しい単一借用
  `fn increment(n: &mut i32) { *n += 1; }`,
  `fn swap(a: &mut i32, b: &mut i32) { let tmp = *a; *a = *b; *b = tmp; }`,
  `{ let r = &mut v; r.push(42); } v.push(99);`,

  // 構造体フィールド
  `struct Ctx<'a> { query: &'a str, limit: usize }`,
  `impl<'a> Ctx<'a> { fn new(query: &'a str) -> Self { Ctx { query, limit: 10 } } }`,
  `pub fn retrieve<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> { vec![] }`,
  `fn top_k<'a>(scores: &[f32], texts: &[&'a str], k: usize) -> Vec<(f32, &'a str)> { vec![] }`,

  // Box / Rc パターン (所有権移動の正例)
  `let s = String::from("hello"); let t = s.clone(); println!("{} {}", s, t);`,
  `fn take(s: String) -> String { s }`,
  `let b: Box<dyn Fn() -> i32> = Box::new(|| 42);`,
];

// プロジェクト corpus から借用・寿命関連フラグメントを追加
const projectCorpus = readFileSync(
  new URL('./corpus.txt', import.meta.url).pathname, 'utf-8'
).trim().split('\n').filter(l =>
  /(&mut|&'[a-z]|'static|'_|<'[a-z]|fn.*->.*&)/.test(l)
);

const allDocs = [...BORROW_CORPUS, ...projectCorpus];

// known_universe 構築
const known = new Set();
for (const doc of allDocs) for (const g of gramSet(doc)) known.add(g);
console.log(`借用corpus: ${allDocs.length} docs (正例${BORROW_CORPUS.length} + project${projectCorpus.length})`);
console.log(`known grams: ${known.size}\n`);

// ── NOT 解析関数 ──────────────────────────────────────────────────
function notAnalyze(label, code, note = '') {
  const qGrams = gramSet(code);
  const alien = new Set([...qGrams].filter(g => !known.has(g)));
  const errRate = alien.size / qGrams.size;

  // 遷移トークンだけ抽出 (エラー場所の手がかり)
  const alienTrans = [...alien].filter(g => g.includes('→'));
  const alienNgram = [...alien].filter(g => !g.startsWith('§'));

  const bar = '█'.repeat(Math.round(errRate * 20));
  console.log(`【${label}】  error_rate=${(errRate*100).toFixed(1)}%  ${bar}`);
  if (note) console.log(`  ※ ${note}`);
  console.log(`  alien n-gram      : ${alienNgram.slice(0,6).join(' | ') || '(なし)'}`);
  console.log(`  alien transition  : ${alienTrans.slice(0,8).join(' | ') || '(なし)'}`);
  console.log();
}

// ── テストケース ──────────────────────────────────────────────────
console.log('══ ✅ 正例 ══\n');
notAnalyze('正常: 単純借用',
  `fn read_only(x: &str) -> usize { x.len() }`);
notAnalyze('正常: 可変借用',
  `fn mutate(x: &mut Vec<i32>) { x.push(1); }`);
notAnalyze('正常: 寿命アノテーション',
  `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`);

console.log('══ ❌ 借用違反 ══\n');

notAnalyze('❌ 二重可変借用',
  `let a = &mut v; let b = &mut v; a.push(1);`,
  '同一変数への &mut が2回 — Rust はコンパイルエラー');

notAnalyze('❌ 不変借用中に変更',
  `let r = &v; v.push(1); println!("{}", r);`,
  '&v (不変) を保持したまま v.push (変更) — 違反');

notAnalyze('❌ ムーブ後に使用',
  `let s = String::from("hi"); let t = s; println!("{}", s);`,
  's はムーブ済み、println! での使用は違反');

notAnalyze('❌ ダングリング参照',
  `fn dangle() -> &String { let s = String::new(); &s }`,
  'ローカル変数への参照を返す — 寿命切れ');

console.log('══ ⚠️ 寿命エラー ══\n');

notAnalyze('⚠️ 寿命省略の曖昧さ (複数入力)',
  `fn pick(x: &str, y: &str) -> &str { x }`,
  '戻り値の寿命がどちらの引数か不明 — コンパイルエラー');

notAnalyze('⚠️ 寿命パラメータ不一致',
  `fn mismatch<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { y }`,
  '戻り値は &\'a を要求するが y は &\'b');

notAnalyze('⚠️ 寿命より短い変数を借用',
  `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`,
  'tmp は関数終了で drop — 寿命 < \'a');

notAnalyze('⚠️ &mut と & の同時存在',
  `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`,
  '不変スライス r を保持したまま push — NLL でも多くの場合エラー');

// ── 正例 vs 違反の error_rate サマリ ─────────────────────────────
console.log('══ サマリ: error_rate の分布 ══');
const cases = [
  ['正常: 単純借用',       `fn read_only(x: &str) -> usize { x.len() }`],
  ['正常: 可変借用',       `fn mutate(x: &mut Vec<i32>) { x.push(1); }`],
  ['正常: 寿命付き',       `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { x }`],
  ['❌ 二重可変借用',      `let a = &mut v; let b = &mut v; a.push(1);`],
  ['❌ 不変中に変更',      `let r = &v; v.push(1); println!("{}", r);`],
  ['❌ ムーブ後使用',      `let s = String::from("hi"); let t = s; println!("{}", s);`],
  ['❌ ダングリング',      `fn dangle() -> &String { let s = String::new(); &s }`],
  ['⚠️ 寿命曖昧',         `fn pick(x: &str, y: &str) -> &str { x }`],
  ['⚠️ 寿命不一致',       `fn mismatch<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { y }`],
  ['⚠️ 寿命短い',         `fn short<'a>(x: &'a str) -> &'a str { let tmp = x.to_string(); &tmp }`],
  ['⚠️ &mut と& 競合',    `fn conflict(v: &mut Vec<i32>) { let r = &v[0]; v.push(1); println!("{}", r); }`],
];
for (const [label, code] of cases) {
  const qg = gramSet(code);
  const al = [...qg].filter(g => !known.has(g)).length;
  const er = (al / qg.size * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(al/qg.size*30)).padEnd(30);
  console.log(`  ${er.padStart(5)}%  ${bar}  ${label}`);
}
