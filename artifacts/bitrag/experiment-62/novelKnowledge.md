# E62 新規知見: super-hunk による完全単調化

## 知見 1: super-hunk により全 5 件の完全単調化（単調率 1.00）が達成された

**実験的根拠**: 前向きグリーディーマージを 3 回適用（type-unsatisfiable 1回、typeid-consistency 2回）で、
E59 で非単調だった全件が完全単調化。非単調点 36 → 3 (E61) → 0 (E62)。

**含意**: 「buggy から gold への fingerprint 単調経路」が全 5 件に存在することが実験的に確認された。
LLM-less 勾配降下法（super-hunk を操作単位とする）の理論的な到達可能性が証明された。

## 知見 2: 必要なマージ数は最小（合計 3 回）

**実験的根拠**: 13 hunk を持つ typeid-consistency でもマージ 2 回のみで完全単調化。
type-ascription (8 hunk), type-check-defaults (6 hunk), verbose (1 hunk) はマージ 0 回（E61 で既に単調）。

**含意**: super-hunk 化のコストは低い。グリーディーアルゴリズムが
「最小必要マージ数」に近い解を返す。探索の複雑さは O(n_hunks) 程度。

## 知見 3: 孤立削除 hunk の隣接マージが完全単調化の鍵

**実験的根拠**:
- typeid-consistency: hunk1(-1+0), hunk2(-1+0) → hunk3(-1+2) とマージして super-hunk(-3+2)
  → SipHasher の段階的除去を DefaultHasher 追加と同時化することで距離増加を回避
- type-unsatisfiable: hunk1(+1行) → hunk2(-12行) とマージ
  → 意味的に無関係に見える孤立挿入を大規模削除と組み合わせることで単調化

**含意**: 「孤立した非対称 hunk（挿入のみ or 削除のみ）」が非単調の根源。
super-hunk 化はこれらを意味的に関連する操作とペアにすることで解決する。

## 知見 4: 「保存則」の完全な実現

**理論的考察**:
- 単一操作: 削除 or 挿入 → fingerprint の一方のみが変化 → 距離が増加しうる
- hunk-atomic: 削除 + 挿入（同一文脈内）の同時適用 → 多くの場合距離が減少
- super-hunk: 離れた hunk の融合 → 削除と挿入の「遠距離バランシング」

fingerprint 距離の「保存則」は hunk を超えた統合でも成立する:
削除するトークンと挿入するトークンの合計が gold に近い方向に動けば距離は減少する。

## 知見 5: 実験系列 E59→E62 の完結

| 実験 | 達成 | 残課題 |
|-----|------|-------|
| E59 | gram粒度の影響を排除 | 単調率 0.47〜0.92、5件全不可 |
| E60 | 非単調原因を「評価関数誤誘導」と特定 | 解決策が未定 |
| E61 | hunk-atomic で 3件完全単調化 | 残 2件で 3非単調点 |
| **E62** | **super-hunk で 5件全て完全単調化** | **実装への移行** |

## 次のステップ（E63候補）

E59〜E62 で示されたこと: **gold fingerprint を目標に super-hunk 単位で探索すれば、
理論的に全件到達可能**。

実際の LLM-less 探索への橋渡しに必要な問い:
1. **gold fingerprint がなければどうするか**: rustc エラーメッセージから「正解方向」を推定できるか？
2. **super-hunk 候補の列挙**: rustc が提示する `help:` / `suggestion:` を super-hunk 候補として使えるか？
3. **vocabulary expansion**: `DefaultHasher` 等の新語彙を rustc エラーから自動取得できるか？

これらが揃えば「完全 LLM-less の修正システム」の設計が可能になる。
