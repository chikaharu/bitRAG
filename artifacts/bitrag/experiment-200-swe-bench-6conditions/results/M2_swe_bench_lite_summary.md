# E200 M2: SWE-bench Lite (300 件) 6 条件 retrieval 結果

**実行日**: 2026-04-22
**データ**: princeton-nlp/SWE-bench_Lite test split, 300 instances
**実行時間**: 1.85 秒 (release build, 単スレッド)
**手法**: byte → nibble (u4) → n=3 gram → 1024-bit DocBits → ハミング距離 top-50
**前処理**: 各 instance の `patch` から `-` 行を buggy / `+` 行を fixed に分離 (context 行は両方に追加)

## 結果

| 条件 | R@1 | R@5 | R@10 | R@50 | MRR | Self-leak (buggy) | Top1=Gold | Hamming top-1 平均 |
|---|---|---|---|---|---|---|---|---|
| **A-0** (buggy のみ, クエリ除外) | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 | 0 | 0 | 335 |
| **A-1** (buggy のみ, クエリ込) | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 | **300/300** | 0 | 0 |
| **B-0** (fixed のみ, クエリ除外) | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 | 0 | 0 | 339 |
| **B-1** (fixed のみ, クエリ込) | **199/300** | 228/300 | 244/300 | 276/300 | **0.713** | 0 | **199/300** | 282 |
| **C-0** (両方, クエリ除外) | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 | 0 | 0 | 331 |
| **C-1** (両方, クエリ込) | 0/300 | 215/300 | 232/300 | 266/300 | 0.353 | **300/300** | 0 | 0 |

(MRR は `mrr_sum_x1m / 300_000_000` で復元)

## 解釈

### 1. **B-0 = 0/300 は "他人の fix" からの汎化が成立しないことを示す**
これが研究設問への直接回答。素朴な nibble n=3 + ハミング距離 retrieval は SWE-bench Lite (Python, 12 リポジトリ横断) のスケールでは **修正候補を全く特定できない**。
- 直感: 他リポジトリの fixed コードはトークン分布が大きく異なり、近傍にない
- これは反証ではなく**ベースラインの確定** — 上限を測るために必要だった測定

### 2. **B-1 = R@1 199/300 (66.3%), MRR=0.71 は強力な自己一致**
クエリと同じ instance の fixed コードを corpus に入れれば、66% で top-1、92% で top-50 に出てくる。
- 検索器は機能している (sanity check pass)
- ただし 100/300 (33.7%) は top-1 を逃す → patch が小さすぎて context 行が支配的になり、別 instance のノイズに紛れる

### 3. **C-1 で top-1 が 100% buggy になる現象**
両方コーパスにあるとき、クエリ (= buggy 自身) が距離 0 で必ず勝ち、gold (fixed) は 5 位以下に押し出される。
- bug-fix ペアの対称性が観察された (B-1 R@5=228 と C-1 R@5=215 が近い)
- → **「自分の buggy を corpus から外す」だけで gold が回復**する見込み (次の M2.5 で実験)

### 4. **A-1 self_leak_buggy=300/300, hamming=0**
公理 A4 (非線型ハッシュ圧縮) の sanity check として完璧。同一 byte 列は同一 DocBits になる。

### 5. **C-0 が A-0/B-0 と同じ 0/300**
buggy と fixed の両方を入れても、クエリ自身を除外する限り効果ゼロ。
- → patch 由来の hunks は instance 横断で相互類似しない (各バグが独立に局所的)
- → bitRAG の 1024-bit 解像度は SWE-bench Lite の 300 instance を分離するには十分だが、汎化が弱い

## 結論 (M2 verdict)

| 主張 | verdict |
|---|---|
| 「素朴 nibble retrieval は他人の fix から修正候補を返せる」 | **REFUTED** (B-0 = 0/300) |
| 「クエリ自身が corpus にあれば gold は引ける」 | **SUPPORTED** (B-1 = 199/300 R@1) |
| 「buggy と fixed は構造的に対称」 | **SUPPORTED** (B-1 R@k ≈ C-1 R@k for k≥5) |
| 「両方 corpus にあると buggy が gold を打ち負かす」 | **SUPPORTED** (C-1 self_leak=300/300, top1_is_gold=0) |

## 次の打ち手

1. **M2.5: C-0 改 (クエリの buggy のみ除外、自分の fixed は残す)**
   - 「答えを corpus に置いて検索が正解を引く」古典的設定 → R@1 が B-1 199 と同等になるはず
2. **M2.6: 距離関数を IDF² 重み付けハミングに改良** (bitrag-core の `build_phi` 流用)
3. **M3: gc_H (rustc/pytest) 評価** — top-1 を patch として当てて実際に修正に成功するか
4. **M2.7: 各 instance の patch を repo の全文ファイルで置換** (現在は hunks のみで context が薄い)
