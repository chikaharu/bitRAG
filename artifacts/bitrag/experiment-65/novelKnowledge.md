# E65 新知識

## NOT(complement) = 中立（情報なし）

E64 の補集合 `NOT(buggy) ∩ gold_vocab` の NOT は
`buggy ∩ gold_vocab` = "buggy から gold_vocab にないバイトを除去"。

実測: gap closure ≈ 0 全件。「動かない」= 情報なし。

**理由**: leave-one-out gold_vocab は「このファイル固有のバイト」を含まず、
「buggy にあって gold_vocab にない」バイトの大部分が
true_gold にも存在する（正しいバイトを誤削除する）。

## 代数的恒等式: E64 ∪ E65a = gold_vocab

```
E64 = NOT(buggy) ∩ gold_vocab   (足す)
E65 = buggy ∩ gold_vocab        (引く方向)
E64 ∪ E65a = gold_vocab         (全 gold_vocab)
```

→ E65b で確認: gap closure が E64 と同値。E65a の寄与は微小。

## 「三角形の不在」命題

ローカル oracle (rustc 位置) と全体語彙 oracle (gold_vocab 内容) の組み合わせでも
true gold fingerprint を構成できない。

次の実験で必要なもの:
- ファイル固有の「何を変えるべきか」を知る手段
- = rustc エラースパン（位置）+ 確率的サンプリング（内容）

## super-hunk の自明性問題は継続

diff(buggy, true_gold) を使う限り、mono=1.00 は自明。
真に意味ある実験には diff(buggy, fictional_gold) が必要。
