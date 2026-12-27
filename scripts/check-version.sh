#!/bin/sh
# La versión sale de Cargo.toml. Falla si algún otro lugar dice otra cosa.
set -eu
cd "$(dirname "$0")/.."
V="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
echo "$V" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || { echo "Cargo.toml: «${V}» no es una versión como 1.2.3" >&2; exit 1; }
BAD=0
is() { # dónde qué
  [ "$2" = "$V" ] || { echo "$1 dice «$2» y Cargo.toml dice «${V}»" >&2; BAD=1; }
}
is app/package.json "$(node -p 'require("./app/package.json").version')"
is app/package-lock.json "$(node -p 'require("./app/package-lock.json").version')"
is "app/package-lock.json, packages" "$(node -p 'require("./app/package-lock.json").packages[""].version')"
is app/src-tauri/tauri.conf.json "$(node -p 'require("./app/src-tauri/tauri.conf.json").version')"
for c in $(sed -n 's/^name = "\(benteveo[^"]*\)"/\1/p' crates/*/Cargo.toml app/src-tauri/Cargo.toml); do
  is "Cargo.lock, $c" "$(awk -v n="name = \"$c\"" '$0 == n { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)"
done
is "CHANGELOG.md, la primera entrada" "$(sed -n 's/^## \[\([0-9.]*\)\] - [0-9]\{4\}-[0-9][0-9]-[0-9][0-9]$/\1/p' CHANGELOG.md | head -1)"
[ "$BAD" = 0 ] || exit 1
echo "$V"
