# 実験No.73: 虚構挿入 × Rust修正 (E9-E13 統合)

## 概要
- E9:  Gram行列 G=S·Sᵀ  → 5 buggy ファイル間の潜在構造
- E10: char-bitset + popcount → 高速 Jaccard
- E11: interpolate(Gi, Gj, α) → buggy→gold 仮想中間状態
- E12: 虚構挿入点追跡 → corpus ファイルが挿入される α
- E13: 仮想トークン対 → buggy固有×gold固有 gram の共起なし対
- corpus: 35 ファイル (38189 gram種)

---

## ペア: type-ascription
- |Gi| (buggy)=1250 |Gj| (gold)=934 |Gi∩Gj|=835 |Gi△Gj|=514
- buggy固有 |Gi_only|=415 gold固有 |Gj_only|=99

### α 掃引サマリ
| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |
|---|---|---|---|---|
| 0.00 | 835 | 0.894 | 1.00 | 0 |
| 0.10 | 886 | 0.914 | 1.00 | 568 |
| 0.20 | 937 | 0.928 | 1.00 | 1945 |
| 0.30 | 989 | 0.938 | 1.00 | 3618 |
| 0.40 | 1040 | 0.951 | 1.00 | 5284 |
| 0.50 | 1092 | 0.954 | 1.00 | 6208 |
| 0.60 | 1143 | 0.959 | 1.00 | 6619 |
| 0.70 | 1194 | 0.965 | 1.00 | 8151 |
| 0.80 | 1246 | 0.976 | 1.00 | 14531 |
| 0.90 | 1297 | 0.989 | 1.00 | 22010 |
| 1.00 | 1349 | 1.000 | 1.00 | 29898 |

**α_opt=1.00  gold_coverage_max=1.0000**
- α_opt での仮想トークン対数: 29898
- 最初に挿入された corpus ファイル (先頭10件):
  - α=0.00  iment-36/github_corpus/bore/src__auth.rs
  - α=0.00  ent-36/github_corpus/bore/src__client.rs
  - α=0.00  riment-36/github_corpus/bore/src__lib.rs
  - α=0.00  iment-36/github_corpus/bore/src__main.rs
  - α=0.00  ent-36/github_corpus/bore/src__server.rs
  - α=0.00  ent-36/github_corpus/bore/src__shared.rs
  - α=0.00  6/github_corpus/bore/tests__auth_test.rs
  - α=0.00  36/github_corpus/bore/tests__e2e_test.rs
  - α=0.00  github_corpus/git-absorb/src__commute.rs
  - α=0.00  /github_corpus/git-absorb/src__config.rs

## ペア: type-check-defaults
- |Gi| (buggy)=1092 |Gj| (gold)=723 |Gi∩Gj|=649 |Gi△Gj|=517
- buggy固有 |Gi_only|=443 gold固有 |Gj_only|=74

### α 掃引サマリ
| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |
|---|---|---|---|---|
| 0.00 | 649 | 0.898 | 1.00 | 0 |
| 0.10 | 700 | 0.911 | 1.00 | 399 |
| 0.20 | 752 | 0.923 | 1.00 | 1204 |
| 0.30 | 804 | 0.931 | 1.00 | 1844 |
| 0.40 | 855 | 0.939 | 1.00 | 2226 |
| 0.50 | 907 | 0.945 | 1.00 | 2361 |
| 0.60 | 959 | 0.946 | 1.00 | 2603 |
| 0.70 | 1010 | 0.963 | 1.00 | 7736 |
| 0.80 | 1062 | 0.979 | 1.00 | 13864 |
| 0.90 | 1114 | 0.989 | 1.00 | 19312 |
| 1.00 | 1166 | 1.000 | 1.00 | 25760 |

**α_opt=1.00  gold_coverage_max=1.0000**
- α_opt での仮想トークン対数: 25760
- 最初に挿入された corpus ファイル (先頭10件):
  - α=0.00  iment-36/github_corpus/bore/src__auth.rs
  - α=0.00  ent-36/github_corpus/bore/src__client.rs
  - α=0.00  riment-36/github_corpus/bore/src__lib.rs
  - α=0.00  iment-36/github_corpus/bore/src__main.rs
  - α=0.00  ent-36/github_corpus/bore/src__server.rs
  - α=0.00  ent-36/github_corpus/bore/src__shared.rs
  - α=0.00  6/github_corpus/bore/tests__auth_test.rs
  - α=0.00  36/github_corpus/bore/tests__e2e_test.rs
  - α=0.00  github_corpus/git-absorb/src__commute.rs
  - α=0.00  /github_corpus/git-absorb/src__config.rs

## ペア: type-unsatisfiable
- |Gi| (buggy)=1262 |Gj| (gold)=863 |Gi∩Gj|=859 |Gi△Gj|=407
- buggy固有 |Gi_only|=403 gold固有 |Gj_only|=4

### α 掃引サマリ
| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |
|---|---|---|---|---|
| 0.00 | 859 | 0.995 | 1.00 | 0 |
| 0.10 | 899 | 0.995 | 1.00 | 0 |
| 0.20 | 940 | 0.995 | 1.00 | 0 |
| 0.30 | 981 | 0.995 | 1.00 | 0 |
| 0.40 | 1021 | 0.995 | 1.00 | 0 |
| 0.50 | 1062 | 0.995 | 1.00 | 0 |
| 0.60 | 1103 | 0.995 | 1.00 | 0 |
| 0.70 | 1143 | 0.998 | 1.00 | 564 |
| 0.80 | 1184 | 0.999 | 1.00 | 966 |
| 0.90 | 1225 | 1.000 | 1.00 | 1448 |
| 1.00 | 1266 | 1.000 | 1.00 | 1612 |

**α_opt=0.84  gold_coverage_max=1.0000**
- α_opt での仮想トークン対数: 1348
- 最初に挿入された corpus ファイル (先頭10件):
  - α=0.00  iment-36/github_corpus/bore/src__auth.rs
  - α=0.00  ent-36/github_corpus/bore/src__client.rs
  - α=0.00  riment-36/github_corpus/bore/src__lib.rs
  - α=0.00  iment-36/github_corpus/bore/src__main.rs
  - α=0.00  ent-36/github_corpus/bore/src__server.rs
  - α=0.00  ent-36/github_corpus/bore/src__shared.rs
  - α=0.00  6/github_corpus/bore/tests__auth_test.rs
  - α=0.00  36/github_corpus/bore/tests__e2e_test.rs
  - α=0.00  github_corpus/git-absorb/src__commute.rs
  - α=0.00  /github_corpus/git-absorb/src__config.rs

## ペア: typeid-consistency
- |Gi| (buggy)=1753 |Gj| (gold)=2101 |Gi∩Gj|=1535 |Gi△Gj|=784
- buggy固有 |Gi_only|=218 gold固有 |Gj_only|=566

### α 掃引サマリ
| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |
|---|---|---|---|---|
| 0.00 | 1535 | 0.731 | 1.00 | 0 |
| 0.10 | 1613 | 0.757 | 1.00 | 1120 |
| 0.20 | 1691 | 0.783 | 1.00 | 4261 |
| 0.30 | 1770 | 0.810 | 1.00 | 8077 |
| 0.40 | 1848 | 0.841 | 1.00 | 11027 |
| 0.50 | 1927 | 0.871 | 1.00 | 13019 |
| 0.60 | 2005 | 0.902 | 1.00 | 14155 |
| 0.70 | 2083 | 0.934 | 1.00 | 14688 |
| 0.80 | 2162 | 0.955 | 1.00 | 30081 |
| 0.90 | 2240 | 0.978 | 1.00 | 53455 |
| 1.00 | 2319 | 1.000 | 1.00 | 80309 |

**α_opt=1.00  gold_coverage_max=1.0000**
- α_opt での仮想トークン対数: 80309
- 最初に挿入された corpus ファイル (先頭10件):
  - α=0.00  iment-36/github_corpus/bore/src__auth.rs
  - α=0.00  ent-36/github_corpus/bore/src__client.rs
  - α=0.00  riment-36/github_corpus/bore/src__lib.rs
  - α=0.00  iment-36/github_corpus/bore/src__main.rs
  - α=0.00  ent-36/github_corpus/bore/src__server.rs
  - α=0.00  ent-36/github_corpus/bore/src__shared.rs
  - α=0.00  6/github_corpus/bore/tests__auth_test.rs
  - α=0.00  36/github_corpus/bore/tests__e2e_test.rs
  - α=0.00  github_corpus/git-absorb/src__commute.rs
  - α=0.00  /github_corpus/git-absorb/src__config.rs

## ペア: verbose
- |Gi| (buggy)=667 |Gj| (gold)=290 |Gi∩Gj|=264 |Gi△Gj|=429
- buggy固有 |Gi_only|=403 gold固有 |Gj_only|=26

### α 掃引サマリ
| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |
|---|---|---|---|---|
| 0.00 | 264 | 0.910 | 1.00 | 0 |
| 0.10 | 306 | 0.924 | 1.00 | 141 |
| 0.20 | 349 | 0.928 | 1.00 | 340 |
| 0.30 | 392 | 0.934 | 1.00 | 542 |
| 0.40 | 435 | 0.934 | 1.00 | 594 |
| 0.50 | 478 | 0.934 | 1.00 | 610 |
| 0.60 | 521 | 0.945 | 1.00 | 1375 |
| 0.70 | 564 | 0.962 | 1.00 | 3180 |
| 0.80 | 607 | 0.990 | 1.00 | 6265 |
| 0.90 | 650 | 0.990 | 1.00 | 7254 |
| 1.00 | 693 | 1.000 | 1.00 | 9383 |

**α_opt=0.96  gold_coverage_max=1.0000**
- α_opt での仮想トークン対数: 8915
- 最初に挿入された corpus ファイル (先頭10件):
  - α=0.00  iment-36/github_corpus/bore/src__auth.rs
  - α=0.00  ent-36/github_corpus/bore/src__client.rs
  - α=0.00  riment-36/github_corpus/bore/src__lib.rs
  - α=0.00  iment-36/github_corpus/bore/src__main.rs
  - α=0.00  ent-36/github_corpus/bore/src__server.rs
  - α=0.00  ent-36/github_corpus/bore/src__shared.rs
  - α=0.00  6/github_corpus/bore/tests__auth_test.rs
  - α=0.00  36/github_corpus/bore/tests__e2e_test.rs
  - α=0.00  github_corpus/git-absorb/src__commute.rs
  - α=0.00  /github_corpus/git-absorb/src__config.rs

## Gram 行列 G = S·Sᵀ (E9)
S[i][j] = Jaccard(buggy_i, corpus_j) (char-bitset E10)

| | ascription | defaults | unsatisfiable | consistency | verbose |
|---|---|---|---|---|---|
| ascription | 15.8364 | 14.4006 | 15.0931 | 16.4707 | 14.3857 |
| defaults | 14.4006 | 13.2396 | 13.7358 | 15.0587 | 13.1425 |
| unsatisfiable | 15.0931 | 13.7358 | 14.4218 | 15.7218 | 13.7423 |
| consistency | 16.4707 | 15.0587 | 15.7218 | 17.2241 | 15.0127 |
| verbose | 14.3857 | 13.1425 | 13.7423 | 15.0127 | 13.1321 |

注: 対角要素 G[i][i] = Σ_j S[i][j]² (corpus 経由の自己内積)
非対角 G[i][k] はコーパスを媒介とした buggy ファイル間の構造的類似度

## G² = G·G (2-hop 伝播, E9)

| | ascription | defaults | unsatisfiable | consistency | verbose |
|---|---|---|---|---|---|
| ascription | 1164.2016 | 1063.1191 | 1111.1337 | 1214.6411 | 1060.6740 |
| defaults | 1063.1191 | 970.8274 | 1014.6587 | 1109.1873 | 968.5856 |
| unsatisfiable | 1111.1337 | 1014.6587 | 1060.4857 | 1159.2746 | 1012.3261 |
| consistency | 1214.6411 | 1109.1873 | 1159.2746 | 1267.2721 | 1106.6317 |
| verbose | 1060.6740 | 968.5856 | 1012.3261 | 1106.6317 | 966.3558 |

## 総括

| ペア | α_opt | gold被覆率 |
|---|---|---|
| type-ascription | 1.00 | 1.0000 |
| type-check-defaults | 1.00 | 1.0000 |
| type-unsatisfiable | 1.00 | 1.0000 |
| typeid-consistency | 1.00 | 1.0000 |
| verbose | 1.00 | 1.0000 |

グラフ: `artifacts/bitrag/experiment-73/results/inflation_curve.png`
実線=gold被覆率 / 点=corpus reach比 (全5ペア)
