#!/bin/sh
set -eu
base=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
target=${CARGO_TARGET_DIR:-"$base/target"}
program="$target/release/genmovie-maker"
if test -x "$program"; then
    exec "$program" "$@"
fi
if command -v genmovie-maker >/dev/null 2>&1; then
    exec genmovie-maker "$@"
fi
printf '%s\n' 'Exécutable absent. Voir la section Compilation ou Installation dans app/README.md.' >&2
exit 1
