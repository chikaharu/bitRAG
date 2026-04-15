import { readFileSync, readdirSync, statSync } from 'fs';
import { join } from 'path';

// ── 前処理 ────────────────────────────────────────────────
function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

// ── nibble hex ────────────────────────────────────────────
function nibHex(str, maxBytes) {
  return Buffer.from(str.slice(0, maxBytes * 2), 'utf8')
    .slice(0, maxBytes)
    .reduce((s, b) => s + ((b >> 4) & 0xF).toString(16) + (b & 0xF).toString(16), '');
}

const TYPE_N = [2, 4, 6, 8];
const VAL_N  = [2, 4, 6, 8];

function typeNibGrams(str) {
  const bytes = Buffer.from(str, 'utf8'), nib = [], g = new Set();
  for (const b of bytes) {
    nib.push((b >> 4) & 0xF, b & 0xF);
    for (const n of TYPE_N)
      if (nib.length >= n) g.add(nib.slice(nib.length - n).map(v => v.toString(16)).join(''));
  }
  return g;
}
function valNibGrams(valHex) {
  const nibs = [...valHex].map(c => parseInt(c, 16)), g = new Set();
  for (const n of VAL_N)
    for (let i = 0; i <= nibs.length - n; i++)
      g.add(nibs.slice(i, i + n).map(v => v.toString(16)).join(''));
  return g;
}
function jaccard(ga, gb) {
  let inter = 0;
  for (const g of ga) if (gb.has(g)) inter++;
  return inter / (ga.size + gb.size - inter);
}

// ── インフラ行列 ──────────────────────────────────────────
const INFRA_CODE = `
fn _infra_bool(s: &str, v: &[u8], x: i32, b: bool) {
  let _ = s.is_empty(); let _ = s.starts_with(""); let _ = s.ends_with("");
  let _ = s.contains(""); let _ = v.is_empty();
  let _ = x == 0; let _ = x != 0; let _ = x < 0; let _ = x > 0;
  let _ = x <= 0; let _ = x >= 0; let _ = !b; let _ = true; let _ = false;
  let _ = b && b; let _ = b || b;
}
fn _infra_option(v: &[u8], s: &str, x: i32) {
  let _ = v.iter().position(|&c| c == 0); let _ = v.iter().find(|&&c| c == 0);
  let _ = s.find('a'); let _ = s.chars().next(); let _ = Some(x);
  let _ = None::<i32>; let _ = v.get(0); let _ = v.first(); let _ = v.last();
}
fn _infra_numeric(x: i32, y: i32, n: usize, m: usize, v: &[u8]) {
  let _ = x + y; let _ = x - y; let _ = x * y; let _ = x / y; let _ = x % y;
  let _ = n + m; let _ = n - m; let _ = n * m; let _ = v.len(); let _ = n.len();
  let _ = 0usize; let _ = 0u8; let _ = 0i32; let _ = 1; let _ = 0;
}
fn _infra_string(s: &str) {
  let _ = format!("{}", s); let _ = s.to_string(); let _ = String::from(s);
  let _ = s.to_owned(); let _ = s.trim().to_string(); let _ = s.replace("", "");
  let _ = vec![s.to_string()];
}
fn _infra_result(s: &str) {
  let _ = Ok(()); let _ = Err(s); let _ = Ok(s);
  let _ = s.parse::<i32>(); let _ = s.parse::<u64>();
}
fn _infra_iter(v: &[u8], s: &str) {
  let _ = v.iter(); let _ = v.iter().collect::<Vec<_>>();
  let _ = v.iter().map(|x| x); let _ = v.iter().filter(|x| true);
  let _ = v.iter().enumerate(); let _ = s.chars(); let _ = s.bytes();
  let _ = s.split(' '); let _ = s.lines();
}
fn _infra_misc() {
  let _ = self.method(); let _ = Default::default();
  let _ = Vec::new(); let _ = HashMap::new(); let _ = String::new();
}
`;

// ── 仕訳抽出 ─────────────────────────────────────────────
function extractEntries(text, typeVocab, typeList, valVocab, valList, RUST_HEX) {
  const src = normalize(text), entries = [];
  let m;
  function iType(h) {
    let id = typeVocab.get(h);
    if (id === undefined) { id = typeList.length; typeVocab.set(h, id); typeList.push(h); }
    return id;
  }
  function iVal(h) {
    let id = valVocab.get(h);
    if (id === undefined) { id = valList.length; valVocab.set(h, id); valList.push(h); }
    return id;
  }
  const letTyped = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
  while ((m = letTyped.exec(src)) !== null) {
    const t = m[1].trim(), v = m[2].trim().slice(0, 20);
    if (t.length && !t.includes('{')) {
      const vh = nibHex(v,4);
      entries.push({ kind:'let', typeStr:t, tid:iType(nibHex(t,6)), vid:iVal(vh), valHex:vh });
    }
  }
  const letUntyped = /\blet\s+(?:mut\s+)?\w+\s*=\s*([^;{\n]+)/g;
  while ((m = letUntyped.exec(src)) !== null) {
    if (src.slice(Math.max(0, m.index - 2), m.index + 10).includes(':')) continue;
    const v = m[1].trim().slice(0, 20), vh = nibHex(v,4);
    entries.push({ kind:'rust', typeStr:'rust', tid:iType(RUST_HEX), vid:iVal(vh), valHex:vh });
  }
  const fnRe = /\bfn\s+\w+[^(]*\(([^)]*)\)\s*(?:->\s*([^\n{;]+))?/g;
  while ((m = fnRe.exec(src)) !== null) {
    const PH = nibHex('_p__',4);
    for (const p of m[1].split(',')) {
      const pm = p.trim().match(/^(?:mut\s+)?\w+\s*:\s*(.+)$/);
      if (pm) { const t = pm[1].trim(); entries.push({ kind:'param', typeStr:t, tid:iType(nibHex(t,6)), vid:iVal(PH), valHex:PH }); }
    }
    const ret = (m[2] ?? '').trim();
    if (ret.length && !ret.includes('{')) {
      const bs = src.indexOf('{', m.index + m[0].length);
      if (bs !== -1) {
        const ft = src.slice(bs+1, bs+80).trim().match(/^([^\n;{}]+)/)?.[1].trim().slice(0,20) ?? '';
        if (ft.length) {
          const vh = nibHex(ft,4);
          entries.push({ kind:'ret', typeStr:ret, tid:iType(nibHex(ret,6)), vid:iVal(vh), valHex:vh });
        }
      }
    }
  }
  const fldRe = /\b(\w+)\s*:\s*([\w&'<>[\] ,*]+?)\s*,/g;
  while ((m = fldRe.exec(src)) !== null) {
    const name = m[1], t = m[2].trim(), FH = nibHex('_f__',4);
    if (!['let','fn','use','pub','mod','impl'].includes(name) && t.length)
      entries.push({ kind:'field', typeStr:t, tid:iType(nibHex(t,6)), vid:iVal(FH), valHex:FH });
  }
  return entries;
}

// ── leave-one-out 評価 ────────────────────────────────────
function collectRs(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRs(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

const DIR   = new URL('./github_corpus', import.meta.url).pathname;
const files = collectRs(DIR);
const texts = files.map(f => readFileSync(f, 'utf-8'));

// フォールバック解決
function buildResolver(knownSet, typeVocab, typeList, typeStrById, valVocab, valList, RUST_HEX_VAL) {
  const RUST_ID = typeVocab.get(RUST_HEX_VAL);
  const typeGramSets = typeStrById.map(t => t ? typeNibGrams(t) : new Set());
  const valGramSets  = valList.map(h => valNibGrams(h));

  // 虚構トークン用インデックス: type_id → Set<val_id>
  const valsByTypeId = new Map();
  for (const g of knownSet) {
    const tid = g >>> 20, vid = g & 0xFFFFF;
    if (!valsByTypeId.has(tid)) valsByTypeId.set(tid, new Set());
    valsByTypeId.get(tid).add(vid);
  }

  function nearestType(typeStr, minSim = 0.05) {
    const qg = typeNibGrams(typeStr);
    let bestId = -1, bestSim = minSim;
    for (let id = 0; id < typeList.length; id++) {
      const gs = typeGramSets[id];
      if (!gs || !gs.size) continue;
      const s = jaccard(qg, gs);
      if (s > bestSim) { bestSim = s; bestId = id; }
    }
    return { id: bestId, sim: bestSim };
  }
  function nearestVal(valHex, minSim = 0.10) {
    if (!valHex) return { id: -1, sim: 0 };
    const qg = valNibGrams(valHex);
    let bestId = -1, bestSim = minSim;
    for (let id = 0; id < valList.length; id++) {
      const gs = valGramSets[id];
      if (!gs || !gs.size) continue;
      const s = jaccard(qg, gs);
      if (s > bestSim) { bestSim = s; bestId = id; }
    }
    return { id: bestId, sim: bestSim };
  }
  // ⑥ 虚構推定: top-k 近傍型の VAL 和集合に vid が含まれるか
  function fictitiousResolve(typeStr, vid, k = 5, minSim = 0.05) {
    if (vid === undefined) return false;
    const qg = typeNibGrams(typeStr);
    const scored = [];
    for (let id = 0; id < typeList.length; id++) {
      const gs = typeGramSets[id];
      if (!gs || !gs.size) continue;
      const s = jaccard(qg, gs);
      if (s >= minSim) scored.push({ id, sim: s });
    }
    scored.sort((a, b) => b.sim - a.sim);
    for (const { id } of scored.slice(0, k)) {
      const vset = valsByTypeId.get(id);
      if (vset && vset.has(vid)) return true;
    }
    return false;
  }

  return function resolve(e) {
    if (e.kind === 'param' || e.kind === 'field') return 'skip';
    const tid = e.tid, vid = e.vid;
    const try_ = (t, v) => t !== undefined && v !== undefined && knownSet.has((t << 20) | v);

    if (try_(tid, vid)) return 'exact';
    if (try_(RUST_ID, vid)) return 'rust_fb';
    const nt = nearestType(e.typeStr);
    if (nt.id >= 0 && try_(nt.id, vid)) return 'type_sim';
    const nv = nearestVal(e.valHex);
    if (tid !== undefined && nv.id >= 0 && try_(tid, nv.id)) return 'val_sim';
    if (nt.id >= 0 && nv.id >= 0 && nt.sim >= 0.25 && nv.sim >= 0.25 && try_(nt.id, nv.id)) return 'both_sim';
    if (fictitiousResolve(e.typeStr, vid)) return 'fictitious';
    return 'alien';
  };
}

// ── メイン評価ループ ──────────────────────────────────────
const RUST_HEX = nibHex('rust', 6);

// インフラ行列
function buildKnownSet(excludeIdx) {
  const tv = new Map(), tl = [], vv = new Map(), vl = [];
  const tsb = [];  // typeStrById: id → original string

  function record(entries) {
    for (const e of entries) {
      ks.add((e.tid << 20) | e.vid);
      if (e.typeStr && e.typeStr !== 'rust' && e.tid < tl.length && !tsb[e.tid])
        tsb[e.tid] = e.typeStr;
    }
  }

  const ks = new Set();
  record(extractEntries(INFRA_CODE, tv, tl, vv, vl, RUST_HEX));
  for (let i = 0; i < files.length; i++) {
    if (i === excludeIdx) continue;
    record(extractEntries(texts[i], tv, tl, vv, vl, RUST_HEX));
  }
  // 配列長を tl に合わせる
  while (tsb.length < tl.length) tsb.push('');
  return { ks, tv, tl, vv, vl, tsb };
}

let totalEntries = 0, totalAlien = 0;
const byStatus = { exact:0, rust_fb:0, type_sim:0, val_sim:0, both_sim:0, fictitious:0, alien:0 };
const fileResults = [];

for (let i = 0; i < files.length; i++) {
  const { ks, tv, tl, vv, vl, tsb } = buildKnownSet(i);
  const resolve = buildResolver(ks, tv, tl, tsb, vv, vl, RUST_HEX);

  // テスト: ファイル i の entries (ローカル語彙で再生成)
  const tv2 = new Map(tv), tl2 = [...tl], vv2 = new Map(vv), vl2 = [...vl];
  const testEntries = extractEntries(texts[i], tv2, tl2, vv2, vl2, RUST_HEX);

  let fAlien = 0, fTotal = 0;
  for (const e of testEntries) {
    const r = resolve(e);
    if (r === 'skip') continue;
    fTotal++;
    byStatus[r] = (byStatus[r] ?? 0) + 1;
    if (r === 'alien') fAlien++;
  }
  totalEntries += fTotal;
  totalAlien   += fAlien;

  const fname = files[i].split('/').slice(-2).join('/');
  const er = fTotal ? (fAlien / fTotal * 100).toFixed(1) : '0.0';
  fileResults.push({ fname, fAlien, fTotal, er: parseFloat(er) });
}

// ── 出力 ─────────────────────────────────────────────────
fileResults.sort((a, b) => b.er - a.er);
console.log('leave-one-out 評価  (corpus: 35 files, infra: 65 grams)\n');
console.log('alien率  ファイル                                entries  alien');
console.log('──────────────────────────────────────────────────────────────');
for (const r of fileResults) {
  const bar = '▓'.repeat(Math.round(r.er / 5)).padEnd(20);
  console.log(`${r.er.toFixed(1).padStart(5)}%  ${bar}  ${r.fname.padEnd(38)}  ${String(r.fTotal).padStart(4)}  ${r.fAlien}`);
}

const avgAlien = (totalAlien / totalEntries * 100).toFixed(2);
console.log('──────────────────────────────────────────────────────────────');
console.log(`avg alien: ${avgAlien}%   total: ${totalEntries} entries   alien: ${totalAlien}`);
console.log('\n解決段階の内訳:');
for (const [k, v] of Object.entries(byStatus))
  console.log(`  ${k.padEnd(10)} ${v.toString().padStart(5)}  (${(v/totalEntries*100).toFixed(1)}%)`);
