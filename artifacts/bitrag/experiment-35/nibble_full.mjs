import { readFileSync, readdirSync, statSync } from 'fs';
import { join } from 'path';

// ── 前処理 ──────────────────────────────────────────────
function normalize(src) {
  return src
    .replace(/\r\n/g, '\n')   // CRLF → LF
    .replace(/\r/g, '\n')     // CR → LF
    .replace(/\u3000/g, ' ')  // 全角スペース → 半角
    .replace(/\t/g, ' ');     // tab → 半角スペース (任意)
}

// ── u4 nibble gram (スコープカウンタ付き) ────────────────
const OPEN  = 0x7B; // {
const CLOSE = 0x7D; // }
const N_SIZES = [4, 6, 8, 10];

function nibbleGrams(text) {
  const bytes  = Buffer.from(normalize(text), 'utf8');
  const grams  = new Set();
  const stack  = [new Map()];  // スコープスタック
  const nib    = [];           // nibble リングバッファ

  for (const b of bytes) {
    if (b === OPEN) {
      nib.length = 0;
      stack.push(new Map());
    } else if (b === CLOSE) {
      nib.length = 0;
      if (stack.length > 1) stack.pop();
    }
    nib.push((b >> 4) & 0xF, b & 0xF);

    const cur = stack[stack.length - 1];
    for (const n of N_SIZES) {
      if (nib.length >= n) {
        const key = nib.slice(nib.length - n).map(v => v.toString(16)).join('');
        const cnt = (cur.get(key) || 0) + 1;
        cur.set(key, cnt);
        grams.add(key + '_' + cnt);
      }
    }
  }
  return grams;
}

// ── ファイル再帰収集 ──────────────────────────────────────
function collectRsFiles(dir) {
  const result = [];
  for (const entry of readdirSync(dir)) {
    const p = join(dir, entry);
    if (statSync(p).isDirectory()) result.push(...collectRsFiles(p));
    else if (p.endsWith('.rs'))   result.push(p);
  }
  return result;
}

// ── corpus 構築 ───────────────────────────────────────────
const CORPUS_DIR = new URL('./github_corpus', import.meta.url).pathname;
const rsFiles    = collectRsFiles(CORPUS_DIR);
console.log(`corpus files: ${rsFiles.length}`);

const known = new Set();
for (const f of rsFiles) {
  const src = readFileSync(f, 'utf-8');
  for (const g of nibbleGrams(src)) known.add(g);
}
console.log(`known nibble-grams: ${known.size.toLocaleString()}\n`);

// ── 評価ケース ────────────────────────────────────────────
function decodeKey(key) {
  const hex = key.replace(/_\d+$/, '');
  const cnt = key.match(/_(\d+)$/)?.[1] ?? '?';
  let s = '';
  for (let i = 0; i < hex.length; i += 2) {
    const b = parseInt(hex.slice(i, i + 2), 16);
    s += (b >= 0x20 && b < 0x7F) ? String.fromCharCode(b) : '.';
  }
  return `"${s}"×${cnt}`;
}

function evaluate(label, code) {
  const qg    = nibbleGrams(code);
  const alien = [...qg].filter(g => !known.has(g));
  const multi = alien.filter(g => parseInt(g.match(/_(\d+)$/)?.[1] ?? 0) >= 2);
  const er    = (alien.length / qg.size * 100).toFixed(1);
  const bar   = '▓'.repeat(Math.round(alien.length / qg.size * 30)).padEnd(30);
  const star  = multi.length
    ? '  ★[' + multi.slice(0, 4).map(decodeKey).join('  ') + ']'
    : '';
  console.log(`${er.padStart(5)}%  ${bar}  ${label}${star}`);
}

// ✅ 正常
evaluate('✅ 正常: 単純借用',     `fn read_only(x: &str) -> usize {\n    x.len()\n}`);
evaluate('✅ 正常: 可変借用',     `fn mutate(x: &mut Vec<i32>) {\n    x.push(1);\n}`);
evaluate('✅ 正常: 寿命付き',     `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {\n    if x.len() > y.len() { x } else { y }\n}`);
evaluate('✅ 正常: 連続不変借用', `fn demo(v: &Vec<i32>) {\n    let a = &v;\n    let b = &v;\n    println!("{} {}", a, b);\n}`);
evaluate('✅ 正常: スコープ分離', `fn scope(v: &mut Vec<i32>) {\n    { let a = &mut *v; a.push(1); }\n    let b = &mut *v; b.push(2);\n}`);

console.log('');

// ❌ 借用違反
evaluate('❌ 二重可変借用',     `fn bad(v: &mut Vec<i32>) {\n    let a = &mut *v;\n    let b = &mut *v;\n    a.push(1);\n}`);
evaluate('❌ 不変借用中に変更', `fn bad(v: &mut Vec<i32>) {\n    let r = &v[0];\n    v.push(1);\n    println!("{}", r);\n}`);
evaluate('❌ ムーブ後使用',     `fn bad() {\n    let s = String::from("hello");\n    let t = s;\n    println!("{}", s);\n}`);
evaluate('❌ ダングリング参照', `fn bad() -> &String {\n    let s = String::new();\n    &s\n}`);

console.log('');

// ⚠️ 寿命エラー
evaluate('⚠️ 寿命省略の曖昧さ', `fn pick(x: &str, y: &str) -> &str {\n    if x.len() > y.len() { x } else { y }\n}`);
evaluate('⚠️ 寿命より短い変数', `fn bad<'a>(x: &'a str) -> &'a str {\n    let tmp = x.to_string();\n    &tmp\n}`);
evaluate('⚠️ &mut と& の競合', `fn bad(v: &mut Vec<i32>) {\n    let r = &v[0];\n    v.push(1);\n    println!("{}", r);\n}`);
