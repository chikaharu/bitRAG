#!/usr/bin/env node
// Validate that src/data/experiments.json covers every experiment-15X-* directory
// that has a README.md, and warn about stale or missing entries.
//
// Usage: node scripts/validate_experiments.mjs
//
// This is a lightweight drift detector — it does not try to re-extract numbers
// (those would require a full Markdown parser). It exits 1 if any expected
// experiment family is missing from the dataset.

import { readFileSync, readdirSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const DATA_PATH = join(ROOT, "src/data/experiments.json");

const data = JSON.parse(readFileSync(DATA_PATH, "utf8"));
const known = new Set(data.map(e => e.id));

const CORPUS_FROM_DIR = name => {
  if (name.endsWith("-law")) return "law";
  if (name.endsWith("-github-rust")) return "rust";
  if (name.endsWith("-github-mixture")) return "mixture";
  return null;
};

const FAMILY_FROM_DIR = name => {
  // experiment-155b-law -> E155b
  const m = name.match(/^experiment-(\d+[a-z]?)-/);
  return m ? `E${m[1]}` : null;
};

const dirs = readdirSync(ROOT)
  .filter(n => /^experiment-15[2-9]/.test(n) || /^experiment-160-/.test(n) || /^experiment-161-/.test(n))
  .filter(n => existsSync(join(ROOT, n, "README.md")));

let missing = 0;
let ok = 0;
for (const d of dirs) {
  const family = FAMILY_FROM_DIR(d);
  const corpus = CORPUS_FROM_DIR(d);
  if (!family || !corpus) continue;
  const id = `${family}-${corpus}`;
  if (!known.has(id)) {
    console.error(`MISSING: ${id} (dir: ${d})`);
    missing++;
  } else {
    ok++;
  }
}

console.log(`\nDataset entries: ${data.length}`);
console.log(`Matched (dir → entry): ${ok}`);
console.log(`Missing entries: ${missing}`);

if (missing > 0) {
  console.error(
    "\nUpdate src/data/experiments.json to cover the missing experiments " +
      "(see corresponding README.md files).",
  );
  process.exit(1);
}

console.log("OK");
