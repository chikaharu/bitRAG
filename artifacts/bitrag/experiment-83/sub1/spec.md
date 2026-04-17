# E83 sub1 — n4 トークン → UTF-8 デコーダ仕様

## 0. 目的

UTF-8 は可変長 `u`(unsigned) 符号化である。1 バイトのリード位置を見て
そのコードポイントが何バイトに渡るかを決める必要がある。
本仕様は **4-bit ニブル列 (n4 トークン)** を入力とし、
`XNOR / shift / popcount / cyclic-modular` のみで先頭/継続/長さ判定を行う。

外部 API、`std::str::from_utf8` などの言語ランタイム判定は使わない。

---

## 1. 入力モデル

- **n4 トークン**: 4 ビット符号無し整数 `n ∈ {0,1,...,15}`。
- バイト列 `B` は隣接ペア `(h, l)` から `byte = (h << 4) | l` で復元される。
  ここで `h` は high nibble (MSB 側 4-bit)、`l` は low nibble (LSB 側 4-bit)。
- 入力ストリームのトークン数は偶数とする (奇数は末尾に `0` を補う)。

---

## 2. 基本演算 (4-bit 純ビット演算)

すべて `u8` の下位 4 ビットだけを使う。

### 2.1 `clz4(x)` — MBS から LBS 方向への連続 0 数

定義: `x` を 4-bit 値とみなしたとき、最上位ビット (MSB) から始めて
`0` が何ビット連続するか。例えば `x = 0b0010` なら `clz4(x) = 2`。
`x = 0` なら `clz4(0) = 4`。

実装 (XNOR/shift/popcount のみ):
```text
m = x | (x >> 1) | (x >> 2) | (x >> 3)        // 右側にスメア
clz4(x) = 4 - popcount(m & 0xF)
```

### 2.2 `ctz4(x)` — LBS から MBS 方向への連続 0 数

定義: `x` を 4-bit 値とみなしたとき、最下位ビット (LSB) から始めて
`0` が何ビット連続するか。`x = 0b0100` なら `ctz4(x) = 2`、`x = 0` なら `4`。

実装:
```text
m = x | (x << 1) | (x << 2) | (x << 3)        // 左側にスメア
ctz4(x) = 4 - popcount(m & 0xF)
```

### 2.3 反転は XNOR で

`inv4(x) = (x XOR 0xF) & 0xF = XNOR(x, 0)` (XNOR は NOT(XOR) = XOR(0xF))。

---

## 3. UTF-8 リード分類 (定理)

UTF-8 のリードバイト分類は high nibble `h` のみで決まる。

| h (binary)  | 連続する 1 (MSB 側) | 意味             | clz4(inv4(h)) |
| ----------- | ------------------- | ---------------- | ------------- |
| `0xxx`      | 0                   | 1 バイト ASCII   | 0             |
| `10xx`      | 1                   | 継続バイト       | 1             |
| `110x`      | 2                   | 2 バイトリード   | 2             |
| `1110`      | 3                   | 3 バイトリード   | 3             |
| `1111`      | 4                   | 4 バイトリード   | 4             |

**判定式**:
```text
class(h) = clz4( inv4(h) )
```

各クラスに対する追加読み込みバイト数:
```text
follow(c) = | 0  if c ∈ {0,1}
            | 1  if c == 2
            | 2  if c == 3
            | 3  if c == 4
```

これは表引きでも `popcount` 合成でも実現できる。本実装では 5 要素の
コンパイル時定数表 `[0,0,1,2,3]` を用いる (テーブル参照のみで分岐なし)。

---

## 4. 4-byte リードの `l` 判定 (副条件)

UTF-8 4-byte シーケンスの先頭バイトは `11110xxx` であり、
high nibble は `1111`、low nibble の MSB は `0` (= `l < 8`)。

low nibble の最上位 1 ビットが 0 であることは
```text
ctz4( inv4(l) ) ≥ 1   ⇔   inv4(l) の LSB が 0   ⇔   l の LSB が 1
```
ではなく、MSB が 0 という条件である。これは

```text
clz4( inv4(l) ) ≥ 1   ⇔   inv4(l) の MSB が 0   ⇔   l の MSB が 1
```
の逆、つまり

```text
clz4( l ) ≥ 1   ⇔   l の MSB が 0   ⇔   l < 8
```

であり、ここで初めて **`l` 側の MBS→LBS 方向 clz4** が必要になる。
これにより `class==4` のときの妥当性検査が `clz4(l) ≥ 1` で行える。

---

## 5. 継続バイトの判定

継続バイト `10xxxxxx` は high nibble `h ∈ {8,9,A,B}`、つまり

```text
class(h) == 1
```

これも 4-bit 上だけで完結。

---

## 6. デコーダ擬似コード (本実装と一致)

```text
follow_table = [0, 0, 1, 2, 3]

decode(stream of n4 tokens):
    bytes = pair_nibbles(stream)
    i = 0
    while i < len(bytes):
        h = bytes[i] >> 4
        l = bytes[i] & 0xF
        c = clz4(inv4(h))
        if c == 1:                              # 単独継続 = エラー
            emit_replacement(); i += 1; continue
        if c == 4 and clz4(l) < 1:              # 0xF8..0xFF はエラー
            emit_replacement(); i += 1; continue
        n_follow = follow_table[c]
        if i + n_follow >= len(bytes):
            emit_replacement(); i = len(bytes); break
        for k in 1..=n_follow:
            ck = clz4(inv4(bytes[i+k] >> 4))
            if ck != 1:                         # 継続でない = エラー
                emit_replacement(); break
        emit_codepoint_from(bytes[i..i+1+n_follow])
        i += 1 + n_follow
```

---

## 7. 不変条件 (proof sketch)

- **L1**: `clz4(inv4(h))` は 4-bit 領域で常に `{0,1,2,3,4}` を返す (実装の
  `4 - popcount(...)` がこれを保証する)。
- **L2**: 表 follow_table は L1 の値域でのみ参照される (5 要素で十分)。
- **L3**: 任意の妥当な UTF-8 リードバイトは `class(h) ∈ {0,2,3,4}` を満たし、
  逆に `class(h) ∈ {0,2,3,4}` であれば 1+follow バイトのウィンドウで
  コードポイント整合性検査だけが残る。
- **L4**: 4-bit 演算なので `clz4`, `ctz4`, `inv4` はすべて
  `XNOR (= XOR + 反転)` `shift` `popcount` `定数 mask` のみで構成される
  → bitRAG の禁止演算を一切含まない。

---

## 8. 検証プロトコル

実装 `decode_n4_to_codepoints` と `std::str::from_utf8`(参照実装) を
データセット内の全 `.rs` ファイル (= UTF-8 確実) について比較し、
一致率 (= デコードできたコードポイント列が完全一致した割合) を `results/sub1_verify.tsv`
に出力する。差分が 1 でも出れば本仕様の実装は不正。
