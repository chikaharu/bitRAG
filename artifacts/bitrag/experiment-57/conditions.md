# 実験No.57 測定条件 (conditions.md)

## 測定対象

| 項目 | 内容 |
|------|------|
| 測定1 | Avalanche Effect（入力1bit反転→出力変化bit数） |
| 測定2 | 衝突率（実測値 vs 理論上界） |
| 測定3 | 各演算ステップ（XOR/ROL/ADD）の雪崩寄与度 |
| 出力 | Avalanche ヒートマップ PNG (`avalanche.png`, Plotters使用) |

---

## 入力

| 項目 | 内容 |
|------|------|
| nibble_hash_matrix | E56実装の2×4行列ハッシュ（16bit出力: hi/lo各8bit） |
| Avalancheテスト | 1バイト全256通り（8入力bit × 16出力bit行列）、2バイト全65536通り（16入力bit × 16出力bit行列） |
| 衝突テスト | 1バイト全256通り、2バイト全65536通り |
| ステップ比較 | 1バイト全256通りに対して XOR/ADD/ROL+XOR/ADD+ROL+XOR を個別に測定 |

---

## Avalanche測定手順

1. 参照入力 `input` に対して `nibble_hash_matrix(input)` を計算 → `ref_hash: u16`
2. 入力の各ビット位置 `j` を1bitずつ反転した `input'` を生成
3. `nibble_hash_matrix(input')` を計算 → `mut_hash: u16`
4. `delta = popcount(ref_hash XOR mut_hash)` → 変化bit数 (0〜16)
5. 全入力×全ビット位置で平均 `delta / 16` を計算（16 = 出力bit数）

---

## 衝突率測定手順

1. 指定バイト長の全入力を列挙
2. `nibble_hash_matrix` で各入力を16bitハッシュ値に変換
3. 同じハッシュ値を持つ異なる入力ペアの数（衝突ペア数）を計数
4. `衝突率 = 衝突ペア数 / 全ペア数` を実測衝突率とする
5. 理論上界 `1/65536`（16bit出力, Birthday Paradox前の単ペア衝突確率）と比較

---

## 実行コマンド

```bash
cd artifacts/bitrag/experiment-57
cargo run --release
```

出力ファイル:
- `avalanche.png`: Avalanche ヒートマップ（Plotters + BitMapBackend）
- stdout: 数値サマリ（Avalanche率・衝突率・ステップ比較）

---

## 成功条件

| 指標 | 閾値 | 根拠 |
|------|------|------|
| 平均 Avalanche率 | ≥ 44%（3.5/8 bit以上） | 理論的な「良いハッシュ」の下限 |
| 衝突確率（16bit） | 実測 ≤ 理論上界 × 2倍（有限サンプル統計誤差を考慮） | Birthday Paradox による期待値 |
| ヒートマップ視覚 | 特定の縦/横パターンなし | 均一な拡散を示す |

---

## 環境

| 項目 | 内容 |
|------|------|
| 言語 | Rust (cargo 1.88+) |
| グラフ | plotters 0.3（BitMapBackend, default-features = false） |
| フォント | テキストラベルなし（fontconfig不要） |
| 実行モード | `--release` |
| 実験日 | 2026-04-16 |
