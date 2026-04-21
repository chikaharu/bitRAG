# experiment-167-sign2-tokenizer

Task #114 §L2 系列。`nibble4_tokenizer` の 1024bit ブロックを `iso` で
Sign2Block (512 値) に同型変換し、4 重同型の最も外側 (text ↔ Sign2) で
round-trip 一致率と符号分布 [+/0/-/*] を測る。

## 走らせ方
```
bash run.sh
```
