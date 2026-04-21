# OODA テスト用 タスクコピー

## 現在貼り付けているタスク
- 元タスク: sign2 トークナイザ (Task #114 §L2 系列実装、E167)
- クローン元実験: experiment-166-nibble4-tokenizer

## タスク本文
nibble4_tokenizer (E166) の出力 [u64;16] ブロックを iso モジュールで
Sign2Block (512 値 / 1024 bit) に同型変換し、bytes → Sign2 → bytes →
text の往復で原文に戻ることを規定 3 コーパスで確認する。
さらに各コーパスの符号値分布 [+/0/-/*] を採取し、Spare(11) の出現率
と非ゼロ中の +1 比率 (符号バランス) を評価する。
