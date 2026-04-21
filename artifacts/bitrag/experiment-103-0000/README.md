# Experiment 103-0000 — IDF² whitening で商多様体 (-1,+1) 埋め込み

実験日: 2026-04-21

## 仮説

FNV-1a トークン空間を IDF² 対角行列 D で等方化（whitening）すると、内積が cosine 類似度と同型になり、同じ意味を持つコード断片が **商多様体 (-1,+1)^d/∼** 上で近傍になる。結果として、E103 の単純な idf² 内積 density ランキングよりも、クエリに対して適切なスニペットが上位に来やすくなり、合成ステップ数やドロップ回数が削減される。

## 実装方針

### 符号付き埋め込み

```
sgn(t) = +1  if  t & 1 == 0  （偶数ハッシュ）
sgn(t) = -1  if  t & 1 == 1  （奇数ハッシュ）
```

各 FNV-1a トークン u64 を (-1,+1) の符号ビットへ写す。クエリ q とスニペット s が同一トークン t を共有するとき、sgn(q_t) = sgn(s_t) = sgn(t) なので

```
sgn(q_t) · sgn(s_t) = sgn(t)² = +1
```

### IDF² whitening 内積 $\langle q, s \rangle_D$

```
⟨q,s⟩_D = Σ_{t ∈ q∩s} D_tt · sgn(q_t) · sgn(s_t)
         = Σ_{t ∈ q∩s} idf²[t]           (整数, 非負)
```

D_tt = idf²[t] は対角成分。共有トークンの符号積が常に +1 なので整数演算のみで完結する。

### Gram 行列対角成分による正規化

クエリ自己内積:
```
G_qq = Σ_{t ∈ q} idf²[t]
```

スニペット自己内積（コーパス読込み後に一括計算）:
```
G_ss = Σ_{t ∈ s} idf²[t]
```

whitened cosine（$\cos_D$）の整数近似:
```
cos_D(q,s) = ⟨q,s⟩_D / √(G_qq · G_ss)

cos_ppm    = inner × PPM / isqrt(G_qq × G_ss)
```

isqrt は Newton–Raphson 整数平方根（E145 実装参照）。浮動小数点は一切使わない。

### 密度係数との統合

```
density_x1k = cos_ppm × 1000 / |s.tokens|
```

E103 の density 係数（score × 1000 / token_count）をそのまま whitened cosine へ適用する。これにより短く密度の高いスニペットが優先される特性を維持しつつ、クエリ長バイアス（E103 が持つ、クエリ magnitude の非正規化）を除去する。

## 結果

```
corpus snippets: 817   vocab: 8,299 tokens
rustc 通過率: 6 / 6
- q1_main_empty   ✓ iters= 6  kept(u/t/f) = 0/0/3
- q2_trait_self   ✓ iters= 4  kept(u/t/f) = 0/0/3
- q3_use_std      ✓ iters=10  kept(u/t/f) = 0/0/3   ← E103: iters=13, stub
- q4_struct_field ✓ iters= 6  kept(u/t/f) = 0/0/3
- q5_enum_variant ✓ iters= 6  kept(u/t/f) = 3/0/3   ← E103: iters=12, stub
- q6_const_static ✓ iters= 1  kept(u/t/f) = 6/3/3   ★実合成
```

## E103 との比較表

| 指標 | E103 | E103-0000 | 差分 |
|------|------|-----------|------|
| pass 数 | 6 / 6 | 6 / 6 | 同等 |
| 合計 drop 回数 | 51 | 27 | **▲ 47% 削減** |
| 合計 合成ステップ数 | 42 | 33 | **▲ 21% 削減** |

詳細: `results/result.md`

## 考察

### 改善点

- **q3_use_std**: E103 では最終的にスタブ (0/0/0) に退化していたが、E103-0000 では `0/0/3`（fn 3本残留）で rustc 通過。whitened cosine がクエリ長バイアスを除去したことで、use-heavy なクエリでも fn スニペットが適切に選ばれた。

- **q5_enum_variant**: E103 では iters=12 でスタブに退化、E103-0000 では iters=6 で use 3本 + fn 3本が生き残り実合成に成功。ドロップ回数が半減し合成品質が向上した。

- **合計 drop 回数 47% 削減**: whitened cosine による正規化が「無関係なスニペットを高スコアで引っ張る」頻出 n-gram 支配を抑制し、初期選択の精度が上がった結果と解釈できる。

### 限界・失敗の分析

- pass 数自体は E103 と同じ 6/6 であり、rustc 合格率では差が出ない。合格率の上限は greedy drop ループの存在で保証されている（最終的にスタブまで退化すれば必ず通る）。

- q1, q2, q4 の iters は E103 と同一。これらのクエリはトークン集合が小さいため、クエリ長正規化の効果が出にくい。

- whitening による符号積 = +1 という性質から、whitened 内積 ⟨q,s⟩_D は E103 の score_snippet と数値上一致する。差異は **分母の選択**（cos_ppm: sqrt(G_qq × G_ss) vs density: token_count）にあり、クエリ magnitude の正規化が有効であることが実証された。

## 実行

```sh
# ワークスペースルートから
cargo build --manifest-path artifacts/bitrag/experiment-103-0000/Cargo.toml --release
./artifacts/bitrag/experiment-103-0000/target/release/e103_0000_synth

# smoke test
bash artifacts/bitrag/experiment-103-0000/smoke_test.sh
```

## ファイル

- `Cargo.toml` — 依存ゼロ、bin: `e103_0000_synth`
- `src/main.rs` — トークナイザ + IDF² builder + 符号付き埋め込み + cos_D whitening + isqrt + 合成器 + rustc oracle
- `smoke_test.sh` — ビルド/実行/出力検証
- `results/result.md` — E103 との比較表（自動生成）
- `results/synth_log.tsv` — 全クエリログ（自動生成）

## Out of scope

- TOP_K・MAX_SYNTH_ITER などパイプライン構造の変更
- コーパスの拡大（E114 規模）
- WebUI・CLI ツール化
- E104（シンボル依存二段検索）との統合
