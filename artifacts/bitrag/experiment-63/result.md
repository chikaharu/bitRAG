# E63 結果: 虚構挿入理論の検証

## 実験設計
rustc `--error-format=json` から取得できる情報（suggestions + error spans）を使って
「虚構 gold fingerprint」を構築し、真の gold fingerprint との距離を計測する。

**虚構挿入戦略:**
- Strategy A: `MachineApplicable` な `suggested_replacement` を適用
- Strategy B (fallback): エラースパン行をコメントアウト

## 結果サマリー

| ファイル               | 戦略            | buggy距離 | fiction距離 | gap closure | パス単調率 |
|----------------------|----------------|---------|-----------|------------|---------|
| type-ascription      | comment-out×1行 | 69.1    | 70.1      | **-0.014** | 0.00    |
| type-check-defaults  | suggestion×1    | 15.0    | 20.7      | **-0.384** | 0.00    |
| type-unsatisfiable   | 変化なし         | 72.0    | 72.0      | 0.000      | 1.00    |
| typeid-consistency   | 変化なし         | 204.6   | 204.6     | 0.000      | 1.00    |
| verbose              | comment-out×1行  | 26.3    | 29.2      | **-0.110** | 0.00    |

- gap closure > 0: 虚構 gold が真の gold 方向に近づいている
- gap closure < 0: 虚構 gold が真の gold から遠ざかっている

## 核心発見

### 発見 1: rustc suggestion は「正解方向」を指さない

`type-check-defaults` の suggestion `" where T: std::marker::Copy"` は MachineApplicable
（コンパイラが自信を持って勧める変更）だったが、**gap closure = -0.384**（逆方向）。

真の gold は `String → i32`、`Vec<i32>` への型変更、`Copy` 制約の削除と再構成が必要だった。
rustc は「コンパイルが通る最小変更」を提示するが、それは「正解の fix」ではない。

### 発見 2: 多くのバグは rustc に「見えない」

`type-unsatisfiable` と `typeid-consistency` は 0 エラー（buggy コードがコンパイル可能）。
これらのバグは意味論的エラーであり、型チェッカーを通過する。
→ rustc を唯一のオラクルとする LLM-less 探索は **5件中 2件で探索起点すら得られない**。

### 発見 3: コメントアウト戦略も逆効果

type-ascription（`#![feature]` 行をコメントアウト）と verbose（型不一致の行をコメントアウト）
のどちらも gap closure < 0。削除は追加より情報量が下がり、fingerprint が遠ざかる。

## 虚構挿入理論の再解釈

当初の仮説: 「rustc suggestions = 虚構 gold → super-hunk 探索のガイドに使える」

実験結果: **仮説は否定された**

- rustc suggestions は「コンパイル可能にする変更」であり「正解 fix」ではない
- 意味論的バグには suggestions が存在しない
- comment-out fallback も fingerprint を誤った方向に動かす

### 真の制約の明確化

E62 で証明した「monotone super-hunk path が存在する」事実は維持される。
しかし、その path を発見するには **gold fingerprint の真値が必要**。

gold fingerprint を外部情報なしに構築する方法として:

1. **テストスイート oracle** → テストが全通過した状態の fingerprint を goal とする
2. **エラーゼロ oracle** → rustc エラー数を最小化する方向の fingerprint
3. **LLM oracle** → 言語モデルによる fix 提案（LLM-less 制約の外）

### エラーゼロ oracle の可能性

type-check-defaults では buggy コードが 8 エラー → suggestion 適用で何エラーになるか？
（これを最小化する方向なら、fingerprintの方向と関係なく有用）

## 理論的示唆

1. **LLM-less 限界の根源は「goal signal の不在」**: super-hunk path は存在するが、
   コンパイラのみでは path の「終端（gold）」を指定できない
2. **コンパイラはローカル oracle**: エラーを指摘するが、正解の形を教えない
3. **E63 が証明したこと**: 「rustc suggestion = 虚構 gold」仮説の完全な否定
   → 次の実験では別種の goal signal が必要

## 次の実験候補 (E64)

**エラーカウント oracle による探索**: gold fingerprint を使わず、各 super-hunk 適用後に
rustc を実行し、エラー数を最小化する探索を実施。

- エラー数が単調減少するか？
- エラー数 0 が達成できるか？（type-check-defaults のように複数エラーがあるファイル）
- E62 の mono=1.00 に相当する結果が得られるか？

**仮説**: エラーカウント oracle（コンパイルして確認）を使えば、
gold fingerprint なしでも buggy→compilable 変換は可能。
ただし compilable ≠ gold（type-unsatisfiable がその典型例）。
