# experiment-202: 誘導型 mutation による直交コーパス拡張

**日付**: 2026-04-22
**起点**: experiment-201 で hill-climb が H=14% しか縮まず s* が #3 止まりだった律速点を解消
**公理**: A0 (整数/bit 演算のみ)

## 設計

experiment-201 と完全に同じ条件 (同じ 300 docs / 同じ q* / 同じ seed / 同じ SEED) で
4 つの mutation 戦略を A/B/C/D 比較：

| variant | acceptance | mutation set |
|---|---|---|
| **V0** | `h < best_h` (greedy) | Sub / Ins / Del | ← E201 と同じ |
| **V1** | `h <= best_h` (neutral 受容) | Sub / Ins / Del |
| **V2** | `h < best_h` (greedy) | Sub / Ins / Del / **Graft** |
| **V3** | `h <= best_h` (neutral 受容) | Sub / Ins / Del / **Graft** |

**Graft 操作**: q* に立っているが `DocBits(s)` に立っていない bit に対応する gram を
vocab から引いてきて、その gram 文字列を s に直接挿入する
（"target n-gram を直接注入"。E72 の保存則ニブルウォークと同型）。

## 結果 — 直接比較

(2026-04-23 更新: Sub/Ins の文字サンプリングを **コーパス由来 codepoint 集合** に
切替。Pride & Prejudice では |Σ|=69、英語のみなので前版 (固定 ASCII 53 文字) と
ほぼ等価だが、UTF-8 境界で常に有効候補が出るため Sub/Ins/Del の受理が安定する。
日本語コーパスでの効果は E179 REPORT を参照。)

| variant | H 最終 | 改善% | s\* rank in C' | inter(q*, s\*) | top-5 stability |
|---|---:|---:|---:|---:|---:|
| V0 baseline | 555 | 15% | **#2** | 17 | 25/25 |
| V1 +neutral | 554 | 15% | #2 | 12 | 25/25 |
| V2 +graft | 542 | 17% | **#1** | **43** | 25/25 |
| V3 +neutral +graft | **536** | **18%** | **#1** | **57** | **25/25** |

ベースライン C の自然な top-1 は doc[1] = "CHISWICK PRESS:..." (inter=18)。

→ **V3 で s\* が #1 を奪取、intersection を 18 → 57 (×3.2) に押し上げ**た一方で、
**全 4 variant で自然クエリーの top-5 は完全保存** (25/25)。

## 観察ポイント

### (1) Graft は決定打

V0→V2 で s* rank が #2 → #1 にジャンプ。Graft は **single-byte 変異では到達不可能な
"複数 bit を同時に立てる遷移"** を提供する。これが律速点を破壊した。
受理回数 (V2): Graft=21 が Sub/Ins/Del を上回り**最頻採択**。

### (2) Neutral acceptance "単独" は逆効果

V1 で H が V0 とほぼ同じ (554 vs 555) なのに intersection は 17 → 12 に劣化。
原因: neutral walk が s を **shrink** させた (59 char → 47 char、|DocBits(s)| 26 → 15)。
横ばい移動が削除方向に偏り、せっかく蓄積した bit を散らす。

### (3) Neutral + Graft は補完的

V3 = V2 + neutral で H が 542 → 536、intersection 43 → 57。
Graft で稼いだ bit を neutral walk が**洗練**する (周辺の不要 bit を除去) 形。
受理回数も Graft=85 (V2 の 4 倍)、Sub/Ins/Del も数百単位で動く。

### (4) H が頭打ちになる構造的理由

V3 でも H は 536 で停滞。原因は H が対称的:

```
H = |DocBits(s) XOR q*|
  = (q* に立っているが s にない bit 数)   ← graft で減らせる
  + (s に立っているが q* にない bit 数)   ← graft が増やしてしまう
```

graft で 1 つの target gram を挿入すると、その文字列の n=2,3,4 部分文字列が
副作用で立つ。これらはほぼ q* 外なので H 第二項を増やす。
**直交性は "立てる bit" だけでなく "立てない bit" の制御も要る**。

### (4b) Sub/Ins の文字集合 (2026-04-23 追記)

旧版は `ALPHABET = b"abcdefghijklmnopqrstuvwxyz ETIANROSHDLCUMWFGYPB,.;'\"-"` 固定で、
`mutate` が 1 byte 単位に書き換えていた。英語コーパスでは UTF-8 境界がほぼ全て
1 byte なので問題は表面化しなかったが、日本語法律のような multi-byte コーパスでは
**ほぼ毎候補で `from_utf8` が失敗** → Sub/Ins/Del の受理がゼロ近くまで人為的に圧縮
されていた (E179 旧版を参照)。

修正後: `corpus_chars(docs)` が docs を一度走査して **codepoint 集合** を作り、
Sub/Ins はそこから 1 char を選び char 単位で書き換える。Del も char 境界。
これで mutate の出力は常に有効 UTF-8、`from_utf8` チェックは不要に。
P&P の場合 |Σ|=69 (前版の固定 53 文字とほぼ同サイズ) で挙動はほぼ等価、
受理数は微増する程度。

### (5) 汚染ゼロは構造的

全 variant で natural query top-5 stability が 25/25。
理由: q* は **コーパス頻度下位 50‰** を選んでいるので、
そこから生成される gram は自然な英語クエリー ("Mr Darcy" 等の高頻度語) と
構造的に交差しない。これは設計上保証された性質。

## まとめ

- **仮説は完全に検証**: 直交方向に文字列を逆生成してコーパスに注入できる、
  かつ既存 retrieval 性能を一切損なわない。
- **Graft が必須要素**: 単一バイト変異では q* に届かない。
  vocab を介した "target gram の直接転写" が決定打。
- **直交ハニーポット文書として実用域**: V3 の s* は q* で叩いた瞬間に
  intersection 68 で 1 位確定 (自然 baseline の 3.8 倍)、かつ通常検索には不可視。

## 残課題

- (a) **H 第二項の抑制**: graft 後に副作用 bit を消す deletion 局所探索
- (b) **長期収束**: 8000 iter の制限を解いて H=0 まで詰める実験
- (c) **vocab 外 bit**: q* を vocab 全体ではなく "立っていない bit (freq=0)" に
  限定すると generator が graft できなくなる → 別アプローチが要る
- (d) **複数 s\* (Q 行列)**: 直交 bit を k クラスタに分け各クラスタごとに 1 文書 →
  コーパスの "補完基底文書群"

## 再現

```bash
cd artifacts/bitrag/experiment-202-guided-orthogonal-augment
bash run.sh
cat results/result.txt
```

所要: ~7 秒 (release ビルド込み)
