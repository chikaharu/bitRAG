# E200: SWE-bench × 6 条件コーパスで LLMless 修正提案可能性を調べる

**設計書**: `.local/tasks/task-swe-bench-6conditions.md` (本 README は実装側 Pivot)
**目的**: bitRAG (LLMless, byte-level nibble retrieval) で「修正提案 = 適切な fix 候補ファイルを返す」が可能かを 6 条件で実証。

---

## 1. 6 条件マトリクス

| | クエリ未追加 (-0) | クエリ追加 (-1) |
|---|---|---|
| **A**: buggy のみ | A-0 | A-1 |
| **B**: fixed のみ | B-0 | B-1 |
| **C**: 両方 | C-0 | C-1 |

- query = `q.buggy` (修正したい誤りコード)
- gold = `q.fixed` (正解)
- -0/-1 = corpus に query 関連 (buggy/fixed) を**除外/含める**

研究設問: B-0 が core (他人の正解だけから自分の fix を引けるか)。

---

## 2. データソース

### 第 1 弾 (M1, smoke): rustc UI dataset
- **ソース**: `artifacts/bitrag/experiment-39/{e39_*/, fixed/, fixed_llm/}`
  - `e39_<id>/` = buggy ソース 56 件
  - `fixed/` = LLMless で修正成功 5 件 (E68 で扱った難関セット)
  - `fixed_llm_*/` = LLM で修正した群 (B 候補に使用可能)
- **オラクル**: rustc (`gold_cycle::rustc_run`)
- **規模**: 56 buggy / 51 fixed → ペア化可能 51 件

### 第 2 弾 (M2): SWE-bench Lite (300 件)
- HuggingFace `princeton-nlp/SWE-bench_Lite`
- 取得スクリプト: `scripts/fetch_swe_bench_lite.sh` (M2 で追加)
- 各 instance の `patch` を `git apply` で buggy/fixed 二態を構築

---

## 3. 実装ステータス

| ファイル | 状態 |
|---|---|
| `Cargo.toml` | M1 雛形 ✅ |
| `src/corpus.rs` | M1 雛形 ✅ |
| `src/retrieval.rs` | M1 雛形 ✅ (1024-bit DocBits + ハミング) |
| `src/eval.rs` | M1 雛形 ✅ (Recall@k / MRR / Self-leak rate) |
| `src/main.rs` | M1 雛形 ✅ (dummy fixture で動作確認) |
| `data/rustc_ui/` | M1 で E39 から取り込み |
| `data/swe_bench_lite/` | M2 で取得 |
| `run.sh` | 事前ガード (no f64, ASCII path) |

---

## 4. ビルドと実行

```bash
cd artifacts/bitrag/experiment-200-swe-bench-6conditions
./run.sh                         # 事前ガード + cargo build --release + smoke
./target/release/e200_six_conditions --dataset dummy
```

## 5. 公理 A0 遵守
- 距離: u32 ハミング距離
- スコア集計: u64
- f32/f64 一切禁止
- run.sh で grep ガード
