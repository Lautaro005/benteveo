#!/bin/sh
# Prueba el instalador con este código (el último commit) en una carpeta aparte: instala, falla a propósito y desinstala.
# No toca tu Benteveo ni tus datos. En CI, con CLEAN=1, además comprueba que baje Rust y Node.
set -eu
cd "$(dirname "$0")/.."
REPO="$PWD"
V="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/home/Library/Preferences" "$T/apps" "$T/broken"
APP="$T/apps/Benteveo.app"
DATA="$T/home/Library/Application Support/Benteveo"

git archive --prefix="benteveo-$V/" -o "$T/good.tar.gz" HEAD
tar -xzf "$T/good.tar.gz" -C "$T/broken"
echo 'const roto: number = "a propósito";' >> "$T/broken/benteveo-$V/app/src/lib.ts"
tar -czf "$T/broken.tar.gz" -C "$T/broken" "benteveo-$V"

# Hace de GitHub, con este código como última versión. Lo demás va al curl de verdad.
mkdir -p "$T/bin"
cat > "$T/bin/curl" << 'FAKE'
#!/bin/sh
url="" out="" was=""
for a in "$@"; do
  if [ "$was" = -o ]; then out="$a"; fi
  case "$a" in https://*) url="$a" ;; esac
  was="$a"
done
case "$url" in
  https://github.com/Lautaro005/benteveo/releases/latest) printf '%s' "https://github.com/Lautaro005/benteveo/releases/tag/v$FAKE_VERSION" ;;
  "https://github.com/Lautaro005/benteveo/archive/refs/tags/v$FAKE_VERSION.tar.gz") cp "$FAKE_SOURCE" "$out" ;;
  *) exec /usr/bin/curl "$@" ;;
esac
FAKE
chmod +x "$T/bin/curl"

run() { # paquete opciones…: igual que lo corre la gente, con el idioma de una terminal común
  s="$1"
  shift
  HOME="$T/home" PATH="$T/bin:$PATH" FAKE_VERSION="$V" FAKE_SOURCE="$s" LC_ALL=en_US.UTF-8 BENTEVEO_DEST="$T/apps" BENTEVEO_NO_OPEN=1 sh -s -- "$@" < "$REPO/install.sh"
}
must() { # qué orden…
  w="$1"
  shift
  if "$@"; then echo "bien: $w"; else echo "MAL: $w" >&2; exit 1; fi
}
installed() { [ "$("$APP/Contents/MacOS/benteveo" --version)" = "$V" ] && codesign --verify --strict "$APP"; }

run "$T/good.tar.gz" --yes
must "se instala la versión $V y su firma vale" installed
if [ -n "${CLEAN:-}" ]; then
  must "bajó su propio Rust" test -x "$T/home/Library/Caches/Benteveo/tools/cargo/bin/cargo"
  must "bajó su propio Node" test -x "$T/home/Library/Caches/Benteveo/tools/node/bin/node"
fi

if run "$T/broken.tar.gz" --yes --version "$V" > "$T/out" 2>&1; then echo "MAL: un código roto se instaló" >&2; exit 1; fi
must "si no se puede armar, queda la anterior" installed
must "dice dónde está el detalle" grep -q "log.txt" "$T/out"

touch "$DATA/config.json"
# Enter saca la app, pero no alcanza para borrar los datos.
HOME="$T/home" BENTEVEO_DEST="$T/apps" expect -c "
  set timeout 20
  spawn sh $REPO/install.sh --uninstall --all
  expect -re {/n\]} { send \"\r\" } timeout { exit 1 }
  expect -re {/N\]} { send \"\r\" } timeout { exit 1 }
  expect eof
" > /dev/null
must "desinstalar saca la app" test ! -e "$APP"
must "saca lo que se bajó para armarla" test ! -e "$T/home/Library/Caches/Benteveo/tools"
must "con Enter los datos quedan" test -f "$DATA/config.json"
run "" --uninstall --all --yes > /dev/null
must "con --all y un sí, los datos se borran" test ! -e "$DATA"
