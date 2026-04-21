# E162-qlen-sweep: XOR vs AND — Query Length Parameter Sweep

## Configuration
- N=4 (4-gram, fixed)
- WORDS=1024 (65536-bit bitmap)
- NSEG=8, K=7 dyadic anti-podal offsets
- Corpus: GitHub Rust (bore, git-absorb, htmlq, starship, xh)
- Sweep: qlen ∈ {40, 80, 160, 320}

## Key Result

| qlen | AND_maj | XOR_maj | gap     |
|------|---------|---------|---------|
|   40 | 100.0%  |  12.5%  | -87.5%  |
|   80 | 100.0%  |  12.5%  | -87.5%  |
|  160 | 100.0%  |  12.5%  | -87.5%  |
|  320 | 100.0%  |  25.0%  | -75.0%  |

## Conclusion
Longer queries do not rescue XOR routing. Even at qlen=320 (8× baseline),
XOR majority accuracy only reaches 25% while AND stays at 100%. The gap
closes only marginally. See `results/result.txt` for full data.
