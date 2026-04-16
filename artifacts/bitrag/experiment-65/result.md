## !(!!!!!!!!!!!!!///////////////-/
 E65 結果: NOT(補集合) 虚構挿入理論

## 実験設計

「結果をNOTすればいい」の実装:
```
E64 complement:    buggy + (NOT(buggy) ∩ gold_vocab)   → 虚空を gold で埋める
E65a NOT_compl:    buggy ∩ gold_vocab                  → buggy固有バイトを除去
                   = NOT(E64 の補集合演算) の方向
E65b gold_vocab:   gold_vocab                          = E64 ∪ E65a の合成
```

Leave-one-out: 対象ファイルの gold は vocab から除外
->
## 4方式 gap closure 全比較

| ファイル | E63(rustc) | E64(compl) | E65a(NOT) | E65b(vocab) |
|---------|-----------|-----------|---------|------------|
| type-ascription | -0.014 | -0.382 | **-0.000** | -0.382 |
| type-check-defaults | -0.384 | -7.233 | **-0.067** | -7.233 |
| type-unsatisfiable | +0.000 | -0.618 | **-0.001** | -0.618 |
| typeid-consistency | +0.000 | -0.002 | **-0.007** | -0.002 |
| verbose | -0.110 | -4.393 | **+0.000** | -4.393 |

E65a は全件で gap closure ≈ 0（中立、ほぼ誤差範囲）。

## 核心発見

### 発見 1: NOT_complement ≈ 中立（動かない）

E65a target = buggy ∩ gold_vocab は buggy から「2〜6 バイト」だけ除去した fingerprint。
変化量が極小なので、buggy から true_gold への距離がほぼ変わらない。

gap closure ≈ 0 は「正解方向でも逆方向でもない」= 情報がない。

### 発見 2: byte analysis が示す構造的問題

| ファイル | buggy固有バイト数 | その中でtrue_goldにも存在する数 |
|---------|--------------|--------------------------|
| type-ascription | 2 | 1（正しいバイトを誤って削除） |
| type-check-defaults | 5 | 5（全部 true_gold にもある！） |
| type-unsatisfiable | 5 | 4 |
| typeid-consistency | 6 | 6 |
| verbose | 2 | 1 |

**「buggy にあって gold_vocab(他ファイル) にない」バイトの大部分が、
true_gold にも存在する。**

→ leave-one-out gold_vocab が「このファイル固有のバイト」を除外しているため、
   buggy ∩ NOT(gold_vocab) ≈ buggy ∩ NOT(このファイルの gold) = 正解バイトを誤削除

### 発見 3: E65b = E64 (gold_vocab = complement ∪ NOT_complement)

代数的に: gold_vocab = (NOT(buggy) ∩ gold_vocab) ∪ (buggy ∩ gold_vocab) = E64 ∪ E65a。

しかし gap closure では E65b ≈ E64 (NOT_complement の寄与が小さい)。
E64 complement が「gold_vocab の大部分」を占めるため。

## 根本的限界の解明

3実験 (E63/E64/E65) を通じて、語彙ベースの虚構挿入の失敗パターンが整理された:

```
True gold fingerprint を構築できない理由:

  leave-one-out gold_vocab        ── ファイル固有バイトが欠落
  rustc suggestion fingerprint   ── 正解 fix とは別方向を指す
  E64 complement                  ── 誤ったバイトを追加（precision≈0）
  E65a NOT_complement             ── 正しいバイトを誤って削除
```

どの操作も「このファイルの true gold は何か」という情報を持っていない。

### 語彙アプローチの原理的限界

5件の gold ファイルはそれぞれ別のバグを修正したコード。
バイト語彙の重なりは「Rust コード全般の特性」を反映するが、
「個別バグの修正に必要なバイト」を予測する力がない。

## super-hunk 単調率（全件 mono=1.00）

E64 と同様、E65a/E65b どちらも全件 mono=1.00、final_d=0.0。
これは E64 で解明した「強制マージパラドックス」の継続。
（diff が buggy→true_gold から生成されているため自明）

## E63-E65 の三段論法

```
E63: rustc suggestions = 「ローカル oracle」
     → 正解 fix とは別の fix を提示（gap closure < 0）

E64: NOT(buggy) ∩ gold_vocab = 「全体語彙 oracle」
     → 対象ファイルの gold に無関係な語彙（precision ≈ 0）

E65: buggy ∩ gold_vocab = 「NOT 演算」
     → 正しいバイトを誤削除（中立、情報なし）
```

**三角形の不在**: ローカル oracle × 全体語彙 oracle の掛け合わせで
true gold fingerprint が構成できない。

## 次の実験候補

### E66: エラースパン位置 × gold_vocab の交差

rustc エラースパンが指す「変更すべき場所」に、gold_vocab から適切なバイトを挿入する。
= ローカル oracle（位置）× 全体語彙（内容）の組み合わせ。

**予測**: エラースパンの位置情報は有効、語彙は依然ノイズ多いが精度が改善する可能性。

### E66b: 確率的 nibble gram サンプリング

buggy コードの nibble (u4) gram 分布から「ありうる変換」をサンプリングし、
各サンプルをエラーカウント oracle で評価。勾配なしランダム探索。
