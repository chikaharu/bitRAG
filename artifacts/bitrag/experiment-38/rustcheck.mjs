// experiment-38: rustc 構文チェック ユーティリティ
// TYPE 文字列を `fn _() { let _: TYPE; }` に埋め込み rustc でチェック
// 判定:
//   exit 0                      → VALID (std 型)
//   "cannot find type/module"   → SYN_OK  (構文OK, 外部crateで未解決)
//   "expected type" 等          → SYN_ERR (構文エラー)

import { execSync } from 'child_process';
import { writeFileSync, unlinkSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';

// E0412: cannot find type `X`
// E0433: failed to resolve: use of unresolved module or unlinked crate `X`
// E0405: cannot find trait `X`   など → 全て「構文OK・外部参照」
const UNRESOLVED_RE = /cannot find (type|module|value|trait|crate) [`']|failed to resolve: use of unresolved (module|crate)/;

let _counter = 0;

export function rustTypeCheck(typeStr) {
  const id   = `_rt_${process.pid}_${_counter++}`;
  const file = join(tmpdir(), `${id}.rs`);
  const meta = join(tmpdir(), `${id}.d`);

  // ライフタイム名を型文字列から抽出して fn の generic パラメータに追加
  const lifetimes = [...new Set((typeStr.match(/'[a-z_][a-z0-9_]*/g) ?? [])
    .filter(l => l !== "'static"))];
  const ltParams = lifetimes.length ? `<${lifetimes.join(',')}>` : '';
  const src = `#![allow(unused)]\nfn _chk${ltParams}() { let _: ${typeStr}; }\n`;
  writeFileSync(file, src, 'utf-8');

  let stdout = '', stderr = '', exitCode = 0;
  try {
    const out = execSync(
      `rustc --edition 2021 --crate-type lib --emit=dep-info ` +
      `--cap-lints allow -o ${meta} ${file}`,
      { timeout: 8000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
    stdout = out;
  } catch (e) {
    exitCode = e.status ?? 1;
    stderr   = (e.stderr ?? '') + (e.stdout ?? '');
  }

  // クリーンアップ
  for (const f of [file, meta, meta+'.d']) {
    try { if (existsSync(f)) unlinkSync(f); } catch {}
  }

  if (exitCode === 0) {
    return { status: 'VALID',   detail: 'std/core で解決済み' };
  }
  if (UNRESOLVED_RE.test(stderr)) {
    // 構文は正しいが外部 crate や非 std 型
    const m = stderr.match(UNRESOLVED_RE);
    return { status: 'SYN_OK',  detail: `外部参照: ${m?.[0] ?? ''}` };
  }
  // 純粋な構文エラー
  const errLine = stderr.split('\n').find(l => l.startsWith('error')) ?? stderr.slice(0,120);
  return { status: 'SYN_ERR', detail: errLine.trim() };
}
