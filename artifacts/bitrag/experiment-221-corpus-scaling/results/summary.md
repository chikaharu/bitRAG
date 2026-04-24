# E221: Corpus Scaling Round-Trip — 結論

実行: 2026-04-24
コード: `artifacts/bitrag/experiment-221-corpus-scaling/run.sh` (各フェーズ手動同期実行)
依存: E185 (BITRAG_CORPUS_DIR 対応版), E207 (BITRAG_CORPUS_DIR 対応版)

## 設定

|              | baseline                              | scaled                                       |
|---           |---                                    |---                                           |
| n-gram 学習  | E36/github_corpus (35 .rs, 〜数 MB)   | corpus-rust-10k/dataset (20MB cap, 〜2000 .rs) |
| graft pool   | 同上 (35 files)                       | 同上 (2000 files)                            |
| NDOC         | 8                                     | 8                                            |
| V (4-gram)   | 65536                                 | 65536                                        |

## 結果 (decode 段)

|                            | baseline   | scaled    | 比率                |
|---                         |---:        |---:       |---                  |
| chars 取り込み              | 〜数 M     | 19,981,505 | ×〜100              |
| trans3 unique 状態         | 不明       | 76,044    |                     |
| **by_bit non-empty / V**   | 〜30%      | **64,600 / 65,536 = 98.6%** | **飽和**  |
| micro-Jaccard (decode∩orig) | **0.020**  | **0.001** | **×0.05 (悪化)**    |
| 平均 doc 長 (chars)         | 100–200    | 4–100     | 大幅短縮             |
| 平均 rustc syntax err / doc | 2.00       | 2.00      | 不変                 |

## 結果 (E207 graft repair 段)

|                            | baseline | scaled |
|---                         |---:      |---:    |
| PASS rate                  | 8/8      | 8/8    |
| 平均 iter (delete+graft)    | 3.3      | 1.25   |
| 平均最終 err               | 0        | 0      |
| 平均 doc 長 (修復後)        | 同上     | 短い   |

## 結論

**仮説 H1（コーパス拡大で decode 品質が上がる）は反証された**。
**仮説 H0（V=65536 ハッシュが飽和し品質が劣化する）が支持された**。

定量的根拠:

1. `by_bit non-empty / V = 98.6%`: 4-gram bit 位置のほぼ全部に複数の遷移候補がぶら下がる。
   beam search は曖昧化された遷移空間で正しい次文字を選べず、極端に短いデコード列で
   止まる (例: doc 1 = `: B2,` (5 chars), doc 6 = `LL=NULL_P;\n` (11 chars))。

2. micro-Jaccard が **0.020 → 0.001 (×0.05)**: スケール側の decode 出力が
   元コーパスの 4-gram とほぼ無相関。decode は「もっともらしい識別子片」を出すが
   構造を保てない。

3. **rustc err は両条件とも 2.0 で不変**: 構造を持つかではなく、字句的に「
   それっぽいか」が err に効くため。E207 repair はどちらでも 0 に収束するが、
   スケール側は input が短いので「消すだけ」で通ってしまう（≒ 自明解化）。

## 含意

- bitset → text の往復で「内容を保つ err=0」を得るには、4-gram ハッシュの
  容量 V を大きくする (V=2^20=1M 程度) か、ハッシュ→4-gram 多対多を
  明示モデルする必要がある。
- 現状の 2-byte ハッシュ前提のままコーパスを増やしても **品質は劣化する**。
- E207 graft repair は "passing rustc" を達成するが、scaled では
  自明解 (短文化) に近付くので **err=0 だけでは品質指標として不十分**。
  micro-Jaccard / 文長保存率を併用する必要がある。

## 次の実験候補

1. **E222 (V スイープ)**: V ∈ {2^16, 2^18, 2^20, 2^22} を切り替え、
   by_bit 飽和率と micro-Jaccard を測る。V を上げれば品質回復するか?
2. **E223 (collision-aware decode)**: 同一 bit にぶら下がる複数 4-gram を
   遷移確率で重み付けし、beam スコアに反映する。V=65536 のままで救えるか?
3. **E224 (structure-preserving objective)**: rustc err 0 だけでなく
   「char 数 ≥ 元の N%」を制約に加え、自明解を排除した上で repair。
