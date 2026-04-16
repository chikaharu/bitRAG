# E67 gate1=XNOR: 新規知見

## 確立された知見

### K1: u4ニブル空間における XNOR の縮退性
**「ソースコードテキストのu4ヒストグラムでは、gate1=XNORは常に全16ニブルがアクティブな縮退中間表現を生成する」**

- テスト全5ファイルで intermediate の presence = 16/16 (100%)
- 理由: テキストは文字種が豊富で、上位ニブル(0x2〜0x7)・下位ニブル(0x0〜0xF)が全値で出現する
- 結果: gate1=XNORはu4粒度で情報フィルタリング能力を持たない

### K2: gate2 挙動の二極化
**「intermediate=all-present かつ gold_vocab=all-present の条件下で、gate2は必然的に2種類の挙動に収束する」**

| gate2グループ | 条件 | target状態 | 平均gc | 備考 |
|---|---|---|---|---|
| AND, OR, XNOR | present∧present=1 | 16/16 active | -26.549 | 相互に同一結果 |
| XOR, NOR, NAND, AND_NOT, NOT_AND | present XOR present=0 | 0/16 active | -3.560 | 零ベクトル縮退 |

### K3: u4二段パイプラインはu8単段を改善しない（gate1=XNORの場合）
**「gate1=XNOR + u4ヒストグラムの二段パイプラインは、E66のu8単段XNOR（gc平均 -21.420）より悪い」**

- グループA (AND/OR/XNOR): gc平均 = **-26.549** ← E66より悪化
- グループB (XOR系): gc平均 = **-3.560** ← target=0による見かけ上の「改善」（無意味）
- 結論: u4粒度の縮減とXNOR gate1の組み合わせは逆効果

### K4: 単調率の分布
- グループA (AND/OR/XNOR): check-def と unsatisf でmono=0.50 (non-monotone)
  → super-hunkが収束しないファイルが存在する（target=全アクティブが強すぎる引力を持つ）
- グループB (XOR系): typeid で mono=0.33
  → target=零ベクトルも一部ファイルでは非単調な hunk 順序を引き起こす

### K5: super-hunk 数の特徴的パターン
- グループA: type-ascription(1), type-check-defaults(2), type-unsatisfiable(2), typeid(1), verbose(1)
  → target が最大アクティブのため、super-hunk が過度に統合される傾向
- グループB: type-ascription(8), その他2〜3
  → target が零ベクトルのため hunk統合が起きにくい

## 比較表 (gap closure 平均)

| 手法 | 粒度 | ゲート構成 | gc平均 |
|---|---|---|---|
| E63 (rustc) | - | - | -0.102 |
| E65a (A∧¬B 単段) | u8 | AND_NOT | -0.015 |
| E66 XNOR (単段) | u8 | XNOR | -21.420 |
| **E67 XNOR→AND (二段)** | u4 | XNOR+AND | **-26.549** |
| **E67 XNOR→XOR (二段)** | u4 | XNOR+XOR | **-3.560** |

## 次実験への示唆

1. **gate1 の選択が決定的**: gate1=XNORがu4で縮退するため、E67の他タスク（gate1=XOR, AND_NOT等）で
   非飽和の中間表現が得られるか確認が必要
2. **u4の有効活用**: u4粒度を生かすには、gate1が情報を非均等に選択できる演算（差分系: XOR, AND_NOT等）が必要
3. **粒度の再考**: u4ではなくu6やu5など中間粒度での実験が有効かもしれない
4. **全飽和検出**: 実験プロトコルとして、中間表現のpresence率を事前チェックする早期打ち切り条件を設けるべき
