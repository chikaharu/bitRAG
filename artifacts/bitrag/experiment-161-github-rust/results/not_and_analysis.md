# NOT_AND Zero-Hit Analysis: k=4 and k=5 in E161-GitHubRust

## Summary

`NOT_AND` (argmax of `pop(~Q & S)`) achieves **0 hits at k=4 (sw/16) and k=5 (sw/8)** in
the GitHub Rust corpus, while all other operators maintain their baseline rate at those offsets.
This document explains why, from first principles, using the diagnostic data collected in
`results/out.txt`.

---

## Mathematical Identity

```
pop(~Q & S) = pop(S) - pop(Q & S)
            = pop(S) - AND_score
```

Therefore:

```
argmax NOT_AND = argmax [pop(S) - AND_score]
```

This means NOT_AND **always favors denser segments**, reduced by however much the query
overlaps with that segment. It is NOT a measure of query relevance; it is a density ranking
with an overlap penalty.

---

## The Density-Dominance Condition

For NOT_AND to degenerate into a pure density ranking, the ratio of segment density
variation to AND score variation must be large:

```
pop(S)_range / max_AND_score_diff >> 1
```

This experiment uses 40-character queries, yielding query bitmaps with only ~25–37 bits set.
The AND score differences across segments are therefore small (≤30 bits of spread). The
computed ratio for each offset (from diagnostic output):

| k | offset | pop(S) range | max_AND_diff | ratio | density dominates? |
|---|--------|-------------|-------------|-------|--------------------|
| 0 | 0      | 1467        | 29          | 50.6  | YES (always dense-biased) |
| 1 | sw/128 | 1411        | 30          | 47.0  | YES |
| 2 | sw/64  | 1333        | 27          | 49.4  | YES |
| 3 | sw/32  | 1184        | 29          | 40.8  | YES |
| **4** | **sw/16** | **865** | **30** | **28.8** | **YES (0% hits)** |
| **5** | **sw/8**  | **687** | **28** | **24.5** | **YES (0% hits)** |
| 6 | sw/4   | 1150        | 29          | 39.7  | YES |

**Density dominates NOT_AND at every offset in this corpus** (ratio always 20–50×).
The AND overlap signal is never strong enough to overcome the density signal.

This means NOT_AND does not fail *only* at k=4/5 — it is unreliable at **all offsets**.
The 2/16 hits at k=0–3 and k=6 are pure coincidences: those offsets happen to
place a query source position inside the globally densest segment.

---

## What Happens at k=4 (offset = sw/16)

Segment densities at k=4:
```
seg0=4947  seg1=5555  seg2=4864  seg3=5291
seg4=5670  seg5=4808  seg6=5130  seg7=5673
```

The two densest segments are **seg4** (pop=5670) and **seg7** (pop=5673).
Every single query is routed to one of these two. Since these are the only 2 segments
that receive any routing, and the 16 queries are distributed across all 8 source segments,
only queries whose source segment is seg4 or seg7 could possibly be hits.

Examining per-query results: **seg4 is never the correct segment for any query, and seg7
is the correct segment only for queries q14/q15 (src≈153874/153905)**. However, for those
queries at k=4, the routing goes to seg4 instead of seg7 because seg4's NOT_AND score
edges out seg7 by 21 bits (5663 vs 5642). Result: **0/16 hits**.

Representative miss at k=4 (q0):
```
correct seg0: pop(S)=4947  AND=27  NOT_AND=4920
pred    seg7: pop(S)=5673  AND=15  NOT_AND=5658
Δpop(S) = +726,  Δ(AND) = -12
```
The density advantage of 726 completely overwhelms the AND overlap advantage of 12.

---

## What Happens at k=5 (offset = sw/8)

Segment densities at k=5:
```
seg0=4955  seg1=5597  seg2=4910  seg3=5096
seg4=5582  seg5=4988  seg6=5162  seg7=5552
```

The densest segment is **seg1** (pop=5597). **All 16 queries are routed to seg1.**
Since no query has its source position inside seg1 at this offset, result: **0/16 hits**.

This is the most extreme form: routing collapses onto a single segment for all queries.

---

## Why Other Offsets Get 2/16 (And k=4/5 Get 0/16)

Density dominates NOT_AND at **every** offset (ratio 20–50× throughout). The only
difference between offsets is *which* segment is densest.

At k=0–3 and k=6, the globally densest segment at each offset happens to be the correct
segment for 2 of the 16 queries. This is accidental alignment between the density winner
and the query source — not meaningful routing.

At k=4 and k=5, the density winner (seg4/seg7 and seg1 respectively) contains zero
query source positions across all 16 queries, producing 0/16 hits.

The 2/16 hits at other offsets come specifically from:
- q8 and q9 (src≈92324/92355): the source falls inside seg4 at offset=0, which is
  among the denser segments at that offset → NOT_AND coincidentally picks correctly.

---

## Why pop(S) Range Collapses at k=4 and k=5

The dyadic offset schedule uses fractions of segment width: `{0, sw/128, sw/64, sw/32, sw/16, sw/8, sw/4}`.

As the offset increases from sw/128 toward sw/8, segment boundaries slide progressively
away from natural file/code boundaries in the concatenated corpus. The corpus is a
concatenation of 5 heterogeneous Rust repositories (bore, git-absorb, htmlq, starship, xh)
with very different n-gram densities. At offset=0, each segment corresponds roughly to
one repository's content, producing high density variance. As the offset increases toward
sw/8, boundaries cut across multiple repositories more evenly, homogenizing each segment's
density. At sw/4 (a half-segment-width shift), the offset is large enough to re-introduce
heterogeneity by creating a different cross-repo alignment.

The minimum variance occurs at sw/8 precisely because it represents close to maximum
"interleaving" of the 5 repository density profiles across the 8 segments.

---

## General Rule

> **NOT_AND (argmax) degenerates into pure density-ranking whenever**
> `pop(S)_range / max_AND_score_diff >> 1`.
>
> The diagnostic output computes this ratio explicitly for each offset. A threshold of
> 10× is conservative; in practice, ratios above ~5× already make NOT_AND unusable.
>
> For this corpus/query size, the ratio is **20–50× at all offsets**:
> - Query bitmap popcount: ~25–37 bits (tiny query, small AND signal)
> - Segment bitmap popcount: ~4800–6000 bits (large segments, large pop(S) variation)
> - NOT_AND is **never** a useful routing criterion here — it selects whichever segment
>   is densest, independent of what the query contains.
>
> The k=4/5 zero-hit anomaly is therefore not a failure of a "usually-working" operator
> at those specific offsets. It is the degenerate behavior of an always-failing operator
> happening to route all queries to a uniformly wrong segment at those offsets.

---

## Diagnostic Code

The per-query per-offset score dump was added to `src/main.rs` (after line 263).
Full output is in `results/out.txt`.

To reproduce:
```bash
cd artifacts/bitrag/experiment-161-github-rust
cargo run --release
```
