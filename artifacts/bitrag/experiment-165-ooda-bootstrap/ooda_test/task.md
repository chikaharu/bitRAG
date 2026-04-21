# OODA テスト用 タスクコピー (使い回し雛形)

このファイルはタスクをコピペして使い回すための種ファイル。
新しい OODA 周回を始めるたびに、対応するタスク plan (`.local/tasks/*.md`) または
`.local/tasks/task-NNN.md` の本文を**そのまま**ここに貼り付け、
同階層の `cycle.md` の Observe/Orient/Decide/Act を埋める。

---

## 現在貼り付けているタスク

- 元タスク: Task #113 (新公理候補 A6/A7/A8 を反証する小規模ベンチを設計する) ※ 既にマージ済
- クローン元実験: experiment-164-axiom-cross-corpus
- 流用目的: OODA 1 周目のブートストラップ。「マージ済タスクをもう一度回せるか」の動作確認。

---

## タスク本文 (コピペ領域 — 上書き可)

### What & Why
新コーパス 1 件 (≤1 MB) を別ドメインで追加し、A6/A7/A8 の計算を再走させて
公理候補を **支持 / 反証** する。

### Done looks like
- 新コーパス 1 ファイル (`corpora/*.txt`)
- A6/A7/A8 の verdict (PASS/FAIL) を JSON で出力
- 既存 3 コーパスとの 4-corpus 比較表を出力
- f32/f64 を一切使わない (run.sh が grep で弾く)

### 既知の前回結果 (Observe 用)
- A6 PASS (英文学 88.97%)
- A7 FAIL (英文学 12% = 1/NSEG ベースライン → 反証)
- A8 PASS (G_doc 99.10%, G_idf 91.32%)

### 次回 Decide で動かす因子 (DOE の種)
- 因子 1: コーパスドメイン (rust / law / mixture / english_lit / 新規 ?)
- 因子 2: NSEG (4 / 8 / 16)
- 因子 3: 圧縮幅 d (256 / 512 / 1024)
- 候補配列: L4 直交 (3 因子 2-3 水準)
