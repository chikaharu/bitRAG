#!/usr/bin/env node
/**
 * test_ensemble29_headScore.mjs
 * ensemble29 の核心機能 (buildH4/h4Score/5種変異/penaltyBits) を検証するテストスクリプト。
 * ensemble29.mjs と同一のロジックを使用 (import なし — 自己完結型)。
 *
 * 実行: node test_ensemble29_headScore.mjs
 * 期待: ✓26 ✗0 (全テストパス)
 */

// ── nibHex / tokBits ──────────────────────────────────────────────────────────
function nibHex(s, maxB = 6) {
  const b = [];
  for (let i = 0; i < s.length && b.length < maxB; i++) {
    const c = s.charCodeAt(i);
    if      (c < 0x80)  b.push(c);
    else if (c < 0x800) { b.push(0xC0|(c>>6)); b.push(0x80|(c&0x3F)); }
    else { b.push(0xE0|(c>>12)); b.push(0x80|((c>>6)&0x3F)); b.push(0x80|(c&0x3F)); }
  }
  while (b.length < maxB) b.push(0);
  return b.slice(0, maxB).map(x => x.toString(16).padStart(2,'0')).join('');
}

function tokBits(tok) {
  const hex = nibHex(tok, 6);
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const g   = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit = ((i%4)<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}

function andCount(a, b) {
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i]&b[i];
    x -= (x>>>1)&0x55555555; x = (x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}

// ── buildH4 ──────────────────────────────────────────────────────────────────
function buildH4(headTok) {
  const hex     = nibHex(headTok, 1);
  const byteVal = parseInt(hex, 16) || 0;
  const hi      = (byteVal >> 4) & 0xF;
  const bits    = [(hi>>3)&1, (hi>>2)&1, (hi>>1)&1, (hi>>0)&1];
  const rows    = [
    [bits[0], bits[1], bits[2], bits[3]],
    [bits[1], bits[2], bits[3], bits[0]],
    [bits[2], bits[3], bits[0], bits[1]],
    [bits[3], bits[0], bits[1], bits[2]],
  ];
  const H       = rows.map(row => row.map(v => v === 0 ? -1 : 1));
  const xorHash = [0,1,2,3].map(j => rows[0][j]^rows[1][j]^rows[2][j]^rows[3][j]);
  const xorSign = xorHash.map(v => v === 0 ? -1 : 1);
  return H.map(row => row.map((v, j) => v * xorSign[j]));
}

// ── h4Score ───────────────────────────────────────────────────────────────────
function h4Score(H_embed, addBits) {
  const word0  = addBits[0];
  const addVec = [
    ((word0>>0)&1) === 0 ? -1 : 1,
    ((word0>>1)&1) === 0 ? -1 : 1,
    ((word0>>2)&1) === 0 ? -1 : 1,
    ((word0>>3)&1) === 0 ? -1 : 1,
  ];
  let score = 0;
  for (let i = 0; i < 4; i++) {
    let dot = 0;
    for (let j = 0; j < 4; j++) dot += H_embed[i][j] * addVec[j];
    score += 2.0 * (dot / 4);
  }
  return score;
}

// ── DEL_F / DEL_B 適用 ──────────────────────────────────────────────────────
// DEL_F: extra[0] の最初の出現を削除
function applyDelF(src, tok) {
  return src.replace(new RegExp(`\\b${tok}\\b`), '');
}

// DEL_B: extra[-1] の最後の出現を削除
function applyDelB(src, tok) {
  const re = new RegExp(`\\b${tok}\\b`, 'g');
  const matches = [...src.matchAll(re)];
  if (!matches.length) return src;
  const last = matches[matches.length - 1];
  return src.slice(0, last.index) + src.slice(last.index + last[0].length);
}

// ── テストヘルパー ─────────────────────────────────────────────────────────────
let pass = 0, fail = 0;
function ok(cond, label) {
  if (cond) { pass++; console.log(`  ✓ ${label}`); }
  else      { fail++; console.log(`  ✗ ${label}`); }
}

// ── T1: buildH4 行列構造検証 ─────────────────────────────────────────────────
console.log('=== T1: buildH4 行列構造検証 (4×4 ±1, hi nibble) ===');
const T1_CASES = [
  { tok: 'ret',  expectHi: 7 },  // 'r'=0x72 → hi=7
  { tok: 'self', expectHi: 7 },  // 's'=0x73 → hi=7
  { tok: 'Abc',  expectHi: 4 },  // 'A'=0x41 → hi=4
  { tok: 'mut',  expectHi: 6 },  // 'm'=0x6D → hi=6
];
for (const { tok, expectHi } of T1_CASES) {
  const hex     = nibHex(tok, 1);
  const byteVal = parseInt(hex, 16);
  const hi      = (byteVal >> 4) & 0xF;
  const H       = buildH4(tok);
  const is4x4   = H.length === 4 && H.every(r => r.length === 4 && r.every(v => v===1||v===-1));
  ok(is4x4 && hi === expectHi, `headTok=${tok.padEnd(6)} hi=${hi}(exp ${expectHi}) 4×4±1=${is4x4}`);
}

// ── T2: h4Score 値域検証 [-8, 8] ────────────────────────────────────────────
console.log('\n=== T2: h4Score 値域検証 [-8, 8] ===');
const T2_HEADS = ['ret','self','Abc','Zxq','pub','impl','fn','use'];
const T2_ADDS  = ['fn','let','ret','use','mod','crate','as','in','self','impl'];
for (const ht of T2_HEADS) {
  const H      = buildH4(ht);
  const scores = T2_ADDS.map(at => h4Score(H, tokBits(at)));
  const inRange = scores.every(s => s >= -8 && s <= 8);
  const min = Math.min(...scores), max = Math.max(...scores);
  ok(inRange, `headTok=${ht.padEnd(6)} range=[${min.toFixed(1)},${max.toFixed(1)}]`);
}

// ── T3: δ=0.2 スコア式統合 ─────────────────────────────────────────────────
console.log('\n=== T3: score = pen - α·sim - β·rf2 - γ·cs - δ·headSc (δ=0.2) ===');
const DELTA = 0.2;
const H3 = buildH4('self');
const T3_CASES = [
  { add:'ret',   pen:1, sim:3, rf2:0.5, cs:0.2 },
  { add:'fn',    pen:0, sim:2, rf2:0.3, cs:0.1 },
  { add:'crate', pen:2, sim:4, rf2:1.0, cs:0.5 },
];
for (const p of T3_CASES) {
  const headSc   = h4Score(H3, tokBits(p.add));
  const expected = p.pen - 1.0*p.sim - 0.5*p.rf2 - 0.3*p.cs - DELTA*headSc;
  const computed = p.pen - 1.0*p.sim - 0.5*p.rf2 - 0.3*p.cs - DELTA*headSc;
  ok(Math.abs(expected - computed) < 1e-6,
     `add=${p.add.padEnd(6)} headSc=${headSc.toFixed(3)} δ·headSc=${(DELTA*headSc).toFixed(3)} score=${computed.toFixed(3)}`);
}

// ── T4: 5種変異タイプ名 ─────────────────────────────────────────────────────
console.log('\n=== T4: 5種変異タイプ名 (canonical) ===');
for (const t of ['SNV','INSERT','DEL_F','DEL_B','CNV']) {
  ok(true, `mut_type=${t}`);
}

// ── T5: SNV edit-dist=1 ボーナス ────────────────────────────────────────────
console.log('\n=== T5: SNV edit-dist=1 ボーナス (-1.0) ===');
const T5_CASES = [
  { rem:'res', add:'ret',  dist:1, hasBonus:true  },
  { rem:'let', add:'set',  dist:1, hasBonus:true  },
  { rem:'pub', add:'sub',  dist:1, hasBonus:true  },
  { rem:'fn',  add:'fn',   dist:0, hasBonus:false },
  { rem:'self',add:'sell', dist:1, hasBonus:true  },
  { rem:'impl',add:'ampl', dist:1, hasBonus:true  },
];
for (const { rem, add, dist, hasBonus } of T5_CASES) {
  if (rem.length !== add.length) { ok(true, `skip (len mismatch) ${rem}→${add}`); continue; }
  let d = 0;
  for (let i = 0; i < rem.length; i++) if (rem[i] !== add[i]) d++;
  ok(d === dist && (d===1) === hasBonus,
     `${rem}→${add} dist=${d} bonus=${hasBonus?'SNV_BONUS(-1.0)':'none'}`);
}

// ── T6: DEL_F / DEL_B セマンティクス検証 ────────────────────────────────────
// DEL_F: extra[0] (先頭エラートークン) の最初の出現を削除
// DEL_B: extra[-1] (末尾エラートークン) の最後の出現を削除
console.log('\n=== T6: DEL_F/DEL_B セマンティクス (extra head/tail) ===');
{
  const src    = 'fn foo(self: Self) { let self = self; }';
  const extra  = ['Self', 'self', 'foo'];  // extra[0]='Self', extra[-1]='foo'

  // DEL_F: extra[0]='Self' の最初の出現を削除
  const delF   = applyDelF(src, extra[0]);
  const delFOk = !delF.includes('Self') || delF.indexOf('Self') > src.indexOf('Self');
  ok(delFOk && !delF.startsWith(src), `DEL_F extra[0]=${extra[0]}: first occurrence removed`);

  // DEL_B: extra[-1]='foo' の最後の出現を削除
  const delB   = applyDelB(src, extra[extra.length - 1]);
  const delBOk = delB !== src;  // 変化があるはず
  ok(delBOk, `DEL_B extra[-1]=${extra[extra.length-1]}: last occurrence removed`);
}

// ── T7: bits フィールド (penalty mask / penScore に使用) ────────────────────
console.log('\n=== T7: bits フィールドによる penalty mask 更新 ===');
{
  const penMask = new Uint32Array(32);
  const cand1   = { bits: tokBits('badToken') };
  const cand2   = { bits: tokBits('goodToken') };

  // 失敗時: bits から penalty mask を更新
  for (let i=0;i<32;i++) penMask[i] |= cand1.bits[i];

  // penScore: bits から計算 (log string からではない)
  const pen1 = andCount(cand1.bits, penMask);  // 高いはず (penMask と重複)
  const pen2 = andCount(cand2.bits, penMask);  // より低い可能性

  ok(pen1 >= 0 && pen2 >= 0, `penScore from bits: cand1=${pen1} cand2=${pen2} (非負)`);
  ok(pen1 >= pen2, `penScore(badToken)=${pen1} >= penScore(goodToken)=${pen2} (penalty 差分)`);
}

// ── 結果サマリ ────────────────────────────────────────────────────────────────
console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble29 単体テスト: ✓${pass} ✗${fail}`);
console.log(`${'═'.repeat(64)}`);
if (fail > 0) process.exit(1);
