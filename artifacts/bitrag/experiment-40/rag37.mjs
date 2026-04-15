/**
 * rag37.mjs — experiment-37.3 × experiment-36 虚構挿入 RAG バックエンド
 *
 * ① 37.3 方式: corpus .rs → TYPE 抽出 → nibble hex → 1024-bit bitset → IDF
 * ② 36 方式:   fictivalInsertion — sim(Ti,Tj)>=θ なら Ti の snippet を Tj に転写
 *              主体 Ti の "コンテキスト（snippet）" が対象 Tj に虚構挿入される
 *
 * queryRag(queryTypes, k) → top-k { typeStr, j, snippet, fictive }
 */

import { readFileSync, readdirSync } from 'fs';
import { join } from 'path';

// ── nibble (37.3 と同一) ──────────────────────────────────────
function nibHex(str, maxBytes = 6) {
  const bytes = [];
  for (let i = 0; i < str.length && bytes.length < maxBytes; i++) {
    const c = str.charCodeAt(i);
    if      (c < 0x80)  bytes.push(c);
    else if (c < 0x800) { bytes.push(0xC0|(c>>6)); bytes.push(0x80|(c&0x3F)); }
    else                { bytes.push(0xE0|(c>>12)); bytes.push(0x80|((c>>6)&0x3F)); bytes.push(0x80|(c&0x3F)); }
  }
  while (bytes.length < maxBytes) bytes.push(0);
  return bytes.slice(0, maxBytes).map(b => b.toString(16).padStart(2,'0')).join('');
}
function normalize(s) { return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' '); }
function makeGramBits(hex) {
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const g = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit = ((i%4)<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}
function getBit(buf, bit) { return (buf[bit>>5]>>(bit&31))&1; }
function jaccardBits(a, b) {
  let and=0, or=0;
  for (let i=0; i<32; i++) {
    const ai=a[i], bi=b[i];
    let x=ai&bi; x-=(x>>1)&0x55555555; x=(x&0x33333333)+((x>>2)&0x33333333); and+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;
    let y=ai|bi; y-=(y>>1)&0x55555555; y=(y&0x33333333)+((y>>2)&0x33333333); or +=(((y+(y>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return or ? and/or : 0;
}

// ── IDF (37.3) ───────────────────────────────────────────────
function buildIDF(bitsets) {
  const N = bitsets.length;
  const df = new Uint16Array(1024);
  for (const b of bitsets) for (let bit=0; bit<1024; bit++) if (getBit(b,bit)) df[bit]++;
  const idf = new Uint8Array(1024);
  for (let bit=0; bit<1024; bit++)
    idf[bit] = df[bit]>0 ? Math.floor(Math.log2(N/df[bit])) : 0;
  return idf;
}
function jaccardIDF(a, b, idf) {
  let wAnd=0, wOr=0;
  for (let bit=0; bit<1024; bit++) {
    const w=idf[bit]; if(!w) continue;
    const qa=getBit(a,bit), qb=getBit(b,bit);
    if(qa&&qb) wAnd+=w;
    if(qa||qb) wOr+=w;
  }
  return wOr ? wAnd/wOr : 0;
}

// ── corpus 収集 ───────────────────────────────────────────────
function collectRs(dir) {
  const out=[];
  for (const e of readdirSync(dir,{withFileTypes:true})) {
    const p=join(dir,e.name);
    if (e.isDirectory()) out.push(...collectRs(p));
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out.sort();
}

// TYPE 抽出 (let 型付き / fn 戻り型 / struct フィールド)
function extractTypes(files) {
  const entries=[], seen=new Map();
  for (const file of files) {
    const src=normalize(readFileSync(file,'utf-8'));
    const lines=src.split('\n');
    lines.forEach((ln,li)=>{
      const targets=[];
      let m;
      if ((m=ln.match(/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/))) targets.push(m[1].trim());
      if ((m=ln.match(/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/)))          targets.push(m[1].trim());
      if ((m=ln.match(/\b(\w+)\s*:\s*([\w&'<>\[\] ,*]+?)\s*,/)))               targets.push(m[2].trim());
      for (const t of targets) {
        if (!t||t.includes('{')||t.length>60) continue;
        if (!seen.has(t)) { seen.set(t,entries.length); entries.push({typeStr:t,file,line:li}); }
      }
    });
  }
  return entries;
}

// ── 虚構挿入 (experiment-36 と同ロジック) ────────────────────
// 主体 Ti のスニペット (entryIdx) を 類似 Tj へ転写
// fictiveMap: tj_idx → Set<ti_idx>  (転写元)
function fictivalInsertion(bitsets, θ=0.25) {
  const n=bitsets.length;
  const fictiveMap=new Map(); // tj → Set<ti>
  for (let ti=0; ti<n; ti++) {
    const bi=bitsets[ti]; if(!bi) continue;
    for (let tj=0; tj<n; tj++) {
      if (tj===ti) continue;
      const bj=bitsets[tj]; if(!bj) continue;
      if (jaccardBits(bi,bj)<θ) continue;
      if (!fictiveMap.has(tj)) fictiveMap.set(tj,new Set());
      fictiveMap.get(tj).add(ti); // Tj に Ti の snippet を転写
    }
  }
  return fictiveMap;
}

// ── 公開 API ─────────────────────────────────────────────────
export function buildRag37(corpusDir, θ=0.25) {
  const files   = collectRs(corpusDir);
  const entries = extractTypes(files);
  const bitsets = entries.map(e => makeGramBits(nibHex(e.typeStr,6)));
  const idf     = buildIDF(bitsets);

  // 虚構挿入マップ構築
  const fictiveMap = fictivalInsertion(bitsets, θ);
  let fictiveTotal=0;
  for (const s of fictiveMap.values()) fictiveTotal+=s.size;

  const WINDOW=12;
  function getSnippet(entry) {
    const src=normalize(readFileSync(entry.file,'utf-8'));
    const ls=src.split('\n');
    return ls.slice(Math.max(0,entry.line-WINDOW), Math.min(ls.length,entry.line+WINDOW)).join('\n');
  }

  /**
   * queryRag(queryTypes, k)
   *   queryTypes: string[]
   *   returns: { typeStr, j, snippet, fictive }[]
   *
   * スコアリング:
   *   real entry   → jaccardIDF(query, Ti)
   *   fictive entry → jaccardIDF(query, Tj) * 0.85  (Ti→Tj 転写に割引)
   *   重複スニペット (20行ブロック) は除去
   */
  function queryRag(queryTypes, k=4) {
    if (!queryTypes.length) return [];

    // クエリ bitset (全クエリTYPE の OR)
    const qbuf=new Uint32Array(32);
    for (const t of queryTypes) {
      const b=makeGramBits(nibHex(t,6));
      for (let i=0;i<32;i++) qbuf[i]|=b[i];
    }

    // 候補スコアリング (real)
    const candidates=[];
    for (let i=0;i<entries.length;i++) {
      const j=jaccardIDF(qbuf,bitsets[i],idf);
      if (j>0) candidates.push({entryIdx:i, j, fictive:false, sourceIdx:i});
    }

    // 虚構挿入候補 (Tj への転写: Tj の bitset でスコア, 主体 Ti のスニペット)
    for (const [tj, tiSet] of fictiveMap) {
      const jTj=jaccardIDF(qbuf,bitsets[tj],idf);
      if (jTj===0) continue;
      for (const ti of tiSet) {
        candidates.push({entryIdx:ti, j:jTj*0.85, fictive:true, sourceIdx:tj});
      }
    }

    candidates.sort((a,b)=>b.j-a.j);

    // top-k (20行ブロック重複除去)
    const seen=new Set();
    const results=[];
    for (const c of candidates) {
      if (results.length>=k) break;
      const e=entries[c.entryIdx];
      const key=`${e.file}:${Math.floor(e.line/20)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      results.push({
        typeStr: e.typeStr,
        j:       c.j,
        snippet: getSnippet(e),
        fictive: c.fictive,
        sourceType: c.fictive ? entries[c.sourceIdx]?.typeStr : e.typeStr,
      });
    }
    return results;
  }

  return {
    queryRag,
    entryCount:   entries.length,
    fileCount:    files.length,
    fictiveLinks: fictiveTotal,
    idf,
  };
}

// TYPE 抽出 (ソース/エラー → クエリTYPEリスト)
export function extractQueryTypes(src) {
  const types=new Set();
  const norm=normalize(src);
  let m;
  const letRe=/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/g;
  while ((m=letRe.exec(norm))) { const t=m[1].trim(); if(t&&!t.includes('{')&&t.length<60) types.add(t); }
  const fnRe=/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
  while ((m=fnRe.exec(norm)))  { const t=m[1].trim(); if(t&&!t.includes('{')&&t.length<60) types.add(t); }
  // エラーメッセージ内バッククォート型名
  const btRe=/`([A-Z][^`]{0,40})`/g;
  while ((m=btRe.exec(norm))) types.add(m[1]);
  return [...types].slice(0,8);
}
