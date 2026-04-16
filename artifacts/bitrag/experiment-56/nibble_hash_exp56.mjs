#!/usr/bin/env node
/**
 * Experiment 56: Nibble Hash Matrix — 2D行列表現と可逆圧縮探索
 *
 * 調査内容:
 * A) 1D DocBits vs 2D 16×16行列の類似度精度比較
 *    - 芥川コーパス 210フラグメントの全ペア (210×209/2) で比較
 *    - IDF²加重 Jaccard を基準 (ground truth) として精度測定
 *
 * B) (hash_hi, hash_lo) ペアを使ったトークン可逆圧縮
 *    - n-gram → (hi,lo) 座標に変換 → 辞書で復元
 *    - 圧縮率・再現率・衝突統計を測定
 */

import { readFileSync, writeFileSync, mkdirSync } from 'fs';
import { join, dirname } from 'path';
import { fileURLToPath } from 'url';

const __dir = dirname(fileURLToPath(import.meta.url));
const CORPUS_PATH = join(__dir, '../experiment-20/corpus.txt');
const OUT_DIR = join(__dir, 'results');
mkdirSync(OUT_DIR, { recursive: true });

// ── nibble hash matrix (Rustと同一アルゴリズム) ─────────────────────────────

function rol8(v, n) {
    n = ((n % 8) + 8) % 8;
    return ((v << n) | (v >>> (8 - n))) & 0xFF;
}

/**
 * hash1: ADD+ROL+XOR 2×4行列ハッシュ (C11 nibble_hash_matrix)
 * @param {string} s 入力文字列
 * @returns {[number, number]} [hash_hi, hash_lo] ∈ [0,255]²
 */
function nibbleHashMatrix(s) {
    // UTF-8 バイト列に変換
    const enc = new TextEncoder();
    const data = enc.encode(s);
    const len = data.length & 0xFF;

    const mat = [
        [len, (len * 3) & 0xFF, (len * 7) & 0xFF, (len * 11) & 0xFF],
        [(len * 5) & 0xFF, (len * 13) & 0xFF, (len * 17) & 0xFF, (len * 19) & 0xFF],
    ];

    for (let i = 0; i < data.length; i++) {
        const b = data[i];
        const col = i % 4;
        const rot0 = col + 1;
        const rot1 = ((col + 2) % 4) + 1;

        // 行0 (lo): ADD → ROL → XOR
        mat[0][col] = (mat[0][col] + b) & 0xFF;
        mat[0][col] = rol8(mat[0][col], rot0);
        mat[0][col] ^= b;

        // 行1 (hi): XOR → ADD → ROL
        mat[1][col] ^= b;
        mat[1][col] = (mat[1][col] + mat[0][col]) & 0xFF;
        mat[1][col] = rol8(mat[1][col], rot1);
    }

    // ファイナライザ: 2段クロスミキシング (Rust と同じ更新順: mat[0][col] 先に更新)
    for (let r = 0; r < 2; r++) {
        for (let col = 0; col < 4; col++) {
            const nc = (col + 1) % 4;
            const nc2 = (col + 2) % 4;
            // Rust と同じ順序: mat[0][col] を先に更新し、mat[1][col] が新値を使う
            mat[0][col] = rol8((mat[0][col] + mat[0][nc]) & 0xFF, col + 1) ^ mat[1][nc2];
            mat[1][col] = rol8((mat[1][col] + mat[0][col]) & 0xFF, ((col + 2) % 4) + 1) ^ mat[0][nc];
        }
    }

    const lo = mat[0][0] ^ mat[0][1] ^ mat[0][2] ^ mat[0][3];
    const hi = mat[1][0] ^ mat[1][1] ^ mat[1][2] ^ mat[1][3];
    return [hi, lo];
}

// ── n-gram 生成 ──────────────────────────────────────────────────────────────

function ngrams(text, n) {
    const chars = [...text];
    const result = [];
    for (let i = 0; i <= chars.length - n; i++) {
        result.push(chars.slice(i, i + n).join(''));
    }
    return result;
}

function gramSet(text) {
    const s = new Set();
    for (const n of [2, 3, 4]) {
        for (const g of ngrams(text, n)) s.add(g);
    }
    return s;
}

// ── コーパス読み込み ─────────────────────────────────────────────────────────

const corpus = readFileSync(CORPUS_PATH, 'utf-8')
    .split('\n')
    .filter(l => l.trim().length > 0);

console.log(`コーパス: ${corpus.length} フラグメント`);

// 全フラグメントの gram_set を計算
const gramSets = corpus.map(t => gramSet(t));

// ── 語彙・IDF 構築 ───────────────────────────────────────────────────────────

const N = corpus.length;
const dfMap = new Map();
for (const gs of gramSets) {
    for (const g of gs) dfMap.set(g, (dfMap.get(g) ?? 0) + 1);
}

const vocab = [...dfMap.keys()].sort();
const V = vocab.length;
const gramIdx = new Map(vocab.map((g, i) => [g, i]));

function idf(g) {
    const d = dfMap.get(g) ?? 0;
    if (!d) return 0;
    return Math.log((N + 1) / (d + 1)) + 1;
}

const idfSq = new Float32Array(V);
for (let i = 0; i < V; i++) {
    const v = idf(vocab[i]);
    idfSq[i] = v * v;
}

console.log(`語彙サイズ: ${V}`);

// ── 1D DocBits 構築 ──────────────────────────────────────────────────────────

const NW = Math.ceil(V / 32);

function toDocBits(gs) {
    const words = new Uint32Array(NW);
    for (const g of gs) {
        const i = gramIdx.get(g);
        if (i !== undefined) words[i >> 5] |= 1 << (i & 31);
    }
    return words;
}

// Jaccard (binary) 1D
function jaccardBin1D(a, b) {
    let inter = 0, union = 0;
    for (let i = 0; i < NW; i++) {
        inter += popcount(a[i] & b[i]);
        union += popcount(a[i] | b[i]);
    }
    return union === 0 ? 0 : inter / union;
}

// IDF² Jaccard 1D
function jaccardIdf1D(a, b) {
    let inter = 0, union = 0;
    for (let i = 0; i < NW; i++) {
        let bits = a[i] & b[i];
        while (bits) { const lsb = bits & -bits; inter += idfSq[(i << 5) + Math.clz32(lsb) ^ 31]; bits &= bits - 1; }
        bits = a[i] | b[i];
        while (bits) { const lsb = bits & -bits; union += idfSq[(i << 5) + Math.clz32(lsb) ^ 31]; bits &= bits - 1; }
    }
    return union < 1e-9 ? 0 : inter / union;
}

function popcount(x) {
    x = x - ((x >>> 1) & 0x55555555);
    x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
    return (((x + (x >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
}

// ── 2D 16×16 nibble hash 行列構築 ────────────────────────────────────────────
// 16×16 = 256 bits = 8 × Uint32

function toMatrix16x16(gs) {
    const mat = new Uint32Array(8); // 256 bits
    for (const g of gs) {
        const [hi, lo] = nibbleHashMatrix(g);
        const row = hi >> 4; // [0,15]
        const col = lo >> 4; // [0,15]
        const bit = row * 16 + col; // [0,255]
        mat[bit >> 5] |= 1 << (bit & 31);
    }
    return mat;
}

// Jaccard (binary) 2D
function jaccardBin2D(a, b) {
    let inter = 0, union = 0;
    for (let i = 0; i < 8; i++) {
        inter += popcount(a[i] & b[i]);
        union += popcount(a[i] | b[i]);
    }
    return union === 0 ? 0 : inter / union;
}

// ── 類似度計算 ───────────────────────────────────────────────────────────────

console.log('\n[A] 1D vs 2D 類似度精度比較を計算中...');
const t0 = Date.now();

const docBits = gramSets.map(toDocBits);
const matBits = gramSets.map(toMatrix16x16);

// サンプリング: 全N*(N-1)/2 ペアから最大 2000 ペアを評価
const SAMPLE = Math.min(2000, (N * (N - 1)) / 2 | 0);
const pairs = [];
for (let i = 0; i < N && pairs.length < SAMPLE; i++) {
    for (let j = i + 1; j < N && pairs.length < SAMPLE; j++) {
        pairs.push([i, j]);
    }
}

// 各ペアで 3種類の類似度を計算
const scores1D_idf = new Float32Array(pairs.length);
const scores1D_bin = new Float32Array(pairs.length);
const scores2D_bin = new Float32Array(pairs.length);

for (let p = 0; p < pairs.length; p++) {
    const [i, j] = pairs[p];
    scores1D_idf[p] = jaccardIdf1D(docBits[i], docBits[j]);
    scores1D_bin[p] = jaccardBin1D(docBits[i], docBits[j]);
    scores2D_bin[p] = jaccardBin2D(matBits[i], matBits[j]);
}

// Spearman 相関 (IDF基準 vs 1D binary, IDF基準 vs 2D binary)
function rankArray(arr) {
    const indexed = Array.from(arr, (v, i) => ({ v, i }));
    indexed.sort((a, b) => a.v - b.v);
    const ranks = new Float32Array(arr.length);
    for (let i = 0; i < indexed.length; i++) ranks[indexed[i].i] = i;
    return ranks;
}

function spearman(a, b) {
    const ra = rankArray(a), rb = rankArray(b);
    let d2 = 0;
    for (let i = 0; i < ra.length; i++) { const d = ra[i] - rb[i]; d2 += d * d; }
    const n = ra.length;
    return 1 - 6 * d2 / (n * (n * n - 1));
}

const spear1D = spearman(scores1D_idf, scores1D_bin);
const spear2D = spearman(scores1D_idf, scores2D_bin);

// Precision@k 比較 (各クエリの top-10)
function precisionAtK(idfScores, testScores, k, queryIdx, n) {
    // idfScores[i*N+j] 形式 (全ペアは pairs 配列で管理)
    // クエリ queryIdx に対する ペアを探す
    const idfRanked = [], testRanked = [];
    for (let p = 0; p < pairs.length; p++) {
        const [a, b] = pairs[p];
        if (a === queryIdx || b === queryIdx) {
            const other = a === queryIdx ? b : a;
            idfRanked.push({ other, score: idfScores[p] });
            testRanked.push({ other, score: testScores[p] });
        }
    }
    idfRanked.sort((a, b) => b.score - a.score);
    testRanked.sort((a, b) => b.score - a.score);
    const topIdf = new Set(idfRanked.slice(0, k).map(x => x.other));
    const topTest = testRanked.slice(0, k).map(x => x.other);
    return topTest.filter(x => topIdf.has(x)).length / k;
}

let p10_1D = 0, p10_2D = 0;
const Q_SAMPLES = 20;
for (let q = 0; q < Q_SAMPLES; q++) {
    const qi = (q * Math.floor(N / Q_SAMPLES)) % N;
    p10_1D += precisionAtK(scores1D_idf, scores1D_bin, 10, qi, N);
    p10_2D += precisionAtK(scores1D_idf, scores2D_bin, 10, qi, N);
}
p10_1D /= Q_SAMPLES;
p10_2D /= Q_SAMPLES;

const timeA = Date.now() - t0;

console.log(`  Spearman(IDF vs 1D_bin): ${spear1D.toFixed(4)}`);
console.log(`  Spearman(IDF vs 2D_bin): ${spear2D.toFixed(4)}`);
console.log(`  Precision@10(1D_bin): ${(p10_1D * 100).toFixed(1)}%`);
console.log(`  Precision@10(2D_bin): ${(p10_2D * 100).toFixed(1)}%`);
console.log(`  時間: ${timeA}ms`);

// ── B) 可逆圧縮探索 ──────────────────────────────────────────────────────────

console.log('\n[B] (hash_hi, hash_lo) 可逆圧縮パイプラインを実行中...');
const t1 = Date.now();

// 全語彙 n-gram の (hi, lo) ハッシュを計算
// coord → [grams] の辞書を構築
const coordToGrams = new Map(); // key: `${hi},${lo}` → Set<string>
const gramToCoord = new Map(); // gram → [hi, lo]

for (const g of vocab) {
    const [hi, lo] = nibbleHashMatrix(g);
    gramToCoord.set(g, [hi, lo]);
    const key = (hi << 8) | lo;
    if (!coordToGrams.has(key)) coordToGrams.set(key, new Set());
    coordToGrams.get(key).add(g);
}

// 衝突統計
const coordCounts = [...coordToGrams.values()].map(s => s.size);
const collisions = coordCounts.filter(c => c > 1);
const maxCollision = Math.max(...coordCounts);
const avgCollision = coordCounts.reduce((a, b) => a + b, 0) / coordCounts.length;
const collisionRate = collisions.length / coordCounts.length;

console.log(`  使用座標数: ${coordToGrams.size} / 65536`);
console.log(`  衝突あり座標: ${collisions.length} (${(collisionRate * 100).toFixed(1)}%)`);
console.log(`  最大衝突数: ${maxCollision}`);
console.log(`  平均衝突数: ${avgCollision.toFixed(2)}`);

// 圧縮・復元パイプライン
// 各フラグメントの n-gram 集合を座標列に変換し、復元率を測定
let totalGrams = 0, recoveredGrams = 0;
let totalOrigBytes = 0, totalCompBytes = 0;
const docResults = [];

for (let docIdx = 0; docIdx < corpus.length; docIdx++) {
    const text = corpus[docIdx];
    const gs = gramSets[docIdx];
    if (gs.size === 0) continue;

    // 圧縮: gram → 座標
    const coordList = [];
    const collisionList = []; // 衝突 gram は補完リストへ

    for (const g of gs) {
        const [hi, lo] = gramToCoord.get(g);
        const key = (hi << 8) | lo;
        const candidates = coordToGrams.get(key);

        coordList.push(key); // 2 bytes per coord

        // 衝突がある場合、どの gram かを特定するために gram 自体も補完リストに
        if (candidates.size > 1) {
            collisionList.push(g);
        }
    }

    // 復元: 座標 → gram 候補 (辞書引き)
    // 補完リスト付きの復元
    const recovered = new Set();
    for (const key of coordList) {
        const candidates = coordToGrams.get(key);
        if (!candidates) continue;
        if (candidates.size === 1) {
            // 衝突なし: 一意に復元
            recovered.add([...candidates][0]);
        } else {
            // 衝突あり: 補完リストで解決
            for (const g of candidates) {
                if (collisionList.includes(g)) recovered.add(g);
            }
        }
    }

    totalGrams += gs.size;
    recoveredGrams += [...recovered].filter(g => gs.has(g)).length;

    // バイト比較
    // 元: gram 文字列の合計バイト数 (UTF-8)
    const origBytes = [...gs].reduce((acc, g) => acc + new TextEncoder().encode(g).length + 1, 0);
    // 圧縮: 座標2バイト × ペア数 + 補完リスト
    const compBytes = coordList.length * 2 + collisionList.reduce((acc, g) => acc + new TextEncoder().encode(g).length + 1, 0);

    totalOrigBytes += origBytes;
    totalCompBytes += compBytes;

    docResults.push({
        doc: docIdx,
        gramCount: gs.size,
        recoveredCount: [...recovered].filter(g => gs.has(g)).length,
        coordCount: coordList.length,
        collisionCount: collisionList.length,
        origBytes,
        compBytes,
        ratio: compBytes / origBytes,
    });
}

const overallRecall = recoveredGrams / totalGrams;
const overallRatio = totalCompBytes / totalOrigBytes;

const timeB = Date.now() - t1;

console.log(`\n  再現率 (recall): ${(overallRecall * 100).toFixed(2)}%`);
console.log(`  圧縮率 (comp/orig bytes): ${overallRatio.toFixed(4)} (${(overallRatio * 100).toFixed(1)}%)`);
console.log(`  圧縮倍率: ${(1 / overallRatio).toFixed(2)}x`);
console.log(`  時間: ${timeB}ms`);

// サンプル文書の詳細
console.log('\n  [サンプル文書の詳細 (先頭5件)]');
for (const r of docResults.slice(0, 5)) {
    const recall = r.recoveredCount / r.gramCount;
    console.log(`  doc${r.doc}: ${r.gramCount}grams → ${r.coordCount}coords ` +
        `(衝突補完:${r.collisionCount}) recall=${(recall * 100).toFixed(1)}% ratio=${r.ratio.toFixed(3)}`);
}

// ── グリッド分布 (16×16) の可視化 ────────────────────────────────────────────

console.log('\n[C] 16×16グリッド分布統計...');
const grid = new Uint32Array(256); // 16×16 = 256 セル
for (const g of vocab) {
    const [hi, lo] = nibbleHashMatrix(g);
    const cell = (hi >> 4) * 16 + (lo >> 4);
    grid[cell]++;
}

const gridMin = Math.min(...grid);
const gridMax = Math.max(...grid);
const gridMean = grid.reduce((a, b) => a + b, 0) / 256;
const gridStd = Math.sqrt(grid.reduce((acc, c) => acc + (c - gridMean) ** 2, 0) / 256);
const gridCV = gridStd / gridMean; // 変動係数

console.log(`  グリッドセル数: 256 (16×16)`);
console.log(`  最小/最大/平均: ${gridMin}/${gridMax}/${gridMean.toFixed(1)}`);
console.log(`  標準偏差: ${gridStd.toFixed(1)} (変動係数: ${(gridCV * 100).toFixed(1)}%)`);
console.log(`  空セル数: ${[...grid].filter(c => c === 0).length}`);

// ── 結果を JSON 出力 ─────────────────────────────────────────────────────────

const result = {
    timestamp: new Date().toISOString(),
    corpus_size: N,
    vocab_size: V,

    A_similarity_comparison: {
        pairs_evaluated: pairs.length,
        spearman_1D_bin_vs_idf: spear1D,
        spearman_2D_bin_vs_idf: spear2D,
        precision_at_10_1D_bin: p10_1D,
        precision_at_10_2D_bin: p10_2D,
        time_ms: timeA,
        interpretation: {
            better_method: spear2D > spear1D ? '2D_16x16' : '1D_docbits',
            spear_delta: (spear2D - spear1D).toFixed(4),
            note: '2D行列はhash衝突で情報損失があるため1Dより低精度が予想される'
        }
    },

    B_reversible_compression: {
        total_grams: totalGrams,
        recovered_grams: recoveredGrams,
        recall: overallRecall,
        total_orig_bytes: totalOrigBytes,
        total_comp_bytes: totalCompBytes,
        compression_ratio: overallRatio,
        compression_factor: 1 / overallRatio,
        time_ms: timeB,
        collision_stats: {
            total_coords_used: coordToGrams.size,
            coords_with_collision: collisions.length,
            collision_rate: collisionRate,
            max_collision: maxCollision,
            avg_collision: avgCollision,
        }
    },

    C_grid_distribution: {
        cells: 256,
        min: gridMin,
        max: gridMax,
        mean: gridMean,
        std: gridStd,
        cv: gridCV,
        empty_cells: [...grid].filter(c => c === 0).length,
    },

    hypothesis: {
        H1: `2D 16×16行列はhash衝突で情報が損失するため、1D DocBitsより低精度`,
        H2: `(hash_hi,hash_lo)の256座標空間はV=${V}語彙に対して衝突が多く、単純な可逆圧縮は困難`,
        H3: `補完リスト付き方式で recall≥${(overallRecall * 100).toFixed(0)}%を達成`,
        next: [
            '衝突解決にコンテキスト(前後n-gram)を活用する方式の検討',
            'hash_hi×hash_lo の256座標をbitset(1D 256bit)として文書表現に使用する実験',
            'n-gramのサブセット(高IDF gram のみ)でハッシュ圧縮を試みる実験'
        ]
    }
};

const outPath = join(OUT_DIR, 'exp56_results.json');
writeFileSync(outPath, JSON.stringify(result, null, 2));
console.log(`\n結果を保存: ${outPath}`);

// サマリ表示
console.log('\n' + '═'.repeat(60));
console.log('Experiment 56 サマリ');
console.log('─'.repeat(60));
console.log(`[A] Spearman: 1D_bin=${spear1D.toFixed(3)}, 2D_bin=${spear2D.toFixed(3)}`);
console.log(`[A] P@10: 1D_bin=${(p10_1D*100).toFixed(1)}%, 2D_bin=${(p10_2D*100).toFixed(1)}%`);
console.log(`[B] 可逆圧縮 recall=${(overallRecall*100).toFixed(2)}%, ratio=${overallRatio.toFixed(4)}`);
console.log(`[B] 衝突率=${(collisionRate*100).toFixed(1)}%, 最大衝突=${maxCollision}`);
console.log(`[C] グリッドCV=${(gridCV*100).toFixed(1)}%, 空セル=${[...grid].filter(c=>c===0).length}`);
console.log('═'.repeat(60));
