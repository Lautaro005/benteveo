#!/bin/sh
# Benteveo: se instala y se actualiza armándose en esta Mac. No baja una app ya hecha.
#
#   curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh
#
# Con opciones: … | sh -s -- --yes
#   --yes            no pregunta antes de bajar lo que falte
#   --version 0.1.0  una versión en particular
#   --uninstall      saca la app y lo que se bajó para armarla; tus datos quedan
#   --uninstall --all  también borra preferencias, memoria y la firma local
#
# Qué toca: /Applications/Benteveo.app, ~/Library/Caches/Benteveo y
# ~/Library/Application Support/Benteveo. No usa sudo ni cambia tu terminal.
#
# --prepare y --finish son los dos tiempos de una actualización desde la app.
set -eu

REPO="Lautaro005/benteveo"
CACHE="$HOME/Library/Caches/Benteveo"
WORK="$CACHE/build"
TOOLS="$CACHE/tools"
DATA="$HOME/Library/Application Support/Benteveo"
HOMEDIR="${BENTEVEO_HOME:-$DATA}"
MIN_RUST=90
NODE_MAJOR=24
SPACE_GB=4

MODE=install YES=0 ALL=0 VERSION="" WAIT_PID="" STEP="" LOCKED=0
LOG="$WORK/log.txt"

case "$(defaults read -g AppleLanguages 2>/dev/null | sed -n '2s/[^a-z]*\([a-z]*\).*/\1/p')" in es) ES=1 ;; *) ES=0 ;; esac
# Cada texto va en los dos idiomas: $1 en inglés, $2 en español.
t() { if [ "$ES" = 1 ]; then printf '%s' "$2"; else printf '%s' "$1"; fi; }
if [ -t 1 ]; then B='\033[1m' Y='\033[43;30m' D='\033[2m' R='\033[31m' O='\033[0m'; else B='' Y='' D='' R='' O=''; fi
say() { [ "$MODE" = prepare ] || printf '%b\n' "$(t "$1" "$2")"; }
# La app lee estas líneas; en la terminal se ve el texto.
tell() { [ "$MODE" != prepare ] || printf '@%s\n' "$1"; }

fail() { # clave inglés español
  STEP=end
  tell "fail $1"
  [ "$MODE" != finish ] || result false "$1"
  printf '%b%s%b\n' "$R" "$(t "$2" "$3")" "$O" >&2
  exit 1
}

result() { # ok clave
  mkdir -p "$HOMEDIR"
  printf '{"ok": %s, "version": "%s", "error": "%s"}\n' "$1" "$VERSION" "${2:-}" > "$HOMEDIR/update.json"
}

cleanup() {
  code=$?
  [ -z "${METER:-}" ] || kill "$METER" 2>/dev/null || true
  [ "$LOCKED" = 0 ] || rm -rf "$WORK/lock"
  if [ "$code" != 0 ] && [ "$STEP" != end ]; then
    tell "fail other"
    [ "$MODE" != finish ] || result false other
    printf '%b%s%b %s\n' "$R" "$(t 'It stopped. Details in' 'Se cortó. El detalle está en')" "$O" "$LOG" >&2
  fi
}

ask() { # inglés español [no] → 0 si dijo que sí. Con «no», solo si lo escribe.
  [ "$YES" = 0 ] || return 0
  # La entrada es este mismo programa: se pregunta por la terminal.
  if ! (: < /dev/tty) 2>/dev/null; then
    fail tty "There is no terminal to ask you. Run it again with --yes if you agree." "No hay una terminal donde preguntarte. Ejecutalo de nuevo con --yes si estás de acuerdo."
  fi
  printf '%b%s%b ' "$B" "$(t "$1" "$2")" "$O" > /dev/tty
  read -r a < /dev/tty || a=n
  case "$a" in [yYsS]*) return 0 ;; "") [ "${3:-}" != no ] ;; *) return 1 ;; esac
}

valid() { printf '%s' "$1" | grep -Eq '^[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}$'; }

get() { # dirección archivo
  # Sin --retry: con esa opción, el curl de macOS termina con 0 aunque no haya bajado nada.
  for n in 1 2 3; do
    rm -f "$2"
    if curl --proto '=https' --tlsv1.2 -fsSL -o "$2" "$1" 2>> "$LOG" && [ -s "$2" ]; then return 0; fi
    sleep "$n"
  done
  fail offline "Could not download $1. Check your connection." "No se pudo bajar $1. Fijate si hay conexión."
}

check_sum() { # archivo suma
  [ -n "$2" ] && [ "$(shasum -a 256 "$1" | cut -d' ' -f1)" = "$2" ] || { rm -f "$1"; fail sum "$1 is not the file that was published. I deleted it." "$1 no es el archivo que se publicó. Lo borré."; }
}

# --- Herramientas -----------------------------------------------------------

paths() {
  # Las que ya se usaron, las propias, y donde suelen estar: la app no hereda el PATH de la terminal.
  saved="$(cat "$DATA/tools.path" 2>/dev/null || true)"
  PATH="${saved:+$saved:}$PATH:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/opt/homebrew/opt/rustup/bin:$HOME/.volta/bin"
  if [ -x "$TOOLS/node/bin/node" ]; then PATH="$TOOLS/node/bin:$PATH"; fi
  if [ -x "$TOOLS/cargo/bin/cargo" ]; then own_rust; fi
  export PATH
}

own_rust() {
  export CARGO_HOME="$TOOLS/cargo" RUSTUP_HOME="$TOOLS/rustup"
  PATH="$TOOLS/cargo/bin:$PATH"
}

has_xcode() { xcode-select -p >/dev/null 2>&1 && xcrun --find clang >/dev/null 2>&1 && xcrun --sdk macosx --show-sdk-path >/dev/null 2>&1; }
has_rust() {
  command -v cargo >/dev/null 2>&1 || return 1
  v="$(rustc --version 2>/dev/null | sed -n 's/^rustc 1\.\([0-9]*\)\..*/\1/p')"
  [ -n "$v" ] && [ "$v" -ge "$MIN_RUST" ]
}
has_node() {
  command -v npm >/dev/null 2>&1 || return 1
  # Vite pide 20.19 o más, o 22.12 o más.
  node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||(a===22&&b>=12)||(a===20&&b>=19)?0:1)' >/dev/null 2>&1
}

tools() {
  paths
  X=1 RS=1 N=1
  has_xcode || X=0
  has_rust || RS=0
  has_node || N=0
  if [ "$X$RS$N" != 111 ]; then
    [ "$MODE" != prepare ] || fail tools "Build tools are missing" "Faltan herramientas"
    say "\nTo build Benteveo on this Mac you still need:" "\nPara armar Benteveo en esta Mac falta:"
    [ "$X" = 1 ] || say "  · Apple’s Command Line Tools. macOS opens its own window to install them." "  · Las herramientas de línea de comandos de Apple. macOS abre su propia ventana para instalarlas."
    [ "$RS" = 1 ] || say "  · Rust, from rust-lang.org. About 100 MB to download." "  · Rust, de rust-lang.org. Unos 100 MB de descarga."
    [ "$N" = 1 ] || say "  · Node $NODE_MAJOR, from nodejs.org. About 50 MB to download." "  · Node $NODE_MAJOR, de nodejs.org. Unos 50 MB de descarga."
    [ "$RS$N" = 11 ] || say "${D}Rust and Node go in $TOOLS, only for Benteveo. They don’t change your terminal.${O}" "${D}Rust y Node van en $TOOLS, solo para Benteveo. No cambian tu terminal.${O}"
    ask "Download and install that? [Y/n]" "¿Bajo e instalo eso? [S/n]" || fail no "Nothing was installed." "No se instaló nada."
    [ "$X" = 1 ] || get_xcode
    [ "$RS" = 1 ] || get_rust
    [ "$N" = 1 ] || get_node
  fi
  mkdir -p "$DATA"
  printf '%s:%s' "$(dirname "$(command -v cargo)")" "$(dirname "$(command -v node)")" > "$DATA/tools.path"
}

get_xcode() {
  xcode-select --install >/dev/null 2>&1 || true
  say "Waiting for Apple’s window to finish…" "Espero a que termine la ventana de Apple…"
  i=0
  until has_xcode; do
    i=$((i + 1))
    [ $i -lt 720 ] || fail xcode "Apple’s tools are not installed yet. Run this again when they are." "Las herramientas de Apple todavía no están. Ejecutá esto de nuevo cuando terminen."
    sleep 5
  done
}

get_rust() {
  say "Rust…" "Rust…"
  mkdir -p "$TOOLS"
  u="https://static.rust-lang.org/rustup/dist/$CPU-apple-darwin/rustup-init"
  get "$u" "$TOOLS/rustup-init"
  get "$u.sha256" "$TOOLS/rustup-init.sha256"
  check_sum "$TOOLS/rustup-init" "$(cut -d' ' -f1 < "$TOOLS/rustup-init.sha256")"
  chmod +x "$TOOLS/rustup-init"
  own_rust
  "$TOOLS/rustup-init" -y --no-modify-path --profile minimal --default-toolchain stable >> "$LOG" 2>&1 || fail rust "Rust could not be installed. Details in $LOG" "No se pudo instalar Rust. El detalle está en $LOG"
  rm -f "$TOOLS/rustup-init" "$TOOLS/rustup-init.sha256"
  export PATH
}

get_node() {
  say "Node…" "Node…"
  mkdir -p "$TOOLS"
  [ "$CPU" = aarch64 ] && a=arm64 || a=x64
  base="https://nodejs.org/dist/latest-v$NODE_MAJOR.x"
  get "$base/SHASUMS256.txt" "$TOOLS/node.sums"
  f="$(sed -n "s/^[0-9a-f]*  \(node-v[0-9.]*-darwin-$a\.tar\.gz\)$/\1/p" "$TOOLS/node.sums" | head -1)"
  [ -n "$f" ] || fail offline "nodejs.org answered something else" "nodejs.org contestó otra cosa"
  get "$base/$f" "$TOOLS/node.tar.gz"
  check_sum "$TOOLS/node.tar.gz" "$(sed -n "s/^\([0-9a-f]*\)  $f$/\1/p" "$TOOLS/node.sums")"
  rm -rf "$TOOLS/node" && mkdir -p "$TOOLS/node"
  tar -xzf "$TOOLS/node.tar.gz" -C "$TOOLS/node" --strip-components 1
  rm -f "$TOOLS/node.tar.gz" "$TOOLS/node.sums"
  PATH="$TOOLS/node/bin:$PATH"
  export PATH
}

# --- Armar ------------------------------------------------------------------

latest() {
  u="$(curl --proto '=https' -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest" 2>/dev/null)" || fail offline "Could not reach GitHub, or there is no published version yet." "No se pudo llegar a GitHub, o todavía no hay una versión publicada."
  VERSION="${u##*/v}"
  valid "$VERSION" || fail none "No version has been published yet." "Todavía no hay versiones publicadas."
}

lock() {
  mkdir -p "$WORK"
  if ! mkdir "$WORK/lock" 2>/dev/null; then
    p="$(cat "$WORK/lock/pid" 2>/dev/null || echo 0)"
    if [ "$p" != 0 ] && kill -0 "$p" 2>/dev/null; then fail twice "Benteveo is already being installed." "Ya se está instalando Benteveo."; fi
    rm -rf "$WORK/lock" && mkdir "$WORK/lock"
  fi
  LOCKED=1
  echo $$ > "$WORK/lock/pid"
  : > "$LOG"
}

space() {
  free="$(df -g "$HOME" | awk 'NR==2 {print $4}')"
  [ "$free" -ge "$SPACE_GB" ] || fail "space $SPACE_GB" "There is not enough free space: about $SPACE_GB GB are needed for a while." "No alcanza el espacio libre: hacen falta unos $SPACE_GB GB por un rato."
}

download() {
  tell get
  rm -rf "$WORK/src" && mkdir -p "$WORK/src"
  say "Downloading version ${VERSION}…" "Bajo la versión ${VERSION}…"
  get "https://github.com/$REPO/archive/refs/tags/v$VERSION.tar.gz" "$WORK/src.tar.gz"
  tar -xzf "$WORK/src.tar.gz" -C "$WORK/src" --strip-components 1 2>> "$LOG" || fail offline "The download arrived incomplete. Try again." "La descarga llegó incompleta. Probá de nuevo."
  rm -f "$WORK/src.tar.gz"
  [ "$(sed -n 's/^version = "\(.*\)"/\1/p' "$WORK/src/Cargo.toml" | head -1)" = "$VERSION" ] || fail version "The download is not version $VERSION." "Lo que se bajó no es la versión $VERSION."
}

meter() { # Cuenta lo que ya compiló: Rust no dice cuánto le falta.
  total="$(cd "$WORK/src" && cargo tree --locked --workspace -e normal,build --prefix none 2>/dev/null | cut -d' ' -f1,2 | sort -u | wc -l | tr -d ' ')"
  [ "${total:-0}" -gt 0 ] || total=400
  last=-1
  while :; do
    n="$(grep -c '^ *Compiling ' "$LOG" 2>/dev/null || true)"
    p=$((n * 97 / total))
    [ $p -le 97 ] || p=97
    if [ $p != $last ]; then
      last=$p
      tell "build $p"
      [ "$MODE" = prepare ] || [ ! -t 1 ] || printf '\r%s %s %%  ' "$(t 'Building on this Mac. The first time takes a few minutes:' 'Armo la app en esta Mac. La primera vez tarda unos minutos:')" "$p"
    fi
    sleep 1
  done
}

build() {
  rm -rf "$WORK/ready"
  cd "$WORK/src/app"
  export CARGO_TARGET_DIR="$WORK/target" CI=true NO_COLOR=1 npm_config_cache="$WORK/npm"
  [ -t 1 ] || say "Building on this Mac. The first time takes a few minutes…" "Armo la app en esta Mac. La primera vez tarda unos minutos…"
  tell "build 0"
  npm ci --ignore-scripts --no-audit --no-fund >> "$LOG" 2>&1 || broke
  meter &
  METER=$!
  ./node_modules/.bin/tauri build --bundles app -- --locked >> "$LOG" 2>&1 || broke
  kill "$METER" 2>/dev/null || true
  METER=""
  [ "$MODE" = prepare ] || [ ! -t 1 ] || printf '\r\033[K'
  tell "build 98"
  mkdir -p "$WORK/ready"
  ditto "$WORK/target/release/bundle/macos/Benteveo.app" "$WORK/ready/Benteveo.app"
  # Siempre la misma firma: así macOS no olvida los permisos al actualizar.
  /bin/bash "$WORK/src/scripts/signing.sh" "$WORK/ready/Benteveo.app" >> "$LOG" 2>&1 || broke
  [ "$("$WORK/ready/Benteveo.app/Contents/MacOS/benteveo" --version 2>> "$LOG")" = "$VERSION" ] || broke
  cp "$WORK/src/install.sh" "$WORK/ready/install.sh"
  printf '%s' "$VERSION" > "$WORK/ready/version"
  # Lo que queda ocupa poco; la próxima vez se arma de nuevo.
  cd /
  rm -rf "$WORK/src" "$WORK/target" "$WORK/npm"
}

broke() {
  cd /
  [ "$MODE" = prepare ] || printf '\n'
  tail -n 15 "$LOG" >&2
  fail build "It could not be built. The whole detail is in $LOG" "No se pudo armar. El detalle completo está en $LOG"
}

# --- Instalar ---------------------------------------------------------------

place() {
  if [ -n "${BENTEVEO_DEST:-}" ]; then DIR="$BENTEVEO_DEST"
  elif [ -d "$HOME/Applications/Benteveo.app" ] && [ ! -d /Applications/Benteveo.app ]; then DIR="$HOME/Applications"
  elif [ -w /Applications ]; then DIR=/Applications
  else DIR="$HOME/Applications"; fi
  mkdir -p "$DIR"
  APP="$DIR/Benteveo.app"
  if [ -e "$APP" ] && [ "$(defaults read "$APP/Contents/Info" CFBundleIdentifier 2>/dev/null)" != app.benteveo ]; then
    fail other_app "There is another app in $APP. I will not touch it." "En $APP hay otra app. No la toco."
  fi
}

running() { pgrep -f "^$APP/Contents/MacOS/benteveo" >/dev/null 2>&1; }

launch() {
  if [ -n "${BENTEVEO_HOME:-}" ]; then open -n --env "BENTEVEO_HOME=$BENTEVEO_HOME" "$APP" >> "$LOG" 2>&1 || true
  else open "$APP" >> "$LOG" 2>&1 || true; fi
}

swap() {
  [ -d "$WORK/ready/Benteveo.app" ] && VERSION="$(cat "$WORK/ready/version")" || fail none "There is nothing ready to install." "No hay nada listo para instalar."
  place
  new="$DIR/.Benteveo.new.app" old="$DIR/.Benteveo.old.app"
  rm -rf "$new" "$old"
  ditto "$WORK/ready/Benteveo.app" "$new" 2>> "$LOG" || { rm -rf "$new"; fail swap "Could not write in $DIR." "No se pudo escribir en $DIR."; }
  codesign --verify --strict "$new" >> "$LOG" 2>&1 || { rm -rf "$new"; fail build "The new copy is damaged." "La copia nueva está dañada."; }
  # Primero que se cierre sola; si no, se la cierra.
  i=0
  while [ -n "$WAIT_PID" ] && kill -0 "$WAIT_PID" 2>/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
  if running; then
    pkill -f "^$APP/Contents/MacOS/benteveo" 2>/dev/null || true
    i=0
    while running && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
  fi
  if [ -d "$APP" ] && ! mv "$APP" "$old" 2>> "$LOG"; then
    rm -rf "$new"
    [ "$MODE" != finish ] || { result false swap; launch; }
    fail swap "macOS did not let me replace $APP. Allow it in System Settings, Privacy & Security, App Management." "macOS no me dejó reemplazar $APP. Permitilo en Ajustes, Privacidad y seguridad, Gestión de apps."
  fi
  if ! mv "$new" "$APP" 2>> "$LOG"; then
    [ ! -d "$old" ] || mv "$old" "$APP"
    [ "$MODE" != finish ] || { result false swap; launch; }
    fail swap "Could not put the new version in place." "No se pudo poner la versión nueva en su lugar."
  fi
  [ "$MODE" != finish ] || result true
  [ -n "${BENTEVEO_NO_OPEN:-}" ] || { launch; alive; }
  rm -rf "$old" "$WORK/ready"
}

alive() { # Si la nueva no se queda abierta, vuelve la anterior.
  i=0
  until running || [ $i -ge 100 ]; do sleep 0.1; i=$((i + 1)); done
  sleep 2
  running && return 0
  [ -d "$old" ] || fail start "It was installed, but it does not open." "Se instaló, pero no abre."
  rm -rf "$APP" && mv "$old" "$APP"
  [ "$MODE" != finish ] || result false start
  launch
  fail start "The new version did not open. I put the previous one back." "La versión nueva no abrió. Volví a poner la anterior."
}

uninstall() {
  place
  if [ -d "$APP" ]; then
    ask "Remove Benteveo from $DIR? [Y/n]" "¿Saco Benteveo de $DIR? [S/n]" || fail no "Nothing was removed." "No se sacó nada."
    pkill -f "^$APP/Contents/MacOS/benteveo" 2>/dev/null || true
    rm -rf "$APP"
  fi
  rm -rf "$WORK" "$TOOLS"
  if [ "$ALL" = 1 ]; then
    ask "Also delete your preferences, memory and log? This cannot be undone. [y/N]" "¿Borro también tus preferencias, la memoria y el registro? No se puede deshacer. [s/N]" no && rm -rf "$DATA"
  else
    say "Your preferences and memory are still in $DATA" "Tus preferencias y tu memoria siguen en $DATA"
  fi
  # shellcheck disable=SC1111
  say "Done. Any keys you added stay in the macOS keychain, under “Benteveo”." "Listo. Las claves que hayas agregado quedan en el llavero de macOS, con el nombre «Benteveo»."
}

main() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --yes | -y) YES=1 ;;
      --version) shift; VERSION="${1:-}"; valid "$VERSION" || { echo "--version 0.1.0" >&2; exit 2; } ;;
      --prepare) MODE=prepare ;;
      --finish) MODE=finish ;;
      --wait-pid) shift; WAIT_PID="$(printf '%s' "${1:-}" | tr -cd '0-9')" ;;
      --uninstall) MODE=uninstall ;;
      --all) ALL=1 ;;
      *) echo "Benteveo: ? $1" >&2; exit 2 ;;
    esac
    shift
  done
  [ "$(uname -s)" = Darwin ] || fail mac "Benteveo only runs on macOS for now." "Por ahora Benteveo anda solo en macOS."
  [ "$(id -u)" != 0 ] || fail root "Run it without sudo." "Ejecutalo sin sudo."
  [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 14 ] || fail mac "Benteveo needs macOS 14 or later." "Benteveo necesita macOS 14 o más nuevo."
  [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] && CPU=aarch64 || CPU=x86_64
  trap cleanup EXIT
  trap 'exit 130' INT TERM HUP
  [ "$MODE" != uninstall ] || { uninstall; STEP=end; exit 0; }
  lock
  if [ "$MODE" = finish ]; then swap; STEP=end; exit 0; fi
  say "\n${Y} Benteveo ${O}\n" "\n${Y} Benteveo ${O}\n"
  [ -n "$VERSION" ] || latest
  space
  [ "$MODE" = prepare ] || place
  tools
  download
  build
  if [ "$MODE" = prepare ]; then tell ready; STEP=end; exit 0; fi
  swap
  STEP=end
  say "Done: Benteveo $VERSION is in $DIR. Look for it in the menu bar." "Listo: Benteveo $VERSION está en $DIR. Buscalo en la barra de menú."
}

# Todo adentro de una función: si la descarga se corta, no se ejecuta nada.
main "$@"
# fin
