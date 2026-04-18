# 実験No.103 stderr

実行コマンド: `cargo run --release` / `./target/release/e103_synth`

## 通常実行 (workspace ルートから)

stderr は stdout と同一内容 (本バイナリは進捗を eprintln で吐く)。
`stdout.md` を参照。エラーは出ない。**exit 0 / panic なし**。

## ハードフェイルケース (参考)

`artifacts/bitrag/dataset-rustc-ui/pass` 配下を空にして実行すると、
silent fallback せずに即時 panic する (規約準拠):

```
[E103] loading corpus from artifacts/bitrag/dataset-rustc-ui/pass ...
thread 'main' panicked at src/main.rs:266:29:
E103 FATAL: cannot read artifacts/bitrag/dataset-rustc-ui/pass: No such file or directory (os error 2)
```

## サンプルクエリで rustc が通らなかった中間 stderr (drop ループ前)

`results/synth_q3_use_std.stderr.txt` / `results/synth_q5_enum_variant.stderr.txt`
に最終手前の rustc stderr を保存している。代表例:

```
error[E0432]: unresolved import `crate::Foo`
 --> .../synth_q3_use_std.rs:N:5
  |
N | use crate::Foo;
  |     ^^^^^^^^^ no `Foo` in the root
```

→ greedy drop で当該 use を落とし、最終的に `fn main() {}` だけ残して rustc-pass。
