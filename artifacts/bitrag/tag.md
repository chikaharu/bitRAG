# bitRAG 実験タグ定義

実験ディレクトリの `experiment-class.md` でこのファイルを参照する。  
タグを追加するときはここに定義を追加してから使うこと。

---

## 目標タグ (goal:)

| タグ | 意味 |
|-----|------|
| `goal:compression` | nibble/bit演算によるトークン圧縮・ベクトル化の改善 |
| `goal:struct-checker` | Rustコンパイラをオラクルとした構文エラー修正探索 |
| `goal:hash-design` | 衝突率・分解能・多重ハッシュの評価 |
| `goal:scoring` | penスコア・Hamming距離・類似度関数の改善 |
| `goal:theory` | MATH_FOUNDATIONSの命題・定理の実験的確認 |
| `goal:play` | 遊び・直感的試行 |
| `goal:prototype` | プロトタイプ・概念実証 |
| `goal:leap` | 発想の飛躍・大胆な仮説 |

---

## 状態タグ (status:)

| タグ | 意味 |
|-----|------|
| `status:planned` | 計画中・未実装 |
| `status:running` | 実行中 |
| `status:done` | 完了・結果あり |
| `status:abandoned` | 途中放棄 |

---

## 結果タグ (result:)

| タグ | 意味 |
|-----|------|
| `result:success` | 仮説を棄却しない |
| `result:rejected` | 仮説を棄却 |
| `result:partial` | 部分的成功・条件付き |
| `result:inconclusive` | 判断不能・再実験必要 |

---

## 手法タグ (method:)

| タグ | 意味 |
|-----|------|
| `method:nibble-gram` | nibble (u4) gram ベースの演算 |
| `method:multi-hash` | 多重ハッシュ (SEEDS≥2) |
| `method:gd` | 離散勾配降下法 |
| `method:ensemble` | アンサンブル手法 |
| `method:plotters` | Rust + Plottersでグラフ出力 |

---

## タグ追加ルール

1. 既存タグで表現できる場合は新規作成しない
2. 新タグを追加する場合はここに定義を先に書く
3. タグは `カテゴリ:名前` の形式に統一する
