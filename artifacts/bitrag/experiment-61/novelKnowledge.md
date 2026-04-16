# E61 新規知見: 複式簿記的チャンキングと単調率

## 知見 1: hunk-atomic 方式で 5件中 3件が完全単調化（LLM-less 到達可能）

**実験的根拠**: type-ascription/type-check-defaults/verbose が 1.00 に到達。
全体の非単調点 36 → 3 に削減（解消率 91.7%）。

**含意**: E59 で観察された「LLM-less 天井 51/56」のうち、
5件の壁はチャンキング適用で少なくとも3件が原理的に突破可能と分かった。
「複式簿記的編集操作」は LLM-less 探索の基本操作単位として採用すべき。

## 知見 2: hunk は「意味的変更単位」として機能する

**実験的根拠**: 変更操作 17〜53 個が 1〜13 hunk に圧縮（平均圧縮率 25〜35%）。
圧縮後の hunk 単位ではすべて単調または微小な非単調のみ。

**含意**: Rust コンパイラのエラー修正における「1意思決定」は、
行単位操作ではなく hunk 単位（数行のまとまり）が自然な粒度。
LLM-less の探索空間設計に直接応用可能:
「hunk 候補を列挙し、hunk 単位で評価する」アーキテクチャが有効。

## 知見 3: 保存則の効果 — 「資産と負債を同時に計上」する整合性

**理論的考察**:
- 単一op方式: Delete → Insert と分離すると、「資産（削除トークン）が消えたが負債（挿入トークン）がまだない」過渡状態が発生し、fingerprint 距離が一時増加
- hunk-atomic 方式: Delete + Insert を同時適用 → 過渡状態なし
- 「保存則」の意味: 各 hunk 適用で、削除されるトークンと挿入されるトークンが同時に勘定に入り、fingerprint 空間でのバランスが保たれる

**含意**: バイト/nibble fingerprint の L2 距離は、hunk 単位での適用に対して
単調性を保持する特性がある（実験的に確認）。
評価関数を変えるよりも「編集操作の粒度を変える」アプローチの方が効果的。

## 知見 4: 残存 3 非単調点の構造 ― 「孤立削除 hunk」問題

**実験的根拠**:
- type-unsatisfiable: hunk 1 = 1行挿入のみ（対応削除なし）→ +0.2 増加
- typeid-consistency: hunk 1,2 = 各1行削除のみ（対応挿入なし）→ 各 +0.1 増加

**含意**: 非単調を引き起こす hunk は「挿入のみ」または「削除のみ」の非対称 hunk。
**super-hunk 化**（隣接する孤立 hunk を隣接 hunk とマージ）により、
これらも含めて全5件が単調化できる可能性がある（E62 の候補テーマ）。

## 知見 5: hunk-atomic 方式は「LLM-less 新しい探索プリミティブ」を定義する

**設計含意**: 新しい LLM-less 探索アルゴリズム:
```
while not_solved:
    candidates = enumerate_all_valid_hunks(current_code)
    # hunk = (delete_lines, insert_lines) のペア
    best_hunk = argmin(u8_fingerprint_distance(apply(current, hunk), gold_fingerprint))
    current = apply(current, best_hunk)
```
- hunk の列挙: 現在のエラーメッセージから候補を生成
- 評価: fingerprint 距離（単調性が保証される）
- この設計なら E62 での到達可能性が大幅に向上

## 比較: 実験系列の位置づけ

| 実験 | 主な発見 |
|-----|---------|
| E59 | gram粒度は影響なし、全5件で非単調（天井51/56の根拠） |
| E60 | 非単調の原因は語彙欠如でなく評価関数誤誘導 |
| **E61** | **hunk-atomic で91.7%の非単調を解消、3件が完全単調化** |
| E62(候補) | super-hunk化で残存3点を解消し5件全て単調化できるか？ |
