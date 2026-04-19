# E110: グローバル保存則 (3 段階探索)

corpus: 35 ファイル  IDF gram数: 38189

**純削除**: 7 件 (全ファイル横断)  **純挿入**: 3 件

## レベル 2: クロスファイル二部マッチング (純削除 × 純挿入)

**Jaccard 行列 (行=純削除, 列=純挿入):**

| del\ins | #1(typeid-consistency) | #2(typeid-consistency) | #3(typeid-consistency) |
|---|---|---|---|
| #1(type-ascription.0) | 0.008 | 0.013 | 0.009 |
| #2(type-ascription.1) | 0.091 | 0.081 | 0.069 |
| #3(type-unsatisfiable.1) | 0.011 | 0.013 | 0.013 |
| #4(type-unsatisfiable.2) | 0.046 | 0.046 | 0.041 |
| #5(typeid-consistency.0) | 0.008 | 0.013 | 0.009 |
| #6(typeid-consistency.1) | 0.030 | 0.039 | 0.023 |
| #7(verbose.0) | 0.019 | 0.027 | 0.018 |

**Greedy max マッチング (Jaccard > 0):**

| 削除 | 挿入 | Jaccard | 同一ファイル? |
|---|---|---|---|
| #2(type-ascription.1) | #1(typeid-consistency.3) | 0.091 | × 別ファイル |
| #4(type-unsatisfiable.2) | #2(typeid-consistency.4) | 0.046 | × 別ファイル |
| #6(typeid-consistency.1) | #3(typeid-consistency.5) | 0.023 | ○ 同一 |

## レベル 3: コーパス 35 ファイル echo

**純削除の echo (削除 gram が corpus でどれだけ既知か):**

| # | file | gram数 | known率 | 最良 corpus | maxJ |
|---|------|--------|---------|-------------|------|
| #1 | type-ascription.0 | 33 | 58% | src__lib.rs | 0.011 |
| #2 | type-ascription.1 | 192 | 83% | src__configs__azure.rs | 0.054 |
| #3 | type-unsatisfiable.1 | 47 | 87% | src__configs__azure.rs | 0.023 |
| #4 | type-unsatisfiable.2 | 472 | 76% | src__configs__azure.rs | 0.099 |
| #5 | typeid-consistency.0 | 33 | 58% | src__lib.rs | 0.011 |
| #6 | typeid-consistency.1 | 129 | 53% | src__configs__bun.rs | 0.016 |
| #7 | verbose.0 | 152 | 69% | src__configs__c.rs | 0.035 |

**純挿入の echo (挿入 gram が corpus でどれだけ既知か):**

| # | file | gram数 | known率 | 最良 corpus | maxJ |
|---|------|--------|---------|-------------|------|
| #1 | typeid-consistency.3 | 217 | 87% | src__lib.rs | 0.065 |
| #2 | typeid-consistency.4 | 194 | 82% | src__lib.rs | 0.059 |
| #3 | typeid-consistency.5 | 182 | 87% | src__lib.rs | 0.048 |

## 大域保存則 (gold ↔ buggy の差分が D, I で被覆されるか)

- **D** = ⋃_i ngram(del_i),  **I** = ⋃_i ngram(ins_i)
- 必要: (gold − buggy) ⊆ I  かつ  (buggy − gold) ⊆ D

| ファイル | gold-buggy | 被覆 by I | buggy-gold | 被覆 by D |
|----------|------------|-----------|------------|-----------|
| type-ascription | 99 | 99% | 415 | 95% |
| type-check-defaults | 74 | 91% | 443 | 98% |
| type-unsatisfiable | 4 | 0% | 403 | 96% |
| typeid-consistency | 566 | 97% | 218 | 92% |
| verbose | 26 | 92% | 403 | 96% |

## 結論

レベル 2 (クロスファイル) と レベル 3 (corpus echo) で
純削除/純挿入の gram がどこに対応するかを定量化した。
大域保存則は (gold − buggy) ⊆ I と (buggy − gold) ⊆ D の被覆率で評価。
