# E223: V=2^20 拡張 bitset デコーダ — 結論

実行: 2026-04-24
コード: `artifacts/bitrag/experiment-223-v20-bitset-decoder/`
構成: E185 派生、`WORDS=1024 → 16384` (V=2^16=65,536 → V=2^20=1,048,576)。
ハッシュ: FNV-1a + (h ^ h>>32) & V_MASK。E222 の bits=20 設定と完全一致。
A0: 整数のみ。

## 4 セル比較表 (E221 と直比較)

| 条件                        | corpus   | V        | by_bit non-empty | trans3 states | micro-Jaccard | avg doc len |
|---                          |---       |---:      |---:              |---:           |---:           |---          |
| E221 baseline (V=2^16)      | E36 35f  | 65,536   | (small)          | (small)       | **0.020**     | 100–200     |
| E223 baseline (V=2^20)      | E36 35f  |1,048,576 | 24,119           | 11,155        | **0.016**     | 60–200      |
| E221 scaled (V=2^16)        | 10k 20MB | 65,536   | 64,600 (98.6%)   | 76,044        | **0.001**     | 4–100       |
| **E223 scaled (V=2^20)**    | 10k 20MB |1,048,576 | 242,939 (23.2%)  | 76,044        | **0.000**     | 4–25        |

## 観察

### 1. E222 の予測 (V↑ で衝突解消) は **正しい**

- by_bit non-empty / V: 98.6% → **23.2%** (飽和解消, E222 通り)
- avg 4-gram/bit: 3.09 → **0.82** (実質衝突なし, E222 通り)

### 2. しかし decode 品質は **改善しない / むしろ悪化**

- scaled: 0.001 → **0.000** (悪化)
- baseline: 0.020 → **0.016** (微減)

### 3. doc 長が更に短縮 (scaled で 4–100 → 4–25)

V=2^16 では多くの doc が beam 拡張を続けて 50–100 char 出力していたのが、
V=2^20 では多くの doc が seed (4 char) ＋ ごくわずかな拡張 で停止。

## 根本原因の発見

### 仮説 (E222 の前提): V↑ → 4-gram bit 1対1 → 復元の曖昧さ消失 → 品質↑

これは**ハーフ正解**だった。曖昧さは消える (1.) が、品質は上がらない (2., 3.) 。

### 反証から導かれる新仮説: **E221 の "Jaccard 0.020" は 4-gram 衝突由来の擬似ヒットで嵩上げされていた**

- V=2^16 では 1 bit に平均 3 個の 4-gram がぶら下がる
- ある 4-gram を decode 出力に含めれば、それと衝突する別の 2 個の 4-gram も
  bit 単位で「ヒット」と数えられる
- micro-Jaccard が **bit-level** で計算されているため、衝突が分子 inter を膨らませる
- V=2^20 では 1 bit ≈ 1 4-gram なので、ヒットは「真に同じ 4-gram」のみカウント
- 結果: V=2^20 の Jaccard は **正直な値**、V=2^16 の Jaccard は **collision 嵩上げ込み**

つまり E221 の「baseline Jaccard 0.020」は 0.020 中の 70% 以上が collision 由来の
ノイズで、真の信号は ~0.005–0.010 程度だった可能性が高い。

### 真のボトルネック: **beam search の return policy**

E223 の出力 doc 長 4–25 character の原因:

```rust
let mut best = frontier.iter().max_by_key(|b| b.score).cloned().unwrap();
for _step in 4..l_max {
    // ... extend frontier ...
    if let Some(b) = frontier.iter().max_by_key(|b| b.score) {
        if b.score > best.score { best = b.clone(); }  // 単調減少なら更新されない
    }
}
return best;  // = 最初のシード (4 char)
```

- HIT_W=10, MISS_W=1。bit 飽和率 7.7% (E222 V=2^20 per-doc) なので、
  ランダム拡張は確率的に大半が miss → 累積スコアは単調減少
- `best` は最初のシードから更新されず、4 char で返る
- V=2^16 では bit 飽和 71.6% で常に何かしら hit → 拡張が継続できた
  (が、その hit の 70% は collision 偽陽性)

## 結論

1. E221 で観測した「コーパス拡大 → Jaccard 崩壊」は **2 つの異なる効果の合成**:
   (a) collision 嵩上げの消失 (これは V↑ で解消, E223 確認)
   (b) beam search の miss 過多による早期停止 (これは V↑ では解消しない)

2. **V のスケールアップ単独では bitset→text 復元品質は本質的に向上しない**。
   V=2^20 は decode の honest な性能下限を露わにする。

3. **次に必要なのは beam search の根本改修**:
   - return policy: max_score → max_length (beam が止まらない限り伸ばす)
   - 又は: scoring を popcount(seen ∩ b) / popcount(b) に変える (coverage 駆動)
   - 又は: seed を「count desc」ではなく「rare bits をカバーするもの」に変える

4. **bit-level Jaccard はメトリクスとして不適切**。V=2^16 で水増しされ、
   V=2^20 で過小評価される。代わりに **char-level edit distance** や
   **unique 4-gram set Jaccard (no-hash)** を使うべき。

## 副次計測

- E207 repair on scaled-v20: 8/8 PASS、平均 1 iter — ただし入力が 4–25 char なので
  「ほぼ消すだけ」で通る trivial 解 (E221 で警告した self-trivialization そのもの)。
- Patchwork OR (doc0∪doc1): card_pop=200 → len=21, score=28, Jacc=0.0%。
  V=2^20 でもパッチワークの再構成は機能していない (結合 OR の bit 集合が
  decode に効くシード信号にならない)。

## 次の実験候補

- **E224**: beam の return policy を `max_length` に変え、V=2^20 で再測定。
  doc 長が L_MAX=200 まで伸び、char-level metric で比較する。
- **E225**: scoring を coverage 駆動 (Jaccard 直接最大化) に変え、greedy search で
  E223 と比較。
- **E226**: V=2^20 のままだが、seed selection を「rare bits 優先」に変えて
  coverage 駆動デコードを試す。
