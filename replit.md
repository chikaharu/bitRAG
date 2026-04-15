# Workspace

## Overview

pnpm workspace monorepo using TypeScript. Each package manages its own dependencies.

## Stack

- **Monorepo tool**: pnpm workspaces
- **Node.js version**: 24
- **Package manager**: pnpm
- **TypeScript version**: 5.9
- **API framework**: Express 5
- **Database**: PostgreSQL + Drizzle ORM
- **Validation**: Zod (`zod/v4`), `drizzle-zod`
- **API codegen**: Orval (from OpenAPI spec)
- **Build**: esbuild (CJS bundle)

## Key Commands

- `pnpm run typecheck` — full typecheck across all packages
- `pnpm run build` — typecheck + build all packages
- `pnpm --filter @workspace/api-spec run codegen` — regenerate API hooks and Zod schemas from OpenAPI spec
- `pnpm --filter @workspace/db run push` — push DB schema changes (dev only)
- `pnpm --filter @workspace/api-server run dev` — run API server locally

See the `pnpm-workspace` skill for workspace structure, TypeScript setup, and package details.

## Artifacts

### bitRAG (`artifacts/bitrag`)
- **Type**: React + Vite (frontend-only, no backend needed)
- **Preview path**: `/`
- **Port**: 19795
- **Purpose**: Interactive educational app demonstrating bitRAG-style text generation using only set/bit operations (OR, XOR, AND, SUB). No neural networks.
- **Key files**:
  - `src/lib/corpus.ts` — **210 real Akutagawa Ryunosuke literary fragments** (from Aozora Bunko, 200 extracted + 10 supplemental), 41 semantic tags, set operations, IDF scoring
  - `src/lib/bitVector.ts` — bit vector encoding/decoding utilities
  - `src/pages/BitRagPage.tsx` — main interactive page
  - `src/components/BitVectorDisplay.tsx` — visual bit grid + tag chips
  - `src/components/OpSelector.tsx` — OR/XOR/AND/SUB operation selector
  - `src/components/FictionToggle.tsx` — 虚構 (fiction/noise) layer toggles
  - `src/components/ScorePanel.tsx` — IDF-weighted top-k scoring display
  - `src/components/GeneratedOutput.tsx` — generated text output
  - `src/components/ExplainerPanel.tsx` — educational explainer accordion
  - `src/components/PipelineVisualizer.tsx` — 虚構×データ×データ×虚構 pipeline diagram
