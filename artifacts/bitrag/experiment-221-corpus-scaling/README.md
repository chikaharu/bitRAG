# E221: Corpus Scaling Round-Trip

## 目的

E185 beam-search decoder と E207 graft repair の品質が、コーパスを 35 ファイル
(experiment-36/github_corpus) → 19991 ファイル (corpus-rust-10k) に拡大した
ときどう変化するかを測る。

## 仮説

H1 (期待): 大コーパスは n-gram 遷移分布をなめらかにし、beam decode の
  - rustc syntax err 平均値 を下げる
  - jaccard(decoded, original) を上げる
  - E207 graft repair の所要 iter を下げる

H0 (反証可能性): V=65536 ハッシュの 4-gram 衝突が増え、遷移ノイズで H1 が成立しない、
  あるいは無変化となる。

## 構成

- `run.sh`: 二条件 (baseline=E36 / scaled=10k) で E185 → E207 を順に走らせ、
  outputs/ にデコード+修復後ファイル、results/ に集計を出す。
- E185 / E207 への env var インタフェース:
  - `BITRAG_CORPUS_DIR=<dir>`     再帰スキャンするコーパスディレクトリ
  - `BITRAG_CORPUS_MAX_BYTES=N`   E185 が読み込むコーパス文字バイト上限 (E185 のみ)
  - `BITRAG_POOL_MAX_FILES=N`     E207 graft pool のファイル上限 (E207 のみ)
  - `BITRAG_DECODE_OUT_DIR=<dir>` E185 が doc ごとにデコード結果を保存

## 実行

```sh
bash artifacts/bitrag/experiment-221-corpus-scaling/run.sh
```

結果は `results/summary.txt` と `outputs/{baseline,scaled}_repaired/` に出る。
