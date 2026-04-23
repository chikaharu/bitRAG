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

| variant | H 最終 | 改善% | s\* rank in C' | inter(q*, s\*) | top-5 stability |
|---|---:|---:|---:|---:|---:|
| V0 baseline | 560 | 14% | **#3** | 10 | 25/25 |
| V1 +neutral | 558 | 15% | #32 | 5 | 25/25 |
| V2 +graft | 542 | 17% | **#1** | **46** | 25/25 |
| V3 +neutral +graft | **537** | **18%** | **#1** | **68** | **25/25** |

ベースライン C の自然な top-1 は doc[1] = "CHISWICK PRESS:..." (inter=18)。

→ **V3 で s\* が #1 を奪取、intersection を 18 → 68 (×3.8) に押し上げ**た一方で、
**全 4 variant で自然クエリーの top-5 は完全保存** (25/25)。

## 観察ポイント

### (1) Graft は決定打

V0→V2 で s* rank が #3 → #1 にジャンプ。Graft は **single-byte 変異では到達不可能な
"複数 bit を同時に立てる遷移"** を提供する。これが律速点を破壊した。
受理回数 (V2): Graft=21 が Sub/Ins/Del を上回り**最頻採択**。

### (2) Neutral acceptance "単独" は逆効果

V1 で H が V0 とほぼ同じ (558 vs 560) なのに s* rank は #32 に大幅悪化。
原因: neutral walk が s を **shrink** させた (49 byte → 32 byte、|DocBits(s)| 17 → 5)。
横ばい移動が削除方向に偏り、せっかく蓄積した bit を散らす。

### (3) Neutral + Graft は補完的

V3 = V2 + neutral で H が 542 → 537、intersection 46 → 68。
Graft で稼いだ bit を neutral walk が**洗練**する (周辺の不要 bit を除去) 形。
受理回数も Graft=103 (V2 の 5 倍)。

### (4) H が頭打ちになる構造的理由

V3 でも H は 537 で停滞。原因は H が対称的:

```
H = |DocBits(s) XOR q*|
  = (q* に立っているが s にない bit 数)   ← graft で減らせる
  + (s に立っているが q* にない bit 数)   ← graft が増やしてしまう
```

graft で 1 つの target gram を挿入すると、その文字列の n=2,3,4 部分文字列が
副作用で立つ。これらはほぼ q* 外なので H 第二項を増やす。
**直交性は "立てる bit" だけでなく "立てない bit" の制御も要る**。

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
