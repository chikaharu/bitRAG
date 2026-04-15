import { Router, type IRouter } from "express";
import { execFile } from "child_process";
import path from "path";
import fs from "fs";

const router: IRouter = Router();

const WORKSPACE_ROOT = path.resolve(process.cwd(), "../..");

const PLANNER_BINARY = path.join(
  WORKSPACE_ROOT,
  "artifacts/bitrag/experiment-34/rust/target/release/bitrag-planner"
);

function validateBinary(): string | null {
  if (!fs.existsSync(PLANNER_BINARY)) {
    return `bitrag-planner binary not found at ${PLANNER_BINARY}. Run 'cargo build --release' in artifacts/bitrag/experiment-34/rust/`;
  }
  return null;
}

function sanitizeFilePath(filePath: string): string | null {
  const resolved = path.resolve(WORKSPACE_ROOT, filePath);
  if (!resolved.startsWith(WORKSPACE_ROOT + path.sep) && resolved !== WORKSPACE_ROOT) {
    return null;
  }
  try {
    const real = fs.realpathSync(resolved);
    if (!real.startsWith(WORKSPACE_ROOT + path.sep) && real !== WORKSPACE_ROOT) {
      return null;
    }
    return real;
  } catch {
    return resolved;
  }
}

interface FileInput {
  path: string;
  content: string;
}

interface SelectedSentence {
  sentence: string;
  file_path: string;
  start_line: number;
  char_count: number;
  token_count: number;
}

interface PlannerRustOutput {
  selected: SelectedSentence[];
  input_chars: number;
  output_chars: number;
  actual_ratio: number;
  query_coverage: number;
}

function runPlannerBinary(
  query: string,
  files: FileInput[],
  ratio: number
): Promise<PlannerRustOutput> {
  return new Promise((resolve, reject) => {
    const inputJson = JSON.stringify({ query, files, ratio });
    const child = execFile(
      PLANNER_BINARY,
      [],
      { timeout: 30000, maxBuffer: 10 * 1024 * 1024 },
      (err, stdout, stderr) => {
        if (err) {
          reject(new Error(`bitrag-planner error: ${err.message}\nstderr: ${stderr}`));
          return;
        }
        try {
          resolve(JSON.parse(stdout.trim()) as PlannerRustOutput);
        } catch (e) {
          reject(new Error(`JSON parse error: ${e}\nstdout: ${stdout.slice(0, 500)}`));
        }
      }
    );
    child.stdin?.write(inputJson);
    child.stdin?.end();
  });
}

function formatPlannerMarkdown(
  query: string,
  result: PlannerRustOutput,
): string {
  const inputTokens = Math.ceil(result.input_chars / 3.5);
  const outputTokens = Math.ceil(result.output_chars / 3.5);
  const actualPct = (result.actual_ratio * 100).toFixed(1);

  // グループ: ファイルパス → 選択された文
  const byFile = new Map<string, SelectedSentence[]>();
  for (const s of result.selected) {
    if (!byFile.has(s.file_path)) byFile.set(s.file_path, []);
    byFile.get(s.file_path)!.push(s);
  }

  const relevantFiles = Array.from(byFile.keys()).map(f => `- \`${f}\``).join("\n");

  const contextSections = Array.from(byFile.entries())
    .map(([fp, sentences]) => {
      const snippets = sentences
        .sort((a, b) => a.start_line - b.start_line)
        .map(s => `<!-- L${s.start_line} -->\n${s.sentence}`)
        .join("\n\n");
      return `### ${fp}\n\n${snippets}`;
    })
    .join("\n\n---\n\n");

  return `## What & Why

${query}

## Stats

- 入力: ${result.input_chars.toLocaleString()} 文字 (≈${inputTokens.toLocaleString()} トークン)
- 出力: ${result.output_chars.toLocaleString()} 文字 (≈${outputTokens.toLocaleString()} トークン)
- 実圧縮率: ${actualPct}%

## Relevant files

${relevantFiles || "(なし)"}

## Compressed Context

${contextSections || "(選択された文なし)"}

## Tasks

<!-- ここにタスク一覧を記入してください -->

## Out of scope

<!-- ここにスコープ外の項目を記入してください -->
`;
}

router.post("/planner/compress", async (req, res) => {
  const binaryError = validateBinary();
  if (binaryError) {
    res.status(503).json({ error: binaryError });
    return;
  }

  const { query, files: filePaths, ratio } = req.body as {
    query?: string;
    files?: string[];
    ratio?: number;
  };

  if (!query || typeof query !== "string" || !query.trim()) {
    res.status(400).json({ error: "query is required" });
    return;
  }

  if (!Array.isArray(filePaths) || filePaths.length === 0) {
    res.status(400).json({ error: "files array is required and must not be empty" });
    return;
  }

  const compressionRatio = typeof ratio === "number" ? Math.max(0.01, Math.min(1.0, ratio)) : 0.10;

  const fileInputs: FileInput[] = [];
  const errors: string[] = [];

  for (const rawPath of filePaths) {
    if (typeof rawPath !== "string") {
      errors.push(`Invalid path: ${rawPath}`);
      continue;
    }

    const sanitized = sanitizeFilePath(rawPath);
    if (!sanitized) {
      errors.push(`Path traversal rejected: ${rawPath}`);
      continue;
    }

    if (!fs.existsSync(sanitized)) {
      errors.push(`File not found: ${rawPath}`);
      continue;
    }

    try {
      const content = fs.readFileSync(sanitized, "utf-8");
      fileInputs.push({ path: rawPath, content });
    } catch (e) {
      errors.push(`Cannot read ${rawPath}: ${e}`);
    }
  }

  if (fileInputs.length === 0) {
    res.status(400).json({ error: "No readable files", details: errors });
    return;
  }

  try {
    const result = await runPlannerBinary(query.trim(), fileInputs, compressionRatio);
    const markdown = formatPlannerMarkdown(query.trim(), result);

    res.json({
      query: query.trim(),
      markdown,
      input_chars: result.input_chars,
      output_chars: result.output_chars,
      actual_ratio: result.actual_ratio,
      query_coverage: result.query_coverage,
      input_tokens: Math.ceil(result.input_chars / 3.5),
      output_tokens: Math.ceil(result.output_chars / 3.5),
      selected_count: result.selected.length,
      file_errors: errors.length > 0 ? errors : undefined,
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    res.status(500).json({ error: msg });
  }
});

export default router;
