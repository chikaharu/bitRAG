/**
 * rag37.mjs — experiment-37.3 ロジックによる RAG バックエンド
 *
 * 37.3 方式:
 *   corpus .rs → TYPE トークン抽出 (let/fn戻り型) → nibble hex (6byte)
 *   → 1024-bit bitset → buildIDF → jaccardIDF
 *
 * queryRag(queryTypeTokens, k) → top-k { typeStr, j, snippet }
 *   snippet = そのTYPEが含まれるファイルの前後20行
 */

import { readFileSync, readdirSync } from 'fs';
import { join } from 'path';

// ── nibble エンコーディング (37.3 と同一) ────────────────────
function nibHex(str, maxBytes = 6) {
  const bytes = [];
  for (let i = 0; i < str.length && bytes.length < maxBytes; i++) {
    const c = str.charCodeAt(i);
    if (c < 0x80) bytes.push(c);
    else if (c < 0x800) { bytes.push(0xC0|(c>>6)); bytes.push(0x80|(c&0x3F)); }
    else { bytes.push(0xE0|(c>>12)); bytes.push(0x80|((c>>6)&0x3F)); bytes.push(0x80|(c&0x3F)); }
  }
  while (bytes.length < maxBytes) bytes.push(0);
  return bytes.slice(0, maxBytes).map(b => b.toString(16).padStart(2,'0')).join('');
}
function normalize(s) {
  return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' ');
}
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
function popcount32(x){ x-=(x>>1)&0x55555555; x=(x&0x33333333)+((x>>2)&0x33333333); return(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24; }

// ── IDF 構築 ─────────────────────────────────────────────────
function buildIDF(bitsets) {
  const N = bitsets.length;
  const df = new Uint16Array(1024);
  for (const b of bitsets) for (let bit=0; bit<1024; bit++) if (getBit(b,bit)) df[bit]++;
  const idf = new Uint8Array(1024);
  for (let bit=0; bit<1024; bit++)
    idf[bit] = df[bit]>0 ? Math.floor(Math.log2(N/df[bit])) : 0;
  return idf;
}

// ── IDF 重み付き Jaccard ──────────────────────────────────────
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

// ── corpus 構築 ───────────────────────────────────────────────
function collectRs(dir) {
  const out=[];
  for (const e of readdirSync(dir,{withFileTypes:true})) {
    const p=join(dir,e.name);
    if (e.isDirectory()) out.push(...collectRs(p));
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out.sort();
}

// TYPE トークン + 出現ファイル・行番号を抽出
function extractTypes(files) {
  const entries = []; // { typeStr, file, line }
  const seen = new Map(); // typeStr → index

  for (const file of files) {
    const src = normalize(readFileSync(file,'utf-8'));
    const lines = src.split('\n');
    lines.forEach((ln, li) => {
      const targets = [];
      // let 型付き
      let m = ln.match(/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/);
      if (m) targets.push(m[1].trim());
      // fn 戻り型
      m = ln.match(/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/);
      if (m) targets.push(m[1].trim());

      for (const t of targets) {
        if (!t || t.includes('{') || t.length > 60) continue;
        if (!seen.has(t)) {
          seen.set(t, entries.length);
          entries.push({ typeStr:t, file, line:li });
        }
      }
    });
  }
  return entries;
}

// ── 初期化 (import 時に1回だけ) ──────────────────────────────
export function buildRag37(corpusDir) {
  const files   = collectRs(corpusDir);
  const entries = extractTypes(files);
  const bitsets = entries.map(e => makeGramBits(nibHex(e.typeStr, 6)));
  const idf     = buildIDF(bitsets);

  // スニペット: 該当行の前後 WINDOW 行
  const WINDOW = 12;
  function getSnippet(entry) {
    const src   = normalize(readFileSync(entry.file,'utf-8'));
    const lines = src.split('\n');
    const from  = Math.max(0, entry.line - WINDOW);
    const to    = Math.min(lines.length, entry.line + WINDOW);
    return lines.slice(from, to).join('\n');
  }

  /**
   * queryRag(queryTypeTokens, k)
   *   queryTypeTokens: string[] — エラー/ソースから抽出した TYPE 文字列リスト
   *   returns: top-k { typeStr, j, snippet }  重複スニペットは除去
   */
  function queryRag(queryTypeTokens, k = 4) {
    if (queryTypeTokens.length === 0) return [];

    // クエリ bitset = 全クエリ TYPE の OR (union)
    const qbuf = new Uint32Array(32);
    for (const t of queryTypeTokens) {
      const b = makeGramBits(nibHex(t, 6));
      for (let i=0; i<32; i++) qbuf[i] |= b[i];
    }

    // 全エントリとの IDF 重み付き Jaccard
    const scored = entries.map((e,i) => ({
      typeStr: e.typeStr,
      file:    e.file,
      line:    e.line,
      j:       jaccardIDF(qbuf, bitsets[i], idf),
    }));
    scored.sort((a,b) => b.j - a.j);

    // top-k (ファイル重複排除)
    const seen = new Set();
    const results = [];
    for (const s of scored) {
      if (results.length >= k) break;
      const key = `${s.file}:${Math.floor(s.line/20)}`; // 20行ブロック単位で重複除去
      if (seen.has(key)) continue;
      seen.add(key);
      results.push({ typeStr: s.typeStr, j: s.j, snippet: getSnippet(s) });
    }
    return results;
  }

  return { queryRag, entryCount: entries.length, fileCount: files.length, idf };
}

// TYPE 抽出 (エラーソース → クエリTYPEリスト)
export function extractQueryTypes(src) {
  const types = new Set();
  const norm  = normalize(src);
  let m;
  const letRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/g;
  while ((m=letRe.exec(norm))) { const t=m[1].trim(); if(t&&!t.includes('{')&&t.length<60) types.add(t); }
  const fnRe = /\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
  while ((m=fnRe.exec(norm))) { const t=m[1].trim(); if(t&&!t.includes('{')&&t.length<60) types.add(t); }
  // エラーメッセージ内の型名 (バッククォート囲み)
  const btRe = /`([A-Z][^\`]{0,40})`/g;
  while ((m=btRe.exec(norm))) types.add(m[1]);
  return [...types].slice(0, 8);
}
