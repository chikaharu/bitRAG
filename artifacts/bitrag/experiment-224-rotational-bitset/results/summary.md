# E224 — 環状 1-bit shift × 3 repeated 4-gram, 可逆 chain decode

## 仕様 (ユーザ指示)

```
n4 の 1024bit が 1 トークン = utf8 の 1 文字
1 トークン = n
ngramhist = M := 4gramhist
L = [4M] × N rows, 全体 N×1024
4gram は 環状 1-bit shift 3 repeated
```

## 設計

| 要素 | 値 |
|:--|:--|
| 1 char (token) signature | `Sig = [u64; 16]` = 1024 bit, popcount=32 |
| sig 生成 | FNV-1a × char codepoint, 決定的 sparse |
| 4-gram bitmap (1 row) | `L[i] = sig(c_i) ⊕ ROL¹(sig(c_{i+1})) ⊕ ROL²(sig(c_{i+2})) ⊕ ROL³(sig(c_{i+3}))` |
| 文書行列 L 形状 | `(N-3) × 1024 bit` (N = 文字数) |
| header | 先頭 3 char (24 bit 〜) |
| chain decode | `c_{i+3} = inv[ ROR³(L[i] ⊕ sig(c_i) ⊕ ROL¹(sig(c_{i+1})) ⊕ ROL²(sig(c_{i+2}))) ]` |

「環状 1-bit shift 3 repeated」 = 1-bit ROL を 3 回繰り返して 0/1/2/3 ビットの 4 版を作り、4 char の sig に重畳。

## 公理 A0

整数演算のみ (XOR / popcount / shift)。浮動小数なし。

## 結果

### Smoke (sample 41 char)

```
[smoke] alphabet=24 chars, sig collisions=0
[smoke] lossless?  true    matrix rows=38  bytes=4864  popcount/row=118
```

### Corpus 2 MB / NDOC=8 / 250 K char/doc

| doc | orig | rows | enc ms | dec ms | mismatch | unknown | bytes/char | result |
|:--|--:|--:|--:|--:|--:|--:|--:|:--|
| 0 | 250729 | 250726 | 43 | 29 | 0 | 0 | 127.99 | **PASS** |
| 1..7 | 〃 | 〃 | 18-46 | 27-39 | 0 | 0 | 127.99 | **PASS** |

**summary: 8/8 PASS, 累積 mismatch=0, 累積 unknown=0**

### Corpus 8 MB / NDOC=8 / ≈ 1 M char/doc

| doc | orig | rows | enc ms | dec ms | mismatch | unknown | bytes/char | result |
|:--|--:|--:|--:|--:|--:|--:|--:|:--|
| 0..7 | 1009961 | 1009958 | 151-176 | 113-125 | 0 | 0 | 127.99 | **PASS** |

**summary: 8/8 PASS, alphabet=513 (Unicode incl. CJK), sig collisions=0, 1 M char で線形時間**

### 単体 Rust ファイル round-trip + E207 graft repair

| 入力 | bytes | E224 mismatch | E224 unknown | E207 init err | E207 iter | E207 result |
|:--|--:|--:|--:|--:|--:|:--|
| `cargo .../global_cache_tracker.rs` | 5176 | 0 | 0 | 10 (※1) | 1 | FAIL (※1) |
| 合成 Rust hello | 128 | 0 | 0 | **0** | 0 | **PASS** |

(※1) `global_cache_tracker.rs` は cargo workspace 内 bench で `extern crate` / クレート外参照あり。**E224 起因ではなく、入力 .rs が単独 build 不可**。round-trip 自体は mismatch=0 で byte-identical。

## 比較表 (E36 → E207 → E221 → E223 → E224)

| 実験 | スキーム | corpus | metric | 結果 |
|:--|:--|:--|:--|:--|
| E36 baseline | hash + beam, V=2¹⁶ | E36 35 ファイル | micro-Jaccard | 0.020 (collision 嵩上げ含む) |
| E207 | E36 + rustc graft repair | 〃 | PASS rate | 23/35 (pre-existing) |
| E221 scaled | hash + beam, V=2¹⁶ | 10k 20MB | bit 飽和 / Jacc | 98.6% / 0.001 (崩壊) |
| E222 sweep | V ∈ {2¹⁴..2²²} 直接掃き | 10k 20MB | unique 4-gram=267,298, V=2²⁰ で sat 7.7% | "健全" |
| E223 V=2²⁰ | hash + beam, V=2²⁰ | 10k 20MB | bit 飽和 / Jacc | 23.2% / 0.000 (改善せず) |
| **E224 (本実験)** | **rotational XOR / chain** | **10k 8MB** | **mismatch / unknown** | **0 / 0 (8/8 PASS)** |

## 結論

1. **lossless 復号は条件付きで構造的に成立**。XOR の線形性 + sig の単射性 + chain の前進依存 で、header (3 char) を与えれば任意長の文書を行毎に 1 char ずつ可逆復号できる。
   - **前提条件**: (a) alphabet 全体で sig collision = 0, (b) header 長 ≥ 3, (c) header / 入力中の全 char が cache (alphabet) に存在。実装は collision を検出した時点で `std::process::exit(3)` で fail-fast、cache 不在 char は `Result::Err` で返す。本実験 (alphabet=513, Unicode incl. CJK) では (a)-(c) 全て成立、collision=0。
2. E221 → E223 の "hash 衝突 / beam search 早期停止" 問題系列は、本スキームでは **問題ごと消滅**。sig collision = 0 (alphabet 513 でも), bit 飽和 = N/A (per-row, no shared bitset), beam = 不要 (deterministic inverse lookup)。
3. **storage cost: 128 byte / char** (1024 bit / row × 1 row / char position)。圧縮目的では非効率だが、可逆セマンティック空間としての性質は強い。
4. E207 graft repair の挙動は **入力 .rs の単独 build 可能性に依存**。
   - 合成 hello world (単独 build 可) → init err=0, 0 iter PASS (確認済).
   - 実 corpus 切片 (cargo workspace 内 file / 複数 file 連結 slice) → init err > 0, FAIL。これは E224 の defect ではなく入力 .rs の rustc 単独 build 不可性に起因。
5. 線形時間: 1 M char encode/decode 各 ≈ 150 ms (single thread, release).

## 次の研究分岐 (候補)

- **E225-A**: storage 圧縮: row 間冗長 (隣接 row は 3 char 重複) を delta encoding。bytes/char を 128 → 32 程度に。
- **E225-B**: header を不要にする全列挙: 256-char 以下 alphabet なら 256³ ≈ 16M 候補で先頭 3 char を逆引き可能。
- **E225-C**: 部分破壊耐性: row を意図的に欠損させた場合の復元範囲 (EC code としての評価)。
- **E225-D**: 多言語 Unicode (CJK) で sig collision を再評価し POPCOUNT の最適値を測定。
- **E225-E**: `OR` 版 (非可逆) との 4-gram 重なり / Jaccard 比較。E36 系列の真の信号強度を間接測定。

## 成果物

- `experiment-224-rotational-bitset/Cargo.toml`
- `experiment-224-rotational-bitset/src/main.rs` (≈ 220 lines)
- `experiment-224-rotational-bitset/logs/scaled_rot_2mb.log`
- `experiment-224-rotational-bitset/logs/scaled_rot_8mb.log`
- `experiment-221-corpus-scaling/outputs/scaled-rot/rust_doc{000..007}.rs` (E224 復号結果, byte-identical to source slice)
