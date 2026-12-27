#!/bin/bash
# Firma Benteveo con una identidad propia de esta Mac. Uso: scripts/signing.sh [Benteveo.app]
# macOS ata Accesibilidad, Grabación de pantalla y Micrófono a la firma de la app: con la
# misma identidad en cada compilación, los permisos no se pierden al actualizar.
# Se crea una sola vez y vive en un llavero propio; no toca el de inicio de sesión.
set -euo pipefail
DIR="$HOME/Library/Application Support/Benteveo/signing"
KC="$DIR/benteveo-signing.keychain-db"
PASS="$DIR/keychain-pass"
NAME="Benteveo Local Signing"
umask 077
mkdir -p "$DIR"
if [ ! -f "$KC" ] || [ ! -f "$PASS" ]; then
  TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
  /usr/bin/openssl rand -hex 24 > "$PASS"
  P="$(cat "$PASS")"
  cat > "$TMP/c.cnf" <<CNF
[req]
distinguished_name=dn
x509_extensions=v3
prompt=no
[dn]
CN=$NAME
[v3]
basicConstraints=critical,CA:false
keyUsage=critical,digitalSignature
extendedKeyUsage=critical,codeSigning
CNF
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -config "$TMP/c.cnf" -keyout "$TMP/k.pem" -out "$TMP/c.pem" 2>/dev/null
  /usr/bin/openssl pkcs12 -export -inkey "$TMP/k.pem" -in "$TMP/c.pem" -name "$NAME" -out "$TMP/i.p12" -passout "pass:$P"
  security create-keychain -p "$P" "$KC"
  security set-keychain-settings "$KC"
  security unlock-keychain -p "$P" "$KC"
  security import "$TMP/i.p12" -k "$KC" -P "$P" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple: -s -k "$P" "$KC" >/dev/null
  # La clave queda solo en el llavero.
  rm -rf "$TMP"; trap - EXIT
  echo "Firma: creada"
fi
[ $# -gt 0 ] || exit 0
security unlock-keychain -p "$(cat "$PASS")" "$KC"
sign() { codesign --force --deep --keychain "$KC" -s "$NAME" --identifier app.benteveo "$1"; }
# Hasta macOS 26, codesign solo ve los llaveros de la lista de búsqueda, aunque se le diga cuál usar.
# Si no lo encuentra, se agrega el propio mientras firma y después la lista queda como estaba.
if ! sign "$1" 2>/dev/null; then
  LIST=()
  while IFS= read -r k; do [ -z "$k" ] || LIST+=("$k"); done < <(security list-keychains -d user | sed 's/^ *"//; s/"$//')
  back() { security list-keychains -d user -s ${LIST[@]+"${LIST[@]}"}; }
  trap back EXIT
  trap 'exit 1' INT TERM HUP
  security list-keychains -d user -s ${LIST[@]+"${LIST[@]}"} "$KC"
  sign "$1"
  back
  trap - EXIT INT TERM HUP
fi
codesign --verify --strict "$1"
