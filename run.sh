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
printf '%s\n' 'GenMovie Maker est introuvable. Pour installer le paquet Ubuntu, consultez README.md. Pour compiler les sources, consultez CONTRIBUTING.md.' >&2
exit 1
