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

// ── トークナイザ ──────────────────────────────────────────────────
function tokenize(rawCode) {
  return rawCode.match(
    /'[a-zA-Z_][a-zA-Z0-9_]*|"[^"]*"|\b\d+\b|[a-zA-Z_][a-zA-Z0-9_]*|[&*:;,<>(){}\[\].!=+\-\/|^%@#~?]/g
  ) || [];
}

// ── グローバル語彙 (キーワード・型・記号のみ) ────────────────────
// 変数/関数名はスコープ語彙で管理するため含まない
let GVOCAB = null;  // Map<固定トークン, id>

function isUserIdent(tok) {
  if (KEYWORDS.has(tok) || PRIM_TYPES.has(tok) ||
      STD_TYPES.has(tok) || STD_MACROS.has(tok)) return false;
  if (tok.startsWith("'")) return false;   // 寿命
  if (!/^[a-zA-Z_]/.test(tok)) return false; // 記号
  return true;
}

function buildVocab(docs) {
  GVOCAB = new Map();
  // グローバル語彙 = キーワード・型・マクロ・記号のみ
  for (const doc of docs) {
    for (const tok of tokenize(doc)) {
      if (isUserIdent(tok)) continue;  // ユーザー識別子はスコープ語彙へ
      const key = tok.startsWith('"') ? '__STR__'
                : /^\d+$/.test(tok)   ? '__NUM__'
                : tok;
      if (!GVOCAB.has(key)) GVOCAB.set(key, GVOCAB.size);
    }
  }
  GVOCAB.set('__UNK__',  GVOCAB.size);
  GVOCAB.set('__DEAD__', GVOCAB.size);  // スコープ切れ変数
}

// ── スコープ語彙による正規化 ──────────────────────────────────────
// スコープごとに観測カウンタを 0 からリセット。
//
// scopeStack の各エントリ:
//   { vars: Map<name, id>, counter: number }
//
// 変数の初出 → 現在スコープの counter を使って v{n} を割り当て、counter++
// 変数の再出 → スコープチェーンを内→外に検索して同じ id を返す
// }  でスコープが閉じると変数は __DEAD__ になる
//
// 結果: 同じスコープの最初の変数は常に v0、二番目は v1 ...
//       外側のスコープから参照された変数はその定義スコープの id を保持
function normalize(code) {
  if (!GVOCAB) throw new Error('buildVocab() を先に呼ぶこと');
  const raw = tokenize(code);

  // 各スコープ: { vars: Map<name,id>, counter: number }
  const scopeStack = [{ vars: new Map(), counter: 0 }];
  // dead: 閉じたスコープの {name→id} (スコープ外参照検出用)
  const deadMap = new Map();  // id (string "scope:local") → true

  // スコープを超えた一意 id のために (scope_depth, local) ペアを使う
  // 表示は "v{local}" のみ — スコープ深さは gram の前後文脈で区別
  const out = [];

  for (const tok of raw) {
    if (tok === '{') {
      scopeStack.push({ vars: new Map(), counter: 0 });
      out.push('{');
      continue;
    }
    if (tok === '}') {
      const closed = scopeStack.pop();
      // 閉じたスコープの変数を dead 登録 (depth:local キー)
      const depth = scopeStack.length;  // 閉じた後の深さ
      for (const [, localId] of closed.vars) {
        deadMap.set(`${depth + 1}:${localId}`, true);
      }
      out.push('}');
      continue;
    }

    if (tok.startsWith('"')) { out.push('__STR__'); continue; }
    if (/^\d+$/.test(tok))   { out.push('__NUM__'); continue; }

    if (isUserIdent(tok)) {
      // スコープチェーンを内側から検索
      let found = null;
      let foundDepth = -1;
      for (let s = scopeStack.length - 1; s >= 0; s--) {
        if (scopeStack[s].vars.has(tok)) {
          found = scopeStack[s].vars.get(tok);
          foundDepth = s;
          break;
        }
      }
      if (found === null) {
        // 初出: 現在スコープに登録 (カウンタは現在スコープ固有)
        const cur = scopeStack[scopeStack.length - 1];
        found = cur.counter++;
        foundDepth = scopeStack.length - 1;
        cur.vars.set(tok, found);
      }
      // dead チェック
      const key = `${foundDepth}:${found}`;
      out.push(deadMap.has(key) ? '__DEAD__' : `v${found}`);
      continue;
    }

    // グローバルトークン
    out.push(GVOCAB.has(tok) ? String(GVOCAB.get(tok)) : tok);
  }

  return out.join(' ');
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

// 1. グローバル語彙をコーパス全体から構築
buildVocab(allRaw);

// 2. 語彙テーブルの先頭を表示
const vocabPreview = [...GVOCAB.entries()].slice(0, 20)
  .map(([tok, id]) => `${id}:${tok}`).join('  ');
console.log(`グローバル語彙サイズ: ${GVOCAB.size}  (先頭20件: ${vocabPreview})`);
console.log();

// 3. known gram 集合を構築
const known = new Set();
for (const doc of allRaw) for (const g of gramSet(doc)) known.add(g);
console.log(`corpus: ${allRaw.length} docs (正例${BORROW_CORPUS_RAW.length} + project${projectRaw.length})`);
console.log(`known token-grams: ${known.size}\n`);

// ── NOT 解析 ─────────────────────────────────────────────────────
// 整数ID → 元トークン の逆引き表 (グローバル語彙のみ; v{n}/__DEAD__ はそのまま)
function makeRevVocab() {
  const rev = new Map();
  for (const [tok, id] of GVOCAB) rev.set(id, tok);
  return rev;
}

// 整数 gram を元トークン列に逆引き (可読性のため)
function decodeGram(gram, rev) {
  return gram.split(' ').map(t => {
    const id = parseInt(t);
    return isNaN(id) ? t : (rev.get(id) ?? `?${t}`);
  }).join(' ');
}

function notAnalyze(label, code, note = '') {
  const rev = makeRevVocab();
  const norm = normalize(code);
  const ids  = norm.split(' ').filter(Boolean);
  const qGrams = gramSet(code);
  const alien = new Set([...qGrams].filter(g => !known.has(g)));
  const errRate = alien.size / qGrams.size;

  const alienGram  = [...alien].filter(g => !g.startsWith('§'));
  const alienTrans = [...alien].filter(g => g.startsWith('§'));
  const bar = '█'.repeat(Math.round(errRate * 30));

  // 整数列 → 元トークン列で表示
  const decoded = ids.map(i => rev.get(parseInt(i)) ?? `?${i}`).join(' ');

  console.log(`【${label}】  error_rate=${(errRate*100).toFixed(1)}%  ${bar}`);
  if (note) console.log(`  ※ ${note}`);
  console.log(`  ids     : ${ids.join(' ')}`);
  console.log(`  decoded : ${decoded}`);
  // alien gram を逆引きして表示
  const alienDec = alienGram.slice(0, 4).map(g => `[${decodeGram(g, rev)}]`).join('  ');
  console.log(`  alien   : ${alienDec || '(なし)'}`);
  if (alienTrans.length > 0)
    console.log(`  alien § : ${alienTrans.slice(0,6).join(' | ')}`);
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
