#!/usr/bin/env node
// Fetch princeton-nlp/SWE-bench_Lite (test split, 300 rows) via HuggingFace datasets server.
// Output: data/swe_bench_lite/instances.jsonl  (one JSON per line: {instance_id, repo, base_commit, patch})
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.resolve(here, '..', 'data', 'swe_bench_lite');
fs.mkdirSync(outDir, { recursive: true });
const outFile = path.join(outDir, 'instances.jsonl');

const DATASET = 'princeton-nlp/SWE-bench_Lite';
const SPLIT = 'test';
const PAGE = 100;
const TOTAL = 300; // SWE-bench Lite test split size

const base = `https://datasets-server.huggingface.co/rows?dataset=${encodeURIComponent(DATASET)}&config=default&split=${SPLIT}`;

const out = fs.createWriteStream(outFile);
let written = 0;

for (let off = 0; off < TOTAL; off += PAGE) {
  const url = `${base}&offset=${off}&length=${PAGE}`;
  process.stderr.write(`fetch offset=${off}\n`);
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} for ${url}`);
  }
  const json = await res.json();
  if (!Array.isArray(json.rows)) {
    throw new Error(`unexpected payload at offset=${off}`);
  }
  for (const item of json.rows) {
    const r = item.row || {};
    out.write(JSON.stringify({
      instance_id: r.instance_id,
      repo: r.repo,
      base_commit: r.base_commit,
      patch: r.patch,
    }) + '\n');
    written += 1;
  }
}

out.end();
console.log(`wrote ${written} rows -> ${outFile}`);
