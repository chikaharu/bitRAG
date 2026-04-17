# 構成的証明: XCORR + IDF² が文体特徴を濃縮することを bit 演算純粋系のみで示す

## 命題

n4 トークナイザで得た文書ビット指紋集合 {F_d ∈ {0,1}^64} に対し、
ハッシュバケット集約指紋
  A_b = XOR_{d ∈ b} F_d
の IDF² 加重ポップカウント
  W(b) = Σ_{t : (A_b)_t = 1} idf2(t)
は、ランダム疑似バケットの同等量より系統的に大きい。

## 構成 (純ビット演算系)

(1) 指紋: f(d) = OR_i (1 << pos(g_i)),  pos = (h ⊕ (h >> 32)) & 0x3f
    h = (g_i as u64) * 0x9e3779b97f4a7c15
(2) IDF²: idf2(t) = (N - df(t))²  (除算・log なし)
(3) XCORR: xnor_match(a,b) = popcount(¬(a ⊕ b))
(4) 周期スペクトル: cyclic_spectrum(a,b,k) = popcount(¬(a ⊕ rotate_left(b,k)))
(5) バケット集約: A_b = XOR_{d} F_d (XOR は可換結合・自己逆元)

## 系1: 「自分 vs 他全」の対称比較

XOR の自己逆元性より
  others_b = (XOR_d F_d) ⊕ A_b
すなわち全体集約から自分を抜く操作が線形時間。
特定個人の指紋を取り出さずに群間比較が成立。

## 数値 (本実験)

文書数 N = 77
発信元バケット数 = 30
平均 W(バケット集約) = 52
平均 W(ランダム集約) = 4
比 W_bucket / W_random = 13.000

本実験では **比 > 1 を構成的に確認**。

## 系2: cleansing × scope 直交

DOE は cleansing(2) × ratio(4) × model(4) × stakeholder(5) × scope(2) = 320
の完全直交。Cerebras 実行は 1/2 stratified。
主効果は design_of_experiments/main_effect_*.png に独立に出力。
