# 実験No.103 stdout

実行コマンド: `./target/release/e103_synth` (workspace root から実行)

```
[E103] loading corpus from artifacts/bitrag/dataset-rustc-ui/pass ...
[E103] corpus snippets: 817
[E103] vocab: 8299 tokens, n_docs (snippets): 817
[E103] q1=q1_main_empty      rustc=✓  iters= 6  init(u/t/f)=2/3/3  kept(u/t/f)=0/0/3
[E103] q2=q2_trait_self      rustc=✓  iters= 4  init(u/t/f)=0/3/3  kept(u/t/f)=0/0/3
[E103] q3=q3_use_std         rustc=✓  iters=13  init(u/t/f)=6/3/3  kept(u/t/f)=0/0/0
[E103] q4=q4_struct_field    rustc=✓  iters= 6  init(u/t/f)=2/3/3  kept(u/t/f)=0/0/3
[E103] q5=q5_enum_variant    rustc=✓  iters=12  init(u/t/f)=5/3/3  kept(u/t/f)=0/0/0
[E103] q6=q6_const_static    rustc=✓  iters= 1  init(u/t/f)=6/3/3  kept(u/t/f)=6/3/3
[E103 FINAL] rustc-pass 6 / 6  log=artifacts/bitrag/experiment-103/results/synth_log.tsv result=artifacts/bitrag/experiment-103/results/result.md
```

## CLI モード実行例

```
$ ./target/release/e103_synth --query "use std collections HashMap fn main" \
                              --out artifacts/bitrag/experiment-103/results/synth_cli_demo.rs
[E103] loading corpus from artifacts/bitrag/dataset-rustc-ui/pass ...
[E103] corpus snippets: 817
[E103] vocab: 8299 tokens, n_docs (snippets): 817
[E103] cli query="use std collections HashMap fn main"  rustc=✓  iters=13  \
       init(u/t/f)=6/3/3  kept(u/t/f)=0/0/0  \
       out=artifacts/bitrag/experiment-103/results/synth_cli_demo.rs
[E103 FINAL CLI] rustc=ok iters=13 kept(u/t/f)=0/0/0 \
                 out=artifacts/bitrag/experiment-103/results/synth_cli_demo.rs
```
