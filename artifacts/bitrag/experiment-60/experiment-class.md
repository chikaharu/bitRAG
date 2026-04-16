# E60: 中間状態遷移のための語彙探索

## 実験クラス
- **ID**: E60
- **前提**: E59 (u4/u8/u16 軌跡分析 → 全5件で単調率<1.0)
- **問い**: 局所最適を脱出して正解に到達するために、どのような「語彙」が必要か？

## 背景

E59の結果より、gold fix 経路上の全ファイルで距離が一時的に増加するステップ（非単調遷移点）が存在する。  
この非単調遷移 = 「より buggy に見えるが実は正解に近い中間状態」を経由する必要がある。  
LLM-less 探索がここで止まる根本原因は何か？

**仮説**: 非単調遷移には、buggy コードに存在しない「新語彙」（識別子・キーワード）が必要な場合がある。  
この場合、LLM-less はその語彙を「発見」できないため局所最適に捕まる。

## 語彙の分類

| 分類 | 定義 | LLM-less 対応 |
|------|------|--------------|
| **expansion** | gold に存在するが buggy に皆無なトークン | 不可能（探索空間外） |
| **substitution** | 同じトークン種別で値が変化（例: `SipHasher`→`DefaultHasher`） | 知識が必要 |
| **rearrangement** | 既存トークンの並び替えのみ | 探索で理論上到達可能 |
| **deletion** | buggy にあって gold にないトークン | 探索で到達可能 |

## 実験設計

1. **Rust 字句解析器**: keyword / identifier / literal / operator / punctuation を認識
2. **語彙ギャップ計算**: `vocab_gap = gold_tokens - buggy_tokens` (multiset 差分)
3. **非単調遷移点分析**: E59 軌跡で距離増加したステップを特定し、その編集の語彙分類
4. **closure 率計算**: gold の全 identifier のうち、buggy 語彙内で構成可能な割合
5. **出力**: per-file 棒グラフ + summary.md

## 実装
- Rust + Plotters (PNG)
- ツール: `cargo build --release`, `qsub` 実行
