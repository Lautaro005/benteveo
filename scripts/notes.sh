#!/bin/sh
# Los cambios de una versión, sacados de CHANGELOG.md: sh scripts/notes.sh 0.1.0
set -eu
cd "$(dirname "$0")/.."
N="$(awk -v v="## [$1] - " 'index($0, v) == 1 { on = 1; next } /^## \[/ { on = 0 } on' CHANGELOG.md)"
for l in English Español; do
  printf '%s\n' "$N" | grep -qx "### $l" || { echo "A la versión $1 le falta la parte «### ${l}» en CHANGELOG.md" >&2; exit 1; }
done
printf '%s\n' "$N"
