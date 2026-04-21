# E162-ngram-sweep: XOR vs AND — N-gram Size Parameter Sweep

## Configuration
- qlen=40 (fixed, with additional qlen=160 cross-test)
- WORDS=1024 (65536-bit bitmap)
- NSEG=8, K=7 dyadic anti-podal offsets
- Corpus: GitHub Rust (bore, git-absorb, htmlq, starship, xh)
- Sweep: N ∈ {3, 4, 5}

## Key Result — qlen=40

| N | ngrams | AND_maj | XOR_maj | gap    |
|---|--------|---------|---------|--------|
| 3 |     38 |  87.5%  |  12.5%  | -75.0% |
| 4 |     37 | 100.0%  |  12.5%  | -87.5% |
| 5 |     36 | 100.0%  |  12.5%  | -87.5% |

## Key Result — qlen=160 cross-test

| N | ngrams | AND_maj | XOR_maj | gap    |
|---|--------|---------|---------|--------|
| 3 |    158 | 100.0%  |  37.5%  | -62.5% |
| 4 |    157 | 100.0%  |  12.5%  | -87.5% |
| 5 |    156 | 100.0%  |  12.5%  | -87.5% |

## Best XOR Configuration Found
N=3 + qlen=160 → 37.5% majority (AND: 100%). Still far behind AND.

## Conclusion
Smaller N (N=3) provides denser bitmaps and slightly improves XOR when combined
with longer queries, but XOR fundamentally cannot approach AND accuracy.
N=3 also slightly degrades AND accuracy (87.5%) due to hash collisions.
See `results/result.txt` for full data.
