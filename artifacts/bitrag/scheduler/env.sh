#!/usr/bin/env bash
# tren toolchain PATH setup
#
# Usage:
#   source $TREN/env.sh
#
# Or, when sourcing by relative path, the script self-locates and exports
# `$TREN` as the absolute path to this directory (which holds the binaries
# under `target/release/`).
#
# After sourcing: qsub / qstat / qwait / qdel / qbind / qmap / qlog /
# qworkdir / qowner / qclone / qwait-mark / qrun become callable without a
# full path.
#
# tren is PWD-local: there is no central daemon. The first `qsub` invoked
# in a working directory auto-spawns a wrapper process that creates a
# `.tren-<uuid>/` directory beside it.

_TREN_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export TREN="$_TREN_DIR"
export PATH="$_TREN_DIR/target/release:$PATH"
unset _TREN_DIR
