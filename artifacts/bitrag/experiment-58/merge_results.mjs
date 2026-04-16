/**
 * merge_results.mjs
 * results-<file>.json を results.json にマージする
 */
import { readFileSync, writeFileSync, existsSync, readdirSync } from 'fs';
import { join, dirname } from 'path';
import { fileURLToPath } from 'url';

const __dirname = dirname(fileURLToPath(import.meta.url));

const base = existsSync(join(__dirname, 'results.json'))
  ? JSON.parse(readFileSync(join(__dirname, 'results.json'), 'utf-8'))
  : { experiment: 'E58', files: {} };

const perFiles = readdirSync(__dirname)
  .filter(f => f.startsWith('results-') && f.endsWith('.json'));

for (const pf of perFiles) {
  const data = JSON.parse(readFileSync(join(__dirname, pf), 'utf-8'));
  for (const [fname, fdata] of Object.entries(data.files ?? {})) {
    base.files[fname] = fdata;
    console.log(`  merged: ${fname} (from ${pf})`);
  }
}

base.merged_time = new Date().toISOString();
writeFileSync(join(__dirname, 'results.json'), JSON.stringify(base, null, 2), 'utf-8');
console.log(`\n✓ results.json 更新 (${Object.keys(base.files).length} files)`);
