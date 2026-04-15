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

// ── Shift + popcount Jaccard ──────────────────────────────
// nibble gram → 1024-bit bitset (32×Uint32)
// TYPE_N/VAL_N = [2,4,6,8]: セグメント 0-3 各 256 bits
// bit = (segIdx << 8) | (gramInt & 0xFF)
function popcount32(v) {
  v = v | 0;
  v -= (v >>> 1) & 0x55555555;
  v  = (v & 0x33333333) + ((v >>> 2) & 0x33333333);
  v  = (v + (v >>> 4)) & 0x0F0F0F0F;
  return Math.imul(v, 0x01010101) >>> 24;
}
function jaccardBits(a, b) {
  let inter = 0, union = 0;
  for (let i = 0; i < 32; i++) {
    inter += popcount32(a[i] & b[i]);
    union += popcount32(a[i] | b[i]);
  }
  return union === 0 ? 0 : inter / union;
}
function typeGramBits(str) {
  const bits = new Uint32Array(32);
  const bytes = Buffer.from(str, 'utf8'), nib = [];
  for (const b of bytes) {
    nib.push((b >> 4) & 0xF, b & 0xF);
    for (let si = 0; si < TYPE_N.length; si++) {
      const n = TYPE_N[si];
      if (nib.length < n) continue;
      let gv = 0;
      for (let j = nib.length - n; j < nib.length; j++) gv = (gv << 4) | nib[j];
      const bit = (si << 8) | (gv & 0xFF);
      bits[bit >>> 5] |= 1 << (bit & 31);
    }
  }
  return bits;
}
function valGramBits(valHex) {
  const bits = new Uint32Array(32);
  const nibs = [...valHex].map(c => parseInt(c, 16));
  for (let si = 0; si < VAL_N.length; si++) {
    const n = VAL_N[si];
    for (let i = 0; i <= nibs.length - n; i++) {
      let gv = 0;
      for (let j = i; j < i + n; j++) gv = (gv << 4) | nibs[j];
      const bit = (si << 8) | (gv & 0xFF);
      bits[bit >>> 5] |= 1 << (bit & 31);
    }
  }
  return bits;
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
function buildResolver(knownSet, realKnownSet, typeVocab, typeList, typeStrById, valVocab, valList) {
  const RUST_ID = typeVocab.get(nibHex('rust', 6));
  const typeBitsets = typeStrById.map(t => t ? typeGramBits(t) : null);
  const valBitsets  = valList.map(h => valGramBits(h));

  // 逆算用 双方向 index (knownSet から構築)
  const valToTypes = new Map();  // val_id → Set<type_id>  H(TYPE|VAL)
  const typeToVals = new Map();  // type_id → Set<val_id>  H(VAL|TYPE)
  for (const gram of knownSet) {
    const ti = gram >>> 20, vi = gram & 0xFFFFF;
    if (!valToTypes.has(vi)) valToTypes.set(vi, new Set());
    valToTypes.get(vi).add(ti);
    if (!typeToVals.has(ti)) typeToVals.set(ti, new Set());
    typeToVals.get(ti).add(vi);
  }

  function nearestType(typeStr, minSim = 0.05) {
    const qb = typeGramBits(typeStr);
    let bestId = -1, bestSim = minSim;
    for (let id = 0; id < typeList.length; id++) {
      const b = typeBitsets[id];
      if (!b) continue;
      const s = jaccardBits(qb, b);
      if (s > bestSim) { bestSim = s; bestId = id; }
    }
    return { id: bestId, sim: bestSim };
  }
  function nearestVal(valHex, minSim = 0.10) {
    if (!valHex) return { id: -1, sim: 0 };
    const qb = valGramBits(valHex);
    let bestId = -1, bestSim = minSim;
    for (let id = 0; id < valList.length; id++) {
      const b = valBitsets[id];
      if (!b) continue;
      const s = jaccardBits(qb, b);
      if (s > bestSim) { bestSim = s; bestId = id; }
    }
    return { id: bestId, sim: bestSim };
  }
  return function resolve(e) {
    if (e.kind === 'param' || e.kind === 'field') return 'skip';
    const tid = e.tid, vid = e.vid;
    const inReal = (t, v) => t !== undefined && v !== undefined && realKnownSet.has((t << 20) | v);
    const inFull = (t, v) => t !== undefined && v !== undefined && knownSet.has((t << 20) | v);

    // ① オリジナル: real corpus hit (00)
    if (inReal(tid, vid)) return 'exact';
    // ①' 前向き虚構: 虚構挿入済み (10|10)
    if (inFull(tid, vid)) return 'fwd_fictive';

    if (inReal(RUST_ID, vid) || inFull(RUST_ID, vid)) return 'rust_fb';
    const nt = nearestType(e.typeStr);
    if (nt.id >= 0 && inFull(nt.id, vid)) return 'type_sim';
    const nv = nearestVal(e.valHex);
    if (tid !== undefined && nv.id >= 0 && inFull(tid, nv.id)) return 'val_sim';
    if (nt.id >= 0 && nv.id >= 0 && nt.sim >= 0.25 && nv.sim >= 0.25 && inFull(nt.id, nv.id)) return 'both_sim';

    // ⑥ 後ろ向き虚構: test TYPE の top-k 近傍 union で VAL を逆引き (10)
    const qbt = typeGramBits(e.typeStr);
    const typeTop = [];
    for (let id = 0; id < typeList.length; id++) {
      const b = typeBitsets[id];
      if (!b) continue;
      const s = jaccardBits(qbt, b);
      if (s >= 0.05) typeTop.push({ id, s });
    }
    typeTop.sort((a, b) => b.s - a.s);

    if (vid !== undefined) {
      for (const { id } of typeTop.slice(0, 5)) {
        if (inFull(id, vid)) return 'bwd_fictive';
      }
    }

    // ⑦ 並列AND虚構: top-k TYPE × top-k VAL 全組み合わせ (01 AND 10 → 11)
    if (e.valHex) {
      const qbv = valGramBits(e.valHex);
      const valTop = [];
      for (let id = 0; id < valList.length; id++) {
        const b = valBitsets[id];
        if (!b) continue;
        const s = jaccardBits(qbv, b);
        if (s >= 0.05) valTop.push({ id, s });
      }
      valTop.sort((a, b) => b.s - a.s);
      for (const { id: ti } of typeTop.slice(0, 5)) {
        for (const { id: vi } of valTop.slice(0, 5)) {
          if (inFull(ti, vi)) return 'and_fictive';
        }
      }

      // ⑧ 論理softmax逆算: Σ_Ti softmax_w(Ti)×bits_Ti → ビット確率 → P≥0.5 で論理化
      // → consensus bitset を Jaccard で TYPE_test/VAL_test と比較
      const BETA = 5.0;
      function softmaxWeights(score) {
        let maxS = 0;
        for (let i = 0; i < score.length; i++) if (score[i] > maxS) maxS = score[i];
        let Z = 0;
        const w = new Float64Array(score.length);
        for (let i = 0; i < score.length; i++) { w[i] = Math.exp(BETA * (score[i] - maxS)); Z += w[i]; }
        for (let i = 0; i < w.length; i++) w[i] /= Z;
        return w;
      }
      function logicalSoftmaxBits(weights, bitsets) {
        // P(bit_b = 1) = Σ_i w[i] × I[bit_b ∈ bitsets[i]]
        // consensus[b] = 1 iff P(bit_b) ≥ 0.5
        const prob = new Float64Array(1024);  // 32 words × 32 bits
        for (let i = 0; i < weights.length; i++) {
          const wt = weights[i];
          if (wt < 1e-9) continue;
          const bs = bitsets[i];
          if (!bs) continue;
          for (let word = 0; word < 32; word++) {
            let v = bs[word];
            if (!v) continue;
            const base = word << 5;
            for (let bit = 0; v; bit++, v >>>= 1) {
              if (v & 1) prob[base | bit] += wt;
            }
          }
        }
        const consensus = new Uint32Array(32);
        for (let i = 0; i < 1024; i++) {
          if (prob[i] >= 0.5) consensus[i >> 5] |= 1 << (i & 31);
        }
        return consensus;
      }

      const qbt2 = typeGramBits(e.typeStr);
      {
        // 方向A: VAL_test ~→ vj の型スコア → 論理softmax consensus → Jaccard vs TYPE_test
        const typeScore = new Float64Array(typeList.length);
        for (const { id: vi, s: ws } of valTop.slice(0, 20)) {
          const tiSet = valToTypes.get(vi);
          if (!tiSet) continue;
          for (const ti of tiSet) typeScore[ti] += ws;
        }
        const w = softmaxWeights(typeScore);
        const consensus = logicalSoftmaxBits(w, typeBitsets);
        if (jaccardBits(qbt2, consensus) >= 0.05) return 'ent0_val2type';
      }

      const qbv2 = valGramBits(e.valHex);
      {
        // 方向B: TYPE_test ~→ ti の値スコア → 論理softmax consensus → Jaccard vs VAL_test
        const valScore = new Float64Array(valList.length);
        for (const { id: ti, s: ws } of typeTop.slice(0, 20)) {
          const viSet = typeToVals.get(ti);
          if (!viSet) continue;
          for (const vi of viSet) valScore[vi] += ws;
        }
        const w = softmaxWeights(valScore);
        const consensus = logicalSoftmaxBits(w, valBitsets);
        if (jaccardBits(qbv2, consensus) >= 0.05) return 'ent0_type2val';
      }

      // ⑨ 経路作成: 4-hop TYPE-VAL 二部グラフ橋渡し
      // TYPE_test ~→ Ti →(knownSet) Vi ←(knownSet) Ti' →(knownSet) Vi' ~→ VAL_test
      // Ti と Ti' は共有 VAL Vi を持つ → TYPE-TYPE 共起経路
      for (const { id: ti } of typeTop.slice(0, 10)) {
        const visTi = typeToVals.get(ti);
        if (!visTi) continue;
        for (const vi of visTi) {
          const tisPrime = valToTypes.get(vi);
          if (!tisPrime) continue;
          for (const tiP of tisPrime) {
            if (tiP === ti) continue;
            const visPrime = typeToVals.get(tiP);
            if (!visPrime) continue;
            for (const viP of visPrime) {
              const b = valBitsets[viP];
              if (b && jaccardBits(qbv2, b) >= 0.05) return 'path_bridge';
            }
          }
        }
      }
    }

    return 'alien';
  };
}

// ── メイン評価ループ ──────────────────────────────────────

// 虚構挿入: sim(Ti, Tj) >= θ の型ペアで VAL を転写して knownSet を拡張
// typeGramBits の 1024-bit bitset + jaccardBits で O(n²) を高速化
function fictivalInsertion(ks, typeBitsets, valsByTid, θ = 0.25) {
  const n = typeBitsets.length;
  let inserted = 0;
  for (let ti = 0; ti < n; ti++) {
    const vset = valsByTid.get(ti);
    if (!vset || !vset.size) continue;
    const bi = typeBitsets[ti];
    if (!bi) continue;
    for (let tj = 0; tj < n; tj++) {
      if (tj === ti) continue;
      const bj = typeBitsets[tj];
      if (!bj) continue;
      if (jaccardBits(bi, bj) < θ) continue;
      for (const vid of vset) {
        const ng = (tj << 20) | vid;
        if (!ks.has(ng)) { ks.add(ng); inserted++; }
      }
    }
  }
  return inserted;
}

// インフラ行列 + corpus + 虚構挿入
function buildKnownSet(excludeIdx) {
  const tv = new Map(), tl = [], vv = new Map(), vl = [];
  const tsb = [];

  function record(entries) {
    for (const e of entries) {
      ks.add((e.tid << 20) | e.vid);
      if (e.typeStr && e.typeStr !== 'rust' && e.tid < tl.length && !tsb[e.tid])
        tsb[e.tid] = e.typeStr;
    }
  }

  const ks = new Set();
  // infra 抽出前: rust nibble hex を仮決定
  const _rh = nibHex('rust', 6);
  record(extractEntries(INFRA_CODE, tv, tl, vv, vl, _rh));
  // infra 抽出後: tv に登録済みの実行ファイルキーを動的参照
  const rustHex = tv.has(_rh) ? _rh : (() => { throw new Error('rust not in vocab'); })();
  for (let i = 0; i < files.length; i++) {
    if (i === excludeIdx) continue;
    record(extractEntries(texts[i], tv, tl, vv, vl, rustHex));
  }
  while (tsb.length < tl.length) tsb.push('');

  // 虚構挿入: bitset で高速化
  const tbs = tsb.map(t => t ? typeGramBits(t) : null);
  const vbt = new Map();
  for (const g of ks) {
    const t = g >>> 20, v = g & 0xFFFFF;
    if (!vbt.has(t)) vbt.set(t, new Set());
    vbt.get(t).add(v);
  }
  const realKs = new Set(ks);   // 虚構挿入前のスナップショット
  fictivalInsertion(ks, tbs, vbt);

  return { ks, realKs, tv, tl, vv, vl, tsb, rustHex };
}

let totalEntries = 0, totalAlien = 0;
const byStatus = { exact:0, fwd_fictive:0, rust_fb:0, type_sim:0, val_sim:0, both_sim:0, bwd_fictive:0, and_fictive:0, ent0_val2type:0, ent0_type2val:0, path_bridge:0, alien:0 };
const fileResults = [];

for (let i = 0; i < files.length; i++) {
  const { ks, realKs, tv, tl, vv, vl, tsb, rustHex } = buildKnownSet(i);
  const resolve = buildResolver(ks, realKs, tv, tl, tsb, vv, vl);

  // テスト: ファイル i の entries (training vocab の rustHex を動的参照)
  const tv2 = new Map(tv), tl2 = [...tl], vv2 = new Map(vv), vl2 = [...vl];
  const testEntries = extractEntries(texts[i], tv2, tl2, vv2, vl2, rustHex);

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

// ── 4カテゴリ集計 (00 / 01 / 10 / 11) ───────────────────
const pct = n => (n / totalEntries * 100).toFixed(1);
const tagOf = {
  exact:       '00',
  fwd_fictive: '01',  // 前向き虚構 (build-time knownSet 挿入)
  rust_fb:     '01',  // infra 口座は build-time 設定
  type_sim:    '10',  // query-time TYPE 逆引き
  val_sim:     '10',  // query-time VAL 逆引き
  both_sim:    '10',  // query-time 両次元逆引き
  bwd_fictive: '10',  // 後ろ向き虚構 (query-time top-k union)
  and_fictive:   '11→00', // 並列AND虚構 (01 AND 10 → 11を脱出)
  ent0_val2type: '11→00', // H(TYPE|VAL)=0 逆算 (VAL→Ti→TYPE sim)
  ent0_type2val: '11→00', // H(VAL|TYPE)=0 逆算 (TYPE→Vi→VAL sim)
  path_bridge:   '11→00', // 4-hop 経路作成 (Ti→Vi←Ti'→Vi'~VAL)
  alien:         '11'
};
const cats = { '00':0, '01':0, '10':0, '11→00':0, '11':0 };
for (const [k, v] of Object.entries(byStatus)) cats[tagOf[k] ?? '11'] += v;

console.log('\n── カテゴリ (provenance 2-bit) ─────────────────────────────');
console.log(`  00     オリジナル        ${cats['00'].toString().padStart(4)}  (${pct(cats['00'])}%)`);
console.log(`  01     前向き虚構        ${cats['01'].toString().padStart(4)}  (${pct(cats['01'])}%)`);
console.log(`  10     後ろ向き虚構      ${cats['10'].toString().padStart(4)}  (${pct(cats['10'])}%)`);
console.log(`  11→00  並列AND虚構       ${cats['11→00'].toString().padStart(4)}  (${pct(cats['11→00'])}%)  ← 11脱出`);
console.log(`  11     虚偽(NOT)         ${cats['11'].toString().padStart(4)}  (${pct(cats['11'])}%)`);

console.log('\n── 解決段階の内訳 ──────────────────────────────────────────');
for (const [k, v] of Object.entries(byStatus)) {
  const tag = tagOf[k] ?? '??';
  const label = k === 'fwd_fictive' ? '前向き虚構'
              : k === 'bwd_fictive' ? '後ろ向き虚構'
              : k;
  console.log(`  [${tag}] ${label.padEnd(14)} ${v.toString().padStart(4)}  (${pct(v)}%)`);
}

// ── ペアワイズ類似度行列 M と冪乗 ─────────────────────────
// カテゴリ: 00=0, 01=1, 10=2, 11=3 (2-bit)
// M[i][j] = 1 - popcount(i XOR j) / 2  (ハミング類似度)
{
  const CATS = ['00','01','10','11'];
  const N = 4;

  function popcount2(v) { return (v & 1) + ((v >> 1) & 1); }
  function buildM() {
    return Array.from({length:N}, (_,i) =>
      Array.from({length:N}, (_,j) => 1 - popcount2(i ^ j) / 2));
  }
  function matMul(A, B) {
    return Array.from({length:N}, (_,i) =>
      Array.from({length:N}, (_,j) =>
        A[i].reduce((s, _, k) => s + A[i][k] * B[k][j], 0)));
  }
  function printMat(M, name) {
    const f = v => v.toFixed(4).padStart(8);
    console.log(`\n  ${name}  (行=i, 列=j)        ${CATS.map(c => c.padStart(8)).join('')}`);
    for (let i = 0; i < N; i++)
      console.log(`  ${CATS[i]}  ${M[i].map(f).join('')}`);
  }

  const M1 = buildM();
  const M2 = matMul(M1, M1);
  const M3 = matMul(M2, M1);
  const M4 = matMul(M2, M2);

  printMat(M1, 'M¹');
  printMat(M2, 'M²');
  printMat(M3, 'M³');
  printMat(M4, 'M⁴');

  // 固有値: λ=2 (×1), λ=1 (×2), λ=0 (×1)
  // M^k = (2^k/4)*J + (1/2)*I + (-1)^k*(1/4)*K  ← 解析解
  console.log('\n  固有値: λ=[2, 1, 1, 0]');
  console.log('  M^k 収束: k→∞ で (1/4)*J (全要素0.25の行列)');
}
