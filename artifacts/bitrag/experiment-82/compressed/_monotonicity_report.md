# 圧縮単調性レポート

ratio | mean(xnor_match→original) | mean(cyclic_peak)
--|--|--
1% | 62.60 | 62.60
5% | 62.60 | 62.60
10% | 63.80 | 63.80
25% | 64.00 | 64.00

単調性 (ratio↑ で xnor_match ↑): **PASS**

周期保持: cyclic_peak は IDF² 重み bit 上で原文との回転一致最大数。
ratio 増加で peak も増加することを確認。
