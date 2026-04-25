# bitRAG 理論検証台帳 (Evidence Ledger)

> **本書の位置付け**: `THEORY_CORE_v1.md` の各クレーム (claim_id) について、
> どの実験 / OODA サイクル / 単体テスト / 既存ドキュメントが verification を
> 与えているかを 1 行 1 証跡で台帳化する。**理論本体 (= 凍結核 v1) は変えず、
> 新規検証はすべて本書に追記する**。

- 凍結核: `THEORY_CORE_v1.md` (v1 凍結 2026-04-25)
- claim_id 規約: `THEORY_CORE_v1.md` の節と 1:1 対応
- status 凡例:
  - `verified`   — 1 つ以上の実験 / 単体テストで PASS, 反例なし
  - `partial`    — 部分的支持 (条件付き / 一部コーパスでのみ成立 / 弱支持)
  - `falsified`  — 反例があり、当初の主張は破棄。後継主張は備考に記述
  - `definitional` — 代数的に自明 (証明は出典の文中で完結)
  - `external`   — 外部前提に依存 (rustc 仕様, OS 等)

---

## 表 1: 公理 A0–A5 の検証台帳

| claim_id | type | evidence (実験 ID + パス) | 数値 / 観測 | status | 備考 |
|----------|------|---------------------------|-------------|--------|------|
| A0 | axiom | `bitrag-core/src/sign2.rs` 単体テスト + e166–e175 全実験で f32/f64 不使用 | テスト全 PASS, 新規コードの grep で f32/f64 = 0 行 | verified | PG4 監査表 (`THEORY_NAND_COMPLETENESS.md` 階層 4) で既存箇所を個別管理 |
| A0 | axiom | `experiment-174-pseudoinverse` (e174-c01) | `no_f32_f64: verified (grep src = comments only)` | verified | F2 / Z 整数演算のみで Penrose 検証完遂 |
| A0 | axiom | `artifacts/bitrag/scheduler` v0.2.0 race fix (e175-c01) | `usize/u32/c_int` のみ, `libc::flock` 戻り値も `c_int` | verified | smoke 5/5 PASS |
| A1 | axiom | E11–E18, E36 (`type_ledger`), E163b (F2 SVD 階数=3 で葉ノード XOR=0 検出) | gram bit 単射性 | verified | `THEORY_LINEAGE.md` §2 公理別根拠表 |
| A2 | axiom | E18 (norm+mask, Gini=0.820), E19/E20, E103, E163a (σ_1²/Σ ≈ 51.79–79.62%) | IDF² 加重の有意性 | verified | E160 で τ 再調整必要なケースあり (`partial` 候補) |
| A2 | axiom | `THEORY_FORMALIZATION.md` T02 (IDF² 正値・有界性) | `0 < idf_sq[i] ≤ (ln((N+1)/2)+1)²` | definitional | df ≥ 1 を前提 (式上自明) |
| A3 | axiom | E16/E17 (M² wave front), E152 (K=8), E155 (対蹠除外 K=7), E157/E159 (環状木 w スイープ) | shift 畳み込みの OOV 救済効果 | verified | E160 (NSEG=16) で局所低下、E162 (qlen) で XOR と AND の挙動逆転 |
| A4 | axiom | E84 (`ObjectCapsule` 1024-bit), E91, E163d (Rust 階数=8 で 87% 復元) | 1024-bit 圧縮の構成的実例 | verified | 加法性 (T08) は反証済 |
| A4-add | axiom (旧) | `bitrag-core::object_capsule::tests::test_capsule_additivity_proptest` (Task#111) | `mean(d) = 512.482, max(d) = 560, zero_ratio = 0` | falsified | A4 改訂: `E` を非線型ハッシュ圧縮として再定式化 (`THEORY_RUST_CODEGEN.md` L42–L50) |
| A5 | axiom | E48, E55 (51/56 rustc pass), E68/E70/E71 系, E103 (rustc 6/6) | rustc 一価性 (前提付き) | partial | rustc バージョン / edition / ターゲット固定が前提 (`THEORY_FORMALIZATION.md` T10) |

---

## 表 2: 主定理 T1–T4, C-T2 の検証台帳

| claim_id | type | evidence | 数値 / 観測 | status |
|----------|------|----------|-------------|--------|
| T1 | theorem | `THEORY_NAND_COMPLETENESS.md` 階層 2 (M1–M5 集約) | L1〜L11 → M1〜M5 → T1 の依存ツリー閉 | definitional |
| T1 | theorem | `bitrag-core::sign2` 構成的最小実例 (`mul_full_table_excluding_spare` / `neg_is_bit_swap` / `add_saturating_table`) | 全数検証 PASS | verified |
| T1 | theorem | E167 (3 コーパス 58 ファイル, sign2 直列同型) | round-trip 58/58 = 100% | verified |
| T2 | theorem | `THEORY_NAND_COMPLETENESS.md` 階層 3 証明 (A0 + L1 から H0 を導出) | 6 ステップ | definitional |
| C-T2 | corollary | 同 階層 3 (A0 ∧ L1 ⊨ H0 単一ステップ) | 「NOT は不要」直接帰結 | definitional |
| T3 | note | 同 階層 3 (補助注記) | μ 加算 / xcorr 加算が log V で支配 | partial (注記レベル) |
| T4 | theorem | `THEORY_NAND_COMPLETENESS.md` 階層 3 (T1 + C-T2 帰結) | アセンブラの NAND 回路実装可能性 | definitional |

---

## 表 3: 補助補題 L/T/M/C の検証台帳 (抜粋, 既存ドキュメント参照)

| claim_id | type | evidence | status | 備考 |
|----------|------|----------|--------|------|
| L2 | lemma | `bitrag-core::sign2` 4 式 (nand / xor_via_nand / and_via_nand) 単体テスト | verified | T1 の最小可動標本 |
| L4 | lemma | `bitset.rs::shift` (NAND 不要) | verified | 配線置換 |
| L5 | lemma | `idf::IdfPlanes`, `eval::row_sum_stats` の整数加算ツリー | verified | μ の加算 |
| L6 | lemma | `bitrag-core::nibble4_tokenizer` (Task#121) + `iso::fourfold_iso_chain` | verified | E166 で 58/58 round-trip |
| L7.2 | lemma | `MATH_FOUNDATIONS.md` L377 (XOR キャンセル条件改訂版) | verified | popcount(h)=2 の必要十分条件 |
| L11 | lemma | rustc を外部プロセスとして扱う規約 | external | A5 の境界外 |
| T01 | theorem | `idf::Vocab::build` の `terms.iter().enumerate()` | definitional | gram → bit 単射性 |
| T03 | theorem | `bitset::jaccard_idf` の trailing_zeros 走査 | definitional | μ の測度性 |
| T05 | theorem | `bitset.rs::and/or/xor/andnot` + `#[should_panic("nw mismatch")]` | verified | DocBits の代数構造 |
| T06 | theorem | `bitset.rs::shift_left/right` (端 bit 0 充填) | verified | 線型作用素 |
| T07 | theorem | `bitset.rs::xcorr/xcorr_idf` | partial | nw·64 近傍で 1〜2 bit ずれ (E155b 観測) |
| T08 | theorem | `object_capsule.rs::tests::test_capsule_additivity_proptest` (Task#111) | **falsified** | mean(d) ≈ 512, max(d)=560, zero_ratio=0 |
| T09 | theorem | `object_capsule.rs::xnor_l1` + `xnor_l1_identity / symmetry` | verified | ハミング距離公理 |
| T11 | theorem | `bitset.rs::mask_idf` + テスト `mask_idf_threshold` | verified | μ の単調性保存 |
| T12 | theorem | E18, E157 (B-bit 量子化誤差) | partial | 偏った IDF 分布で実効分解能低下 (B=8 で十分の観察) |
| T13 | theorem | (未着手) | partial | rustc 等価との粗さ未測定 (`THEORY_RUST_CODEGEN.md` §8 #10) |
| T14 | theorem | E162-ngram-sweep / qlen-sweep | partial | argmax 保存条件の部分実証 |
| T15 | theorem | `experiment-164-bnf-perm` (e164) | **partial (弱支持)** | P0 ∈ argmax だが unique でない (`THEORY_FORMALIZATION.md` L194–L198) |
| T2.1 | theorem | `MATH_FOUNDATIONS.md` §2.4 内積定理証明 | definitional | AND popcount = 包含測度 |
| T4.1 | theorem | E68 (`MATH_FOUNDATIONS.md` §4.4) | verified | ペナルティ飽和実証 |
| C4.1 | corollary | E68 (Task #48) | verified | H=2 天井 (T4.2' で精緻化) |
| T4.2' | theorem | C4.1 精緻化 (`MATH_FOUNDATIONS.md` L188) | verified | 物理的限界ではないことを示す |
| T6.1 | theorem | `MATH_FOUNDATIONS.md` §6.2 Gram-Schmidt 構成 | definitional | S_gs ⊥ R |
| T6.2 | theorem | `MATH_FOUNDATIONS.md` §6.3 外積構造 | definitional | CS は rank-1 |
| T7.1 | theorem | `MATH_FOUNDATIONS.md` §7.4 Cauchy-Schwarz | definitional | headScore ∈ [-8, 8] |
| T9.1 | theorem | E56 (C11 nibble hash 256 入力) | verified | distinct ≥ 150/256 |
| T9.2 | theorem | E56 (C11 65536 入力 Pearson) | verified | |r| ≤ 0.05 |
| T10.1 | theorem | E55 ensemble29 / E70-XCORR oracle 歩行 | verified | エラー数単調非増加 |
| T10.2 | theorem | E55 ensemble29 (MAX_STEPS=25) | verified | 有限ステップ停止 |
| T10.3 | theorem | E55 ensemble29 AUC 集計 | partial | combined avg AUC = 0.788 |

---

## 表 4: 不変条件 INV-* の検証台帳

| claim_id | type | evidence | 数値 / 観測 | status |
|----------|------|----------|-------------|--------|
| INV-1024 | invariant | `bitrag-core::object_capsule` (`[u64; 16]` 固定) + 全 1024-bit 系実験 | E84/E91/E163d/E167–E174 で 1024 一貫 | verified |
| INV-ISO | invariant | `bitrag-core::iso::fourfold_iso_chain` 単体テスト | 4 同型射の完全可逆 PASS | verified |
| INV-ISO | invariant | E167 (3 コーパス 58 ファイル, sign2 直列同型) | round-trip 58/58 = 100% | verified |
| INV-NIBBLE4 | invariant | `bitrag-core::nibble4_tokenizer` 11 単体テスト + E166 | 58/58 round-trip = 100% | verified |
| INV-SIGN2 | invariant | `bitrag-core::sign2::tests` (`mul_full_table_excluding_spare` 等) | 全表 PASS | verified |
| INV-SIGN2 | invariant | E167 + E168 (位置別ヒストグラム) | byte 127 終端タグ位置を統計だけで自動発見 (>83% Spare/Plus 固定) | verified |
| INV-SIGN2 | invariant | E169 (digram, 3 コーパス) | H(X) ≈ 1.99 bit/値 (理論最大 2.0), I(X;Y) = 0.08–0.11 bit/値 | verified |
| INV-SIGN2 | invariant | E171 (Spare チャネル run-length) | spare_rate 15.51–19.14%, run_length 1: 79–88% | verified |
| INV-SIGN2 | invariant | E172 (Spare = UTF-8 lead 完全分離) | precision = recall = 1.000 (3 コーパス全件) | verified |
| INV-SIGN2 | invariant | E173 (1024bit 3 段 codec) | round-trip 6044/6044 = 100%, 圧縮率合計 8.2% | verified |
| INV-BITADDR | invariant | `bit_addr` 定義 + Task#111 反例 (T08 falsified) | A4 の非線型ハッシュ圧縮再定式化と整合 | verified |
| INV-NO-FLOAT | invariant | e166–e175 新規追加コード grep | 新規モジュールに f32/f64 = 0 | verified |
| INV-SCHEDULER | invariant | `artifacts/bitrag/scheduler/Cargo.toml` v0.2.0 + `tests/smoke.rs` (5/5 PASS) | `smoke_concurrent_qsub_creates_single_workdir` 含む | verified |
| INV-SCHEDULER | invariant | e175-c01 物理掃除 (158M → 154M) | 269 dirs / sock / serial / 1024 logs 削除 | verified |

---

## 表 5: E166–E175 + e175 OODA サイクル個別証跡

| OODA cycle | experiment | results path | 採用 claim_id | status | 主観測 |
|------------|------------|--------------|----------------|--------|--------|
| e165-c01 | experiment-165-ooda-bootstrap | `experiment-165-ooda-bootstrap/results/result.txt` | A6, A7, A8 (公理候補) | partial | A7 = FAIL (反証準備) |
| e166-c01 | experiment-166-nibble4-tokenizer | `experiment-166-nibble4-tokenizer/results/result.txt` | A0, INV-NIBBLE4 | verified | 58/58 round-trip = 100% |
| e167-c01 | experiment-167-sign2-tokenizer | `experiment-167-sign2-tokenizer/results/result.txt` | T1, L2, L6, INV-ISO, INV-SIGN2 | verified | 58/58 round-trip, sign2 分布 (+:32.84% 0:25.69% -:25.73% spare:15.72%) |
| e168-c01 | experiment-168-sign2-position-histogram | `experiment-168-.../results/result.txt` | INV-ISO, INV-SIGN2, T1 | verified | byte 127 終端タグを統計だけで自動発見 |
| e169-c01 | experiment-169-sign2-digram | `experiment-169-sign2-digram/results/result.txt` | A0, INV-SIGN2 | verified | H(X) ≈ 1.99, I(X;Y) = 0.08–0.11, 圧縮可能性 4–5.6% |
| e170-c01 | experiment-170-sign2-block-xor | `experiment-170-sign2-block-xor/results/result.txt` | L6, INV-1024 | partial | popcount 平均 349–391, 反復検出には粒度粗 |
| e171-c01 | experiment-171-sign2-spare-channel | `experiment-171-.../results/result.txt` | INV-SIGN2 (Spare 構造) | verified | Spare run-length 単発 80–88% |
| e172-c01 | experiment-172-spare-utf8-alignment | `experiment-172-.../results/result.txt` | INV-SIGN2 (Spare = UTF-8 lead) | verified | precision = recall = 1.000 (3 コーパス全件) |
| e173-c01 | experiment-173-block1024-codec | `experiment-173-.../results/result.txt` | A0, INV-1024, INV-NIBBLE4 | verified | 6044/6044 round-trip, 圧縮 8.2% (digram 上限 5.6% を +2.6pt 超過) |
| e174-c01 | experiment-174-pseudoinverse | `experiment-174-pseudoinverse/results/{f2_penrose.txt, z_pseudoinverse.txt}` | A0, A4 (派生) | partial | F2 / NDOC=16 で Rust 完全 Penrose (4 条件 = 0)、法律/混合は AAᵀ 特異化 |
| e175-c01 | consolidated-tren-cleanup-execute | (scheduler/Cargo.toml v0.2.0, tests/smoke.rs) | A0, INV-SCHEDULER | verified | smoke 5/5 PASS, 物理掃除 158M → 154M, race fix `libc::flock` |

---

## 表 6: 既存 5 本ドキュメントから採録した falsification / drift

| claim_id | 反証/ドリフトの根拠 | 後継 |
|----------|----------------------|------|
| A4 (旧 = 加法的循環 XOR) | Task #111 `test_capsule_additivity_proptest` で実測棄却 | A4 改訂: 非線型ハッシュ圧縮 (SimHash / Bloom 系) として再定式化 |
| T08 (= A4 旧) | 同上 | T13 / E84 / E91 系の同値判定はハミング距離近傍判定に限定 |
| T15 (標準規則の単調最適性) | E164 で P0 ∈ argmax だが unique でない (弱支持) | τ / α / K の sweep が今後の課題 |
| A6 / A7 / A8 (Task#1 §6 公理候補) | E164 で A7 のみ反証 (English コーパスで 12% = 1/NSEG ベースライン) | A6 / A8 は 4 コーパス再現で公理化候補に残置、A7 は条件付き定理に格下げ (`THEORY_FORMALIZATION.md` L547–L554) |

---

## 追記方針

- 本書の **既存行は書き換えず**、新しい検証は表に行を追加する形で記録する
- `claim_id` が `THEORY_CORE_v1.md` に存在しない場合は **`THEORY_CORE_v2` 起票事由**
  として §4 凍結宣言に従い別ファイルで議論する
- E176 以降の OODA サイクルは表 5 末尾に追記する

---

*v1 凍結対応: 2026-04-25 / OODA: e176-c01 / origin task: #26*
