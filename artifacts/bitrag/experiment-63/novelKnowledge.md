# E63 新知識

## 「虚構挿入理論」の否定的検証

**既知**: E62 で「buggy→gold の monotone super-hunk path が存在する」を全5件で証明。

**E63 の問い**: gold fingerprint が未知の場合、rustc の suggestions から虚構 gold を
構築して path 探索のガイドに使えるか？

**回答: No（少なくとも rustc suggestion 単体では機能しない）**

| 知見 | 証拠 |
|------|------|
| MachineApplicable suggestion は gap closure 負になりうる | type-check-defaults: -0.384 |
| コメントアウト戦略は常に gap closure 負 | type-ascription: -0.014, verbose: -0.110 |
| 意味論的バグは rustc に不可視 | type-unsatisfiable, typeid-consistency: 0エラー |

## 「コンパイラはローカル oracle」命題

rustc が教えるのは「現在のコードの何が問題か」であり、
「正解はどのような形か」の情報は含まれない。

- suggestion = "このエラーを消す最小変更"（必ずしも正解方向ではない）
- error span = "問題の場所"（その場所の正解は不明）

**この非対称性が LLM-less 探索の根本制約**:
super-hunk path は存在するが、その終端を外部情報なしに特定できない。

## エラーカウント oracle の次の実験価値

E64 候補: gold fingerprint の代わりに rustc エラー数を oracle として super-hunk を選択
→ 「エラー数単調減少 super-hunk path」の存在を検証する
