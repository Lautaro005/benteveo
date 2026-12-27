#!/bin/bash
# Prueba repetible. Uso: scripts/bench.sh [--model parte-del-nombre] [--only id,id]
# SUITE=fresh corre las tareas que nunca se usaron para ajustar el motor.
# Abre Benteveo como app propia (así usa sus permisos) y espera el resultado. No toques la Mac mientras corre.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="${BENTEVEO_APP:-/Applications/Benteveo.app}"
WORK="$HOME/Library/Caches/benteveo/bench"
mkdir -p "$WORK" "$ROOT/bench/results"
rsync -a --delete --exclude results --exclude out.json "$ROOT/bench/" "$WORK/"
OUT="$WORK/out.json"; rm -f "$OUT"
open -n -W ${BENTEVEO_TAIL:+--env BENTEVEO_TAIL=1} "$APP" --args --bench "$WORK/${SUITE:-tasks}.json" --out "$OUT" "$@"
[ -f "$OUT" ] || { echo "Benteveo terminó sin resultado" >&2; exit 1; }
cp "$OUT" "$ROOT/bench/results/$(date +%Y%m%d-%H%M%S).json"
python3 -I "$ROOT/bench/show.py" "$OUT"
