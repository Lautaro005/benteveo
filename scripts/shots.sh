#!/bin/sh
# Las imágenes del sitio, sacadas de la interfaz de verdad con datos de ejemplo. Necesita cwebp.
set -eu
cd "$(dirname "$0")/.."
OUT="$(mktemp -d)"
(cd app && SHOTS="$OUT" npx playwright test shots)
mv "$OUT"/og-*.png "$OUT"/icon.png site/media/
for f in "$OUT"/*.png; do cwebp -quiet -q 84 -alpha_q 100 "$f" -o "site/media/$(basename "$f" .png).webp"; done
rm -rf "$OUT"
