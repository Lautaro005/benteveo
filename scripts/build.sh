#!/bin/bash
# Compila, firma e instala Benteveo en esta Mac. Uso: scripts/build.sh [--sin-instalar]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$HOME/Library/Caches/benteveo"
SRC="$CACHE/src"
export CARGO_TARGET_DIR="$CACHE/target" CI=true
mkdir -p "$SRC"
# Se compila en el disco interno: node y cargo son muy lentos en un USB.
rsync -a --delete --exclude .git --exclude node_modules --exclude dist --exclude target --exclude gen "$ROOT/" "$SRC/"
cd "$SRC/app"
[ -d node_modules ] && [ node_modules -nt package-lock.json ] || { npm ci --ignore-scripts --no-audit --no-fund --silent; touch node_modules; }
npx tauri build --bundles app
APP="$CARGO_TARGET_DIR/release/bundle/macos/Benteveo.app"

"$ROOT/scripts/signing.sh" "$APP"
[ "${1:-}" = "--sin-instalar" ] && { echo "$APP"; exit 0; }

DEST="/Applications/Benteveo.app"
if [ -e "$DEST" ] && [ "$(defaults read "$DEST/Contents/Info" CFBundleIdentifier 2>/dev/null)" != "app.benteveo" ]; then
  echo "En $DEST hay otra app. No la toco." >&2; exit 1
fi
pkill -x benteveo 2>/dev/null && sleep 0.5 || true
rm -rf "$DEST"
ditto "$APP" "$DEST"
echo "$DEST"
