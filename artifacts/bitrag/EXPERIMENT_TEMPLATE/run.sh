#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# tren scheduler の env.sh を source することで qrun / qsub / qstat / qlog /
# qwait / qwait-mark がフルパスなしで使えるようになる。
#
# 本体は ~/UTILITY/tren/ (independent crate, version 0.2.0+)。
# artifacts/bitrag/scheduler/env.sh は本体への薄いシムなので、どちらを
# source しても結果は同じ ($TREN と $PATH が ~/UTILITY/tren/target/release
# にセットされる)。
#
# shellcheck source=/dev/null
source "${TREN_HOME:-$HOME/UTILITY/tren}/env.sh"

# ------------------------------------------------------------
# ビルド
# ------------------------------------------------------------
# cargo build --release

# ------------------------------------------------------------
# 実験実行
# ------------------------------------------------------------
mkdir -p results

# 典型的な実行パターン:
#   ./target/release/<experiment-binary> > results/result.txt 2>&1
#
# qrun を使って非同期ジョブとして投入する場合:
#   qrun -- ./target/release/<experiment-binary>
