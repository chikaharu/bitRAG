const RUST_KEYWORDS = new Set([
  "as", "async", "await", "break", "const", "continue", "crate", "dyn",
  "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
  "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
  "self", "Self", "static", "struct", "super", "trait", "true", "type",
  "unsafe", "use", "where", "while", "box", "do", "final", "macro",
  "override", "priv", "typeof", "unsized", "virtual", "yield",
]);

// Operators sorted by DESCENDING length to ensure longest-match first.
// This prevents "..=" from being tokenized as ".." + "=".
const OPERATORS = [
  "..=", "::", "->", "=>", "<=", ">=", "!=", "==", "&&", "||", "..",
  "<<", ">>",
  "<", ">", "&", "|", "^", "!", "~", "+", "-", "*", "/", "%", "=",
  "@", "#", "$",
].sort((a, b) => b.length - a.length);

/**
 * Determine whether a `'` at position `i` starts a lifetime annotation or a char literal.
 *
 * Rules (mirrors the Rust reference):
 * - `'\...'` (escape sequence) → char literal
 * - `'x'` where x is a single char followed immediately by `'` → char literal
 * - `'identifier` where identifier is a letter/underscore sequence NOT ending in `'` → lifetime
 */
function isLifetimeAt(src: string, i: number): boolean {
  // i points at the opening `'`
  const next = src[i + 1];
  if (next === undefined) return false;
  // Escape sequences always start a char literal
  if (next === "\\") return false;
  // If next char is a letter or underscore...
  if (/[a-zA-Z_]/.test(next)) {
    // Peek forward: if the char 2 positions ahead is `'` and the identifier
    // is length 1, this is `'x'` — a char literal.
    // Lifetimes have length >= 1 identifier with no closing quote immediately after the identifier.
    const ch2 = src[i + 2];
    if (ch2 === "'") {
      // Pattern: 'x' — single identifier char followed by closing quote → char literal
      return false;
    }
    // Everything else is a lifetime: 'ab, 'static, '_, etc.
    return true;
  }
  // Non-identifier character after `'` → char literal (e.g., '\n' is handled via escape, ''' etc.)
  return false;
}

export function tokenizeRust(code: string): string[] {
  const tokens: string[] = [];
  let i = 0;
  const src = code;

  while (i < src.length) {
    const ch = src[i];

    // Skip whitespace
    if (/\s/.test(ch)) { i++; continue; }

    // Line comment
    if (src.startsWith("//", i)) {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }

    // Block comment
    if (src.startsWith("/*", i)) {
      i += 2;
      while (i < src.length && !src.startsWith("*/", i)) i++;
      i += 2;
      continue;
    }

    // String literal
    if (ch === '"') {
      i++;
      while (i < src.length && src[i] !== '"') {
        if (src[i] === "\\") { i++; } // skip escaped char
        i++;
      }
      i++; // closing "
      tokens.push("STRING_LIT");
      continue;
    }

    // Lifetime annotation or char literal — must distinguish before operator matching
    if (ch === "'") {
      if (isLifetimeAt(src, i)) {
        // Consume: ' followed by identifier chars
        i++; // skip the '
        while (i < src.length && /[a-zA-Z0-9_]/.test(src[i])) i++;
        tokens.push("LIFETIME");
      } else {
        // Char literal: consume up to the closing '
        i++;
        if (i < src.length && src[i] === "\\") {
          i++; // skip escape indicator
          i++; // skip escaped char
        } else if (i < src.length && src[i] !== "'") {
          i++; // skip the single char
        }
        if (i < src.length && src[i] === "'") i++; // skip closing '
        tokens.push("CHAR_LIT");
      }
      continue;
    }

    // Numeric literal
    if (/[0-9]/.test(ch)) {
      while (i < src.length && /[0-9a-fA-F_xXbBoO.]/.test(src[i])) i++;
      // skip type suffix like u32, i64, f64, usize
      while (i < src.length && /[a-zA-Z_]/.test(src[i])) i++;
      tokens.push("NUM_LIT");
      continue;
    }

    // Identifiers and keywords
    if (/[a-zA-Z_]/.test(ch)) {
      let word = "";
      while (i < src.length && /[a-zA-Z0-9_]/.test(src[i])) {
        word += src[i]; i++;
      }
      tokens.push(RUST_KEYWORDS.has(word) ? word : "IDENT");
      continue;
    }

    // Multi-char operators — sorted longest first so ..= is tried before ..
    let matched = false;
    for (const op of OPERATORS) {
      if (src.startsWith(op, i)) {
        tokens.push(op);
        i += op.length;
        matched = true;
        break;
      }
    }
    if (matched) continue;

    // Punctuation
    if (/[(){}\[\];,.]/.test(ch)) {
      tokens.push(ch);
      i++;
      continue;
    }

    // Unknown – skip
    i++;
  }

  return tokens;
}

export function rustTokenNgrams(code: string, n: number[]): Set<string> {
  const tokens = tokenizeRust(code);
  const grams = new Set<string>();
  for (const size of n) {
    for (let i = 0; i <= tokens.length - size; i++) {
      grams.add(tokens.slice(i, i + size).join(" "));
    }
  }
  return grams;
}

export function queryToRustNgrams(query: string): Set<string> {
  // Query can be natural language keywords or actual Rust code.
  // Use 2-3 gram for corpus-compatible matching, plus raw word unigrams for keyword lookup.
  const codeGrams = rustTokenNgrams(query, [2, 3]);

  // Also include unigrams from the code for broader matching
  const uniGrams = rustTokenNgrams(query, [1]);
  for (const g of uniGrams) codeGrams.add(g);

  // Treat each space-separated word as a pseudo-token for natural-language keyword search
  const words = query.trim().split(/\s+/).filter(Boolean);
  for (const w of words) {
    codeGrams.add(w);
    const kw = RUST_KEYWORDS.has(w) ? w : "IDENT";
    codeGrams.add(kw);
  }

  // Add raw word n-grams from the query words (2-3)
  for (let size = 2; size <= 3; size++) {
    for (let i = 0; i <= words.length - size; i++) {
      codeGrams.add(words.slice(i, i + size).join(" "));
    }
  }

  return codeGrams;
}
