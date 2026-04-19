# E80 results

## Per-target Δ summary (KMAX=512)
- type-ascription: |W_b|=958 bytes, |W_g|=634 bytes, KMAX=512, Σ|ΔA[k]|=833222
- type-check-defaults: |W_b|=979 bytes, |W_g|=455 bytes, KMAX=512, Σ|ΔA[k]|=1341860
- type-unsatisfiable: |W_b|=1216 bytes, |W_g|=842 bytes, KMAX=512, Σ|ΔA[k]|=936302
- typeid-consistency: |W_b|=3534 bytes, |W_g|=3982 bytes, KMAX=512, Σ|ΔA[k]|=1214348
- verbose: |W_b|=407 bytes, |W_g|=121 bytes, KMAX=512, Σ|ΔA[k]|=694574

## Spectrum-steepest top chunks per target
- type-ascription: c12(6896), c7(6566), c14(5916), c1(3736)
- type-check-defaults: c7(7956), c6(6750), c3(6520), c5(4970)
- type-unsatisfiable: c10(7482), c11(6040), c6(4198), c14(3602)
- typeid-consistency: c9(10924), c8(9272), c13(8744), c1(8518)
- verbose: c4(2728), c12(2308), c11(1668), c9(916)

## Repair trajectory L1(end) — spectrum vs idf2
- type-ascription: start=833222, end_spec=815508, end_idf2=815508
- type-check-defaults: start=1341860, end_spec=1320908, end_idf2=1320908
- type-unsatisfiable: start=936302, end_spec=932294, end_idf2=932294
- typeid-consistency: start=1214348, end_spec=1161010, end_idf2=1161010
- verbose: start=694574, end_spec=694500, end_idf2=694500

## Canonical repair comparison
- repair_spectrum.png は仕様により type-ascription をカノニカル比較対象とする
  (spec_steepest vs idf2 の 17 ステップ軌跡)

## Artifacts
- spectrum_delta.png
- alignment_main.png
- codetype_auto.txt
- extern_auto.txt + stub_*.rs
- repair_spectrum.png (type-ascription, canonical) + repair_<target>.png (per-target)
- repair_order.txt + repair_trajectory.txt
- delta_*.txt / spectrum_*.txt
- ../proof/nand_completeness_proof.md
