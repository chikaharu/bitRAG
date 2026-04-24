#!/usr/bin/env bash
# scheduler/env.sh — シム (本体は ~/UTILITY/tren/env.sh)
#
# このファイルは過去の互換のために残されています。実体は
# ~/UTILITY/tren/env.sh に切り出されました。新しいスクリプトは
#   source ~/UTILITY/tren/env.sh
# を直接 source してください。
#
# Usage (互換):
#   source artifacts/bitrag/scheduler/env.sh
#
# 効果: ~/UTILITY/tren/env.sh を source して以下を export する
#   - $TREN  : ~/UTILITY/tren  (本体ディレクトリの絶対パス)
#   - $PATH  : $TREN/target/release を先頭に追加
#                → qsub / qstat / qwait / qrun / qmap / qbind / qclone /
#                  qowner / qworkdir / qlog / qwait-mark / qdel /
#                  tren-wrapper がフルパス無しで使える
#
# tren は PWD-local: 中央デーモンは無く、最初の qsub が cwd 配下に
# .tren-<uuid>/ を自動生成します (詳細は ~/UTILITY/tren/README.md)。

_TREN_CANONICAL="${TREN_HOME:-$HOME/UTILITY/tren}"

if [ ! -f "$_TREN_CANONICAL/env.sh" ]; then
    echo "[scheduler/env.sh] ERROR: $_TREN_CANONICAL/env.sh が見つかりません。" >&2
    echo "[scheduler/env.sh]   1) git clone (または既存の) ~/UTILITY/tren を用意" >&2
    echo "[scheduler/env.sh]   2) cd ~/UTILITY/tren && cargo build --release" >&2
    echo "[scheduler/env.sh]   3) もう一度 source artifacts/bitrag/scheduler/env.sh" >&2
    echo "[scheduler/env.sh] あるいは TREN_HOME=<path> を指定してください。" >&2
    unset _TREN_CANONICAL
    return 1 2>/dev/null || exit 1
fi

# shellcheck disable=SC1090
source "$_TREN_CANONICAL/env.sh"
unset _TREN_CANONICAL
