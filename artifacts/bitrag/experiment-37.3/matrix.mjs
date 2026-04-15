// experiment-37.3: クエリ u4 nibble gram × 全 TYPE 語彙トークン 行列 (int IDF 重み付き)
// 行 = クエリ TYPE の nibble gram (u4×u4 = 1 byte, 最大 11 grams/6byte)
// 列 = 語彙中の全 TYPE
// セル = int_idf(gram) × I[gram ∈ vocab_type]  ← 0/1 から IDF 重みへ
// int_idf(g) = ⌊log₂(N / df(g))⌋  (bit 演算に自然な log₂, df=0→idf=0)
// 重み付き Jaccard = Σ idf(g)×I[g∈q∩t] / Σ idf(g)×I[g∈q∪t]

import { readFileSync, readdirSync } from 'fs';
import { join } from 'path';

// ── nibble エンコーディング ─────────────────────────────────
function nibHex(str, maxBytes) {
  const bytes = [];
  for (let i = 0; i < str.length && bytes.length < maxBytes; i++) {
    const c = str.charCodeAt(i);
    if (c < 0x80) bytes.push(c);
    else if (c < 0x800) { bytes.push(0xC0|(c>>6)); bytes.push(0x80|(c&0x3F)); }
    else { bytes.push(0xE0|(c>>12)); bytes.push(0x80|((c>>6)&0x3F)); bytes.push(0x80|(c&0x3F)); }
  }
  while (bytes.length < maxBytes) bytes.push(0);
  return bytes.slice(0,maxBytes).map(b=>b.toString(16).padStart(2,'0')).join('');
}
function normalize(s){ return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' '); }

// ── 1024-bit bitset ─────────────────────────────────────────
// セグメント s (0-3) × gram g (0x00-0xFF) → bit = (s<<8)|g
function extractGrams(hex) {
  // hex = nibble hex 文字列; 各連続nibbleペア = 1 gram
  // hex[0..11] (6byte TYPE) → grams at positions 0..10
  const grams = []; // { seg, gram, bit, hexStr }
  for (let i = 0; i+1 < hex.length; i++) {
    const n1 = parseInt(hex[i],16), n2 = parseInt(hex[i+1],16);
    const g = (n1<<4)|n2;
    const seg = i % 4;
    const bit = (seg<<8)|g;
    grams.push({ seg, gram:g, bit, hexStr: hex[i]+hex[i+1], pos:i });
  }
  return grams;
}

function makeGramBits(hex) {
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const g = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const seg = i%4, bit = (seg<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}
function popcount32(x){ x-=(x>>1)&0x55555555; x=(x&0x33333333)+((x>>2)&0x33333333); return(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24; }
function jaccardBits(a,b){ let and=0,or=0; for(let i=0;i<32;i++){and+=popcount32(a[i]&b[i]);or+=popcount32(a[i]|b[i]);} return or?and/or:0; }
function getBit(buf, bit){ return (buf[bit>>5]>>(bit&31))&1; }

// ── int IDF ─────────────────────────────────────────────────
// idf[bit] = ⌊log₂(N / df[bit])⌋, df=0→0, N=語彙数
function buildIDF(bitsets, N) {
  const df = new Uint16Array(1024);
  for (const b of bitsets) {
    if (!b) continue;
    for (let bit = 0; bit < 1024; bit++) if (getBit(b, bit)) df[bit]++;
  }
  const idf = new Uint8Array(1024);
  for (let bit = 0; bit < 1024; bit++) {
    idf[bit] = df[bit] > 0 ? Math.floor(Math.log2(N / df[bit])) : 0;
  }
  return idf;
}

// 重み付き Jaccard: Σ idf(g)·I[g∈q∩t] / Σ idf(g)·I[g∈q∪t]
function jaccardIDF(a, b, idf) {
  let wAnd = 0, wOr = 0;
  for (let bit = 0; bit < 1024; bit++) {
    const w = idf[bit];
    if (!w) continue;
    const qa = getBit(a, bit), qb = getBit(b, bit);
    if (qa && qb) wAnd += w;
    if (qa || qb) wOr += w;
  }
  return wOr ? wAnd / wOr : 0;
}

const typeGramBits = t => makeGramBits(nibHex(t,6));

// ── コーパス語彙構築 ────────────────────────────────────────
const DIR = './github_corpus';
function collectRs(dir) {
  const out = [];
  for (const e of readdirSync(dir, {withFileTypes:true})) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...collectRs(p));
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out.sort();
}
const files = collectRs(DIR);
const texts = files.map(f=>readFileSync(f,'utf-8'));

const INFRA = `
fn _infra_bool(s: &str, v: &[u8], x: i32, b: bool) {
  let _ = s.is_empty(); let _ = s.starts_with(""); let _ = s.ends_with("");
  let _ = x == 0; let _ = x != 0; let _ = !b; let _ = true; let _ = false;
}
fn _infra_option(v: &[u8], s: &str, x: i32) {
  let _ = v.iter().position(|&c| c == 0); let _ = Some(x); let _ = None::<i32>;
}
fn _infra_numeric(x: i32, y: i32, n: usize, m: usize, v: &[u8]) {
  let _ = x+y; let _ = n+m; let _ = v.len(); let _ = 0usize; let _ = 0u8; let _ = 0i32;
}
fn _infra_string(s: &str) {
  let _ = format!("{}", s); let _ = s.to_string(); let _ = String::from(s);
}
fn _infra_result(s: &str) {
  let _ = Ok(()); let _ = Err(s); let _ = s.parse::<i32>();
}
fn _infra_iter(v: &[u8], s: &str) {
  let _ = v.iter(); let _ = s.chars(); let _ = s.split(' ');
}
fn _infra_misc() {
  let _ = Vec::new(); let _ = String::new();
}
`;

function buildVocab(allTexts) {
  const tv=new Map(),tl=[],tsb=[];
  const iT = h => { let id=tv.get(h); if(id===undefined){id=tl.length;tv.set(h,id);tl.push(h);} return id; };
  const RUST_HEX = nibHex('rust',6);
  for (const text of allTexts) {
    const src = normalize(text);
    let m;
    // let 型付き
    const letRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
    while((m=letRe.exec(src))!==null){
      const t=m[1].trim(); if(t.length&&!t.includes('{')) iT(nibHex(t,6)), tsb[tv.get(nibHex(t,6))]??=t;
    }
    // fn 戻り型
    const fnRe = /\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
    while((m=fnRe.exec(src))!==null){
      const t=m[1].trim(); if(t.length&&!t.includes('{')) iT(nibHex(t,6)), tsb[tv.get(nibHex(t,6))]??=t;
    }
  }
  while(tsb.length<tl.length) tsb.push('');
  return { tv, tl, tsb };
}

const { tv, tl, tsb } = buildVocab([INFRA,...texts]);
const typeBitsets = tsb.map(t=>t?typeGramBits(t):null);
// IDF: 全 TYPE 語彙 bitset から計算 (null を除く)
const IDF = buildIDF(typeBitsets.filter(Boolean), typeBitsets.filter(Boolean).length);

// ── u4 gram × 全 TYPE 語彙 行列 (int IDF 重み付き) ──────────
export function queryGramMatrix(queryTypeStr, opts={}) {
  const { topN=20, minJaccard=0.0 } = opts;
  const qhex  = nibHex(queryTypeStr, 6);
  const qbits = typeGramBits(queryTypeStr);
  const qGrams = extractGrams(qhex);

  // 各 TYPE の 重み付き Jaccard スコアを計算 → topN 選択
  const scored = [];
  for(let id=0;id<tl.length;id++){
    const b=typeBitsets[id]; if(!b) continue;
    const j=jaccardIDF(qbits,b,IDF);
    if(j>minJaccard) scored.push({id,j,typeStr:tsb[id]??'?'});
  }
  scored.sort((a,b)=>b.j-a.j);
  const topTypes = scored.slice(0,topN);

  // 行列: gram × topType
  // cell = idf(gram) × I[gram ∈ type] (0 or idf value)
  const matrix = qGrams.map(gr => ({
    ...gr,
    idf: IDF[gr.bit],
    cells: topTypes.map(({id}) => getBit(typeBitsets[id], gr.bit) * IDF[gr.bit]),
    andCount: topTypes.reduce((s,{id})=>s+getBit(typeBitsets[id],gr.bit)*IDF[gr.bit],0),
  }));

  // 列重み付き和: Σ idf(g)·I[g∈q∩type]
  const colAndCount = topTypes.map(({id})=>{
    let w=0;
    for(const gr of qGrams) w+=getBit(typeBitsets[id],gr.bit)*IDF[gr.bit];
    return w;
  });

  return { queryTypeStr, qhex, qGrams, topTypes, matrix, colAndCount };
}

// ── ASCII 表示 ────────────────────────────────────────────────
function printMatrix(res, title='') {
  const { queryTypeStr, qhex, qGrams, topTypes, matrix, colAndCount } = res;
  console.log(`\n${'═'.repeat(72)}`);
  console.log(`クエリ TYPE: ${queryTypeStr}`);
  console.log(`nibble hex:  ${qhex}  (${qGrams.length} grams)`);
  if(title) console.log(title);

  // ヘッダー: TYPE 略称
  const abbr = t => (t||'?').slice(0,10).padEnd(10);
  console.log('\n  gram s  hex idf|' + topTypes.map(({typeStr})=>abbr(typeStr)).join('|'));
  console.log('  '+'─'.repeat(17)+'|'+'─'.repeat(11*topTypes.length));

  for(const row of matrix){
    // cell: IDF 値 or 0 (idf=0 なら · 固定)
    const cells = row.cells.map(c => {
      if (!row.idf) return '    ·     ';
      return c ? `   [${String(c).padStart(2)}]    ` : '    ·     ';
    }).join('|');
    const seg = `s${row.seg}`;
    const idfTag = String(row.idf).padStart(2);
    console.log(`  ${row.hexStr} ${seg} [${row.gram.toString(16).padStart(2,'0')}] ${idfTag}|${cells}  ← Σ=${row.andCount}`);
  }

  console.log('  '+'─'.repeat(17)+'|'+'─'.repeat(11*topTypes.length));
  console.log('  col_wAND      |'+topTypes.map((_,i)=>String(colAndCount[i]).padStart(5).padEnd(11)).join('|'));
  console.log('  w_jaccard     |'+topTypes.map(({j})=>j.toFixed(3).padStart(5).padEnd(11)).join('|'));
  console.log('  type          |'+topTypes.map(({typeStr})=>abbr(typeStr)).join('|'));
}

// ── 全 gram の inverted index (gram → TYPE リスト) ───────────
export function gramInvertedIndex() {
  // gram_byte (0-255) × seg (0-3) → Set<type_id>
  const idx = Array.from({length:4},()=>Array.from({length:256},()=>[]));
  for(let id=0;id<tl.length;id++){
    const b=typeBitsets[id]; if(!b) continue;
    for(let seg=0;seg<4;seg++){
      for(let g=0;g<256;g++){
        const bit=(seg<<8)|g;
        if(getBit(b,bit)) idx[seg][g].push(id);
      }
    }
  }
  return idx;
}

// ── u4 トークン頻度行列: 全 TYPE × 全 gram_byte ──────────────
export function tokenFreqMatrix() {
  // 各 TYPE の bitset から set bit 数 (gram カバレッジ) を集計
  // 返り値: {types: typeStr[], segs: 0-3, gramCounts: [type_id][seg] = count}
  const n = tl.length;
  const gramCounts = Array.from({length:n},(_,id)=>{
    const b=typeBitsets[id]; if(!b) return [0,0,0,0];
    return Array.from({length:4},(_,seg)=>{
      let cnt=0;
      for(let g=0;g<256;g++) if(getBit(b,(seg<<8)|g)) cnt++;
      return cnt;
    });
  });
  return { types:tsb.slice(), gramCounts };
}

// ── CLI ──────────────────────────────────────────────────────
const DEMOS = [
  'String',
  'Option<String>',
  'Vec<u8>',
  'Result<(), std::io::Error>',
  'Arc<Mutex<Vec<u8>>>',
];

console.log('═══ experiment-37.3: クエリ u4 nibble gram × 全 TYPE 語彙 行列 (int IDF) ═══');
console.log(`語彙サイズ: ${tl.length} TYPE, ${files.length} corpus ファイル`);

for(const q of DEMOS){
  const res = queryGramMatrix(q, {topN:8, minJaccard:0.0});
  printMatrix(res);
}

// w_jaccard TOP10 ペア (IDF 重み付き)
console.log('\n\n─── w_jaccard TOP10 TYPE ペア (int IDF 重み) ──────────────────');
const pairs=[];
for(let i=0;i<Math.min(tl.length,200);i++){
  const bi=typeBitsets[i]; if(!bi||!tsb[i]) continue;
  for(let j=i+1;j<Math.min(tl.length,200);j++){
    const bj=typeBitsets[j]; if(!bj||!tsb[j]) continue;
    const s=jaccardIDF(bi,bj,IDF); if(s>0.3) pairs.push({i,j,s});
  }
}
pairs.sort((a,b)=>b.s-a.s);
for(const {i,j,s} of pairs.slice(0,10)){
  console.log(`  wj=${s.toFixed(3)}  ${tsb[i]}  ↔  ${tsb[j]}`);
}

// IDF 値分布 (0 を除く)
console.log('\n─── IDF 値分布 (df>0 の bit 数) ────────────────────────────────');
const idfDist = new Map();
for(let bit=0;bit<1024;bit++){
  const v=IDF[bit]; if(v>0) idfDist.set(v,(idfDist.get(v)??0)+1);
}
for(const [v,cnt] of [...idfDist.entries()].sort((a,b)=>a[0]-b[0])){
  console.log(`  IDF=${v}: ${cnt} bits`);
}

// 全 gram のセグメント別分布
const idx = gramInvertedIndex();
const segDist = [0,1,2,3].map(seg=>{
  let total=0,nonEmpty=0;
  for(let g=0;g<256;g++){const n=idx[seg][g].length;if(n>0){nonEmpty++;total+=n;}}
  return {seg,nonEmpty,avgTypes:nonEmpty?total/nonEmpty:0};
});
console.log('\n─── セグメント別 gram 分布 ─────────────────────────────────────');
for(const {seg,nonEmpty,avgTypes} of segDist){
  console.log(`  seg ${seg}: ${nonEmpty}/256 gram 使用  avg type coverage: ${avgTypes.toFixed(1)}`);
}
