// experiment-37.1: 2-bit カテゴリ × クエリーインターフェース
// 各クエリ結果に (category:'00'|'01'|'10'|'11→00'|'11', sim, hop) を付与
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

function normalize(s) { return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' '); }

// ── 1024-bit bitset Jaccard ─────────────────────────────────
function makeGramBits(hex) {
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const a = parseInt(hex[i],16), b2 = parseInt(hex[i+1],16);
    const gram = (a<<4)|b2, seg = i%4;
    const bit = (seg<<8)|gram;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}
function popcount32(x) { x-=(x>>1)&0x55555555; x=(x&0x33333333)+((x>>2)&0x33333333); return(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24; }
function jaccardBits(a,b) { let and=0,or=0; for(let i=0;i<32;i++){and+=popcount32(a[i]&b[i]);or+=popcount32(a[i]|b[i]);} return or?and/or:0; }
const typeGramBits = t => makeGramBits(nibHex(t,6));
const valGramBits  = v => makeGramBits(v);

// ── コーパス読み込み ─────────────────────────────────────────
const DIR = './github_corpus';
function collectRs(dir) { return readdirSync(dir).filter(f=>f.endsWith('.rs')).sort().map(f=>join(dir,f)); }
const files = collectRs(DIR);
const texts = files.map(f=>readFileSync(f,'utf-8'));

// インフラ行列 (experiment-36 の INFRA_CODE を直接コピー)
const INFRA_CODE = `
fn _infra_bool(s: &str, v: &[u8], x: i32, b: bool) {
    let a: &str = s;
    let c: &[u8] = v;
    let n: i32 = x;
    let f: bool = b;
}
fn _infra_option(v: &[u8], s: &str, x: i32) {
    let a: Option<&str> = None;
    let b: Option<i32> = None;
    let c: Option<&[u8]> = None;
}
fn _infra_numeric(x: i32, y: i32, n: usize, m: usize, v: &[u8]) {
    let a: i32 = x;
    let b: usize = n;
    let c: u8 = 0;
    let d: u64 = 0;
    let e: f64 = 0.0;
}
fn _infra_string(s: &str) {
    let a: String = String::new();
    let b: &str = s;
    let c: Vec<u8> = Vec::new();
}
fn _infra_result(s: &str) {
    let a: Result<(), std::io::Error> = Ok(());
    let b: Result<String, String> = Ok(String::new());
}
fn _infra_iter(v: &[u8], s: &str) {
    let a: Vec<i32> = Vec::new();
    let b: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
}
fn _infra_misc() {
    let a: std::path::PathBuf = std::path::PathBuf::new();
    let b: std::time::Duration = std::time::Duration::from_secs(0);
}
`;

// ── エントリ抽出 ─────────────────────────────────────────────
function extractEntries(text, typeVocab, typeList, valVocab, valList, rustHex) {
  text = normalize(text);
  const iType = h => { let id=typeVocab.get(h); if(id===undefined){id=typeList.length;typeVocab.set(h,id);typeList.push(h);} return id; };
  const iVal  = h => { let id=valVocab.get(h);  if(id===undefined){id=valList.length; valVocab.set(h,id); valList.push(h);}  return id; };
  const entries = [];
  for (const line of text.split('\n')) {
    const m = line.match(/^\s*let\s+\w+\s*:\s*([^=\n]+?)\s*=/);
    if (m) { const t=m[1].trim(),vh=nibHex(t.slice(0,20),4); entries.push({kind:'let',typeStr:t,tid:iType(nibHex(t,6)),vid:iVal(vh),valHex:vh}); }
    const m2 = line.match(/\/\/\s*rust\s+(\S+)/i);
    if (m2) { const vh=nibHex(m2[1].slice(0,20),4); entries.push({kind:'rust',typeStr:'rust',tid:iType(rustHex),vid:iVal(vh),valHex:vh}); }
    const m3 = line.match(/fn\s+\w+[^)]*\)\s*->\s*([^\{;\n]+)/);
    if (m3) { const t=m3[1].trim(),vh=nibHex(t.slice(0,20),4); entries.push({kind:'ret',typeStr:t,tid:iType(nibHex(t,6)),vid:iVal(vh),valHex:vh}); }
  }
  return entries;
}

// ── 全corpus knownSet 構築 (LOO なし) ─────────────────────────
function buildFullKnownSet() {
  const tv=new Map(),tl=[],vv=new Map(),vl=[],tsb=[];
  const _rh = nibHex('rust',6);
  const ks = new Set();
  const realKs = new Set();
  function record(entries, toReal=false) {
    for (const e of entries) {
      const g=(e.tid<<20)|e.vid;
      ks.add(g);
      if(toReal) realKs.add(g);
      if(e.typeStr&&e.typeStr!=='rust'&&e.tid<tl.length&&!tsb[e.tid]) tsb[e.tid]=e.typeStr;
    }
  }
  const rustHex = tv.has(_rh)?_rh:_rh;
  record(extractEntries(INFRA_CODE,tv,tl,vv,vl,_rh), false);
  for (const text of texts) record(extractEntries(text,tv,tl,vv,vl,rustHex), true);
  while(tsb.length<tl.length) tsb.push('');

  // 虚構挿入
  const tbs=tsb.map(t=>t?typeGramBits(t):null);
  const vbt=new Map();
  for(const g of ks){const t=g>>>20,v=g&0xFFFFF;if(!vbt.has(t))vbt.set(t,new Set());vbt.get(t).add(v);}
  // fwd fictive
  const n=tbs.length;
  for(let ti=0;ti<n;ti++){const vset=vbt.get(ti);if(!vset||!tbs[ti])continue;
    for(let tj=ti+1;tj<n;tj++){if(!tbs[tj])continue;
      if(jaccardBits(tbs[ti],tbs[tj])>=0.25){
        const vsj=vbt.get(tj);if(!vsj)continue;
        for(const v of vsj){const g=(ti<<20)|v;if(!ks.has(g)){ks.add(g);}}
        for(const v of vset){const g=(tj<<20)|v;if(!ks.has(g)){ks.add(g);}}
      }
    }
  }

  return { ks, realKs, tv, tl, vv, vl, tsb, rustHex: _rh };
}

// ── 双方向インデックス ────────────────────────────────────────
const { ks, realKs, tv, tl, vv, vl, tsb, rustHex } = buildFullKnownSet();
const typeBitsets = tsb.map(t=>t?typeGramBits(t):null);
const valBitsets  = vl.map(h=>valGramBits(h));
const valToTypes  = new Map();
const typeToVals  = new Map();
for(const g of ks){
  const ti=g>>>20,vi=g&0xFFFFF;
  if(!valToTypes.has(vi))valToTypes.set(vi,new Set());
  valToTypes.get(vi).add(ti);
  if(!typeToVals.has(ti))typeToVals.set(ti,new Set());
  typeToVals.get(ti).add(vi);
}

// ── 2-bit カテゴリ × クエリー ────────────────────────────────
// 与えられた TYPE 文字列に対して、全候補 VAL を 2-bit カテゴリ付きで返す
// カテゴリ: 00=original, 01=fwd_fictive, 10=bwd_query, 11→00=path_bridge
export function query2bit(typeStr, opts={}) {
  const { topK=20, minSim=0.05 } = opts;
  const qb = typeGramBits(typeStr);
  const qTypeHex = nibHex(typeStr,6);

  // ① TYPE 近傍上位 k 件
  const typeTop = [];
  for(let id=0;id<tl.length;id++){
    const b=typeBitsets[id]; if(!b) continue;
    const s=jaccardBits(qb,b); if(s>=minSim) typeTop.push({id,s});
  }
  typeTop.sort((a,b)=>b.s-a.s);

  // 結果バケット: valHex → {category, sim, hop, paths}
  const results = new Map(); // vi → entry
  const add=(vi,cat,sim,hop,path)=>{
    if(!results.has(vi)||results.get(vi).sim<sim)
      results.set(vi,{valHex:vl[vi],category:cat,sim,hop,path});
  };

  const exactTid = tv.get(qTypeHex);

  // 00: TYPE がコーパスに存在 → その VAL を直接列挙
  if(exactTid!==undefined){
    const viSet=typeToVals.get(exactTid);
    if(viSet) for(const vi of viSet){
      const cat=realKs.has((exactTid<<20)|vi)?'00':'01';
      add(vi,cat,1.0,0,'exact');
    }
  }

  // 10: TYPE 近傍の VAL (query-time bwd)
  for(const {id:ti,s} of typeTop.slice(0,topK)){
    if(ti===exactTid) continue;
    const viSet=typeToVals.get(ti); if(!viSet) continue;
    for(const vi of viSet) add(vi,'10',s,1,`type_sim[${tsb[ti]??'?'}]`);
  }

  // 11→00: 4-hop 経路 (TYPE_q~→Ti→Vi←Ti'→Vi')
  for(const {id:ti,s} of typeTop.slice(0,10)){
    const visTi=typeToVals.get(ti); if(!visTi) continue;
    for(const vi of visTi){
      const tisPrime=valToTypes.get(vi); if(!tisPrime) continue;
      for(const tiP of tisPrime){
        if(tiP===ti) continue;
        const visPrime=typeToVals.get(tiP); if(!visPrime) continue;
        for(const viP of visPrime){
          if(!results.has(viP))
            add(viP,'11→00',s*0.5,4,`path[${tsb[ti]??'?'}→${vl[vi]}→${tsb[tiP]??'?'}]`);
        }
      }
    }
  }

  // 2-bit カテゴリ集計
  const cats={'00':[],'01':[],'10':[],'11→00':[]};
  for(const [,e] of results) (cats[e.category]??=[]).push(e);
  for(const arr of Object.values(cats)) arr.sort((a,b)=>b.sim-a.sim);

  return { typeStr, cats, all: [...results.values()].sort((a,b)=>b.sim-a.sim) };
}

// ── 2-bit × 2-bit クロス集計 (クエリカテゴリ × 結果カテゴリ) ─
// corpus 全エントリをクエリとして投げ、結果カテゴリの分布を集計
export function crossTabulation() {
  const CAT_LABELS = ['00','01','10','11→00'];
  const matrix = {};
  for(const r of CAT_LABELS) matrix[r]={};
  for(const arr of Object.values(matrix)) for(const c of CAT_LABELS) arr[c]=0;

  // 全 corpus エントリ (TYPE, VAL) ペアをクエリとして投げる
  for(const g of realKs){
    const ti=g>>>20, vi=g&0xFFFFF;
    const typeStr=tsb[ti]; if(!typeStr) continue;
    // クエリエントリの 2-bit カテゴリ: realKs に存在 → 00
    const queryCat='00';
    const res=query2bit(typeStr,{topK:10,minSim:0.05});
    for(const [resCat,arr] of Object.entries(res.cats)){
      if(!CAT_LABELS.includes(resCat)) continue;
      matrix[queryCat][resCat]=(matrix[queryCat][resCat]??0)+arr.length;
    }
  }
  // 虚構挿入で追加されたエントリ (ks - realKs) をクエリ
  for(const g of ks){
    if(realKs.has(g)) continue;
    const ti=g>>>20;
    const typeStr=tsb[ti]; if(!typeStr) continue;
    const queryCat='01';
    const res=query2bit(typeStr,{topK:10,minSim:0.05});
    for(const [resCat,arr] of Object.entries(res.cats)){
      if(!CAT_LABELS.includes(resCat)) continue;
      matrix[queryCat][resCat]=(matrix[queryCat][resCat]??0)+arr.length;
    }
  }
  return matrix;
}

// ── CLI デモ ─────────────────────────────────────────────────
const DEMO_QUERIES = [
  'String',
  'Option<String>',
  'Vec<u8>',
  'Result<(), std::io::Error>',
  'std::collections::HashMap<String, i32>',
  'Arc<Mutex<Vec<u8>>>',
];

console.log('═══ experiment-37.1: 2-bit カテゴリ × クエリー ═══\n');
for(const typeStr of DEMO_QUERIES){
  const {cats} = query2bit(typeStr,{topK:15});
  const counts = Object.fromEntries(Object.entries(cats).map(([k,v])=>[k,v.length]));
  const total  = Object.values(counts).reduce((a,b)=>a+b,0);
  console.log(`TYPE: ${typeStr}`);
  console.log(`  結果: total=${total}  ${JSON.stringify(counts)}`);
  // 各カテゴリのトップ1を表示
  for(const [cat,arr] of Object.entries(cats)){
    if(arr.length>0) console.log(`  [${cat}] sim=${arr[0].sim.toFixed(3)}  val=${arr[0].valHex}  via: ${arr[0].path}`);
  }
  console.log();
}

console.log('\n─── 2-bit × 2-bit クロス集計 (クエリカテゴリ × 結果カテゴリ) ──');
const xtab = crossTabulation();
const CAT = ['00','01','10','11→00'];
console.log('         ' + CAT.map(c=>c.padStart(7)).join(''));
for(const r of CAT){
  const row = CAT.map(c=>String(xtab[r]?.[c]??0).padStart(7)).join('');
  console.log(`  [${r}]  ${row}`);
}
