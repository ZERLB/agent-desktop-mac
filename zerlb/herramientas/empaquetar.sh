#!/bin/sh
# Compila los dos programas y arma el paquete que se publica en una versión de GitHub.
# Uso: sh zerlb/herramientas/empaquetar.sh CARPETA_DE_SALIDA
# Deja agent-desktop-mac-arm64.tar.gz y su .sha256, los archivos que baja zerlb/install.sh.
#
# Un programa de Rust guarda las rutas de donde se compiló, con el nombre del usuario. Aquí se
# cambian por rutas neutras y el paquete no se arma si queda alguna. Compila aparte de la copia de
# trabajo (CARGO_TARGET_DIR, unos 2 GB) porque esas opciones obligan a compilar todo de nuevo.

set -eu
salida="${1:?Falta la carpeta de salida}"
cd "$(git rev-parse --show-toplevel)"
[ -z "$(git status --porcelain)" ] || { echo "Hay cambios sin guardar: el paquete tiene que salir de un commit." >&2; exit 1; }

raiz="$(pwd -P)"
separador="$(printf '\037')"
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build${separador}--remap-path-prefix=$raiz=/build/agent-desktop-mac"
export CARGO_ENCODED_RUSTFLAGS
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cargo-target/agent-desktop-publico}"
cargo build --locked --release -p agent-desktop --bin agent-desktop
cargo build --locked --release -p agent-desktop-macos --bin agent-desktop-macos-helper

armado="$(mktemp -d)"
trap 'rm -rf "$armado"' EXIT
for programa in agent-desktop agent-desktop-macos-helper; do
    cp "$CARGO_TARGET_DIR/release/$programa" "$armado/$programa"
    if LC_ALL=C grep -aq -e "$HOME" -e "$(id -un)/" "$armado/$programa"; then
        echo "$programa lleva dentro una ruta de este equipo: no se empaqueta." >&2
        exit 1
    fi
    codesign --verify --strict "$armado/$programa"
done
cp LICENSE "$armado/LICENSE"
git rev-parse HEAD > "$armado/COMMIT"

mkdir -p "$salida"
paquete="agent-desktop-mac-arm64.tar.gz"
COPYFILE_DISABLE=1 tar --no-xattrs --uid 0 --gid 0 --uname root --gname wheel -czf "$salida/$paquete" -C "$armado" \
    agent-desktop agent-desktop-macos-helper LICENSE COMMIT
(cd "$salida" && shasum -a 256 "$paquete" > "$paquete.sha256")
echo "Listo: $salida/$paquete ($(wc -c < "$salida/$paquete" | tr -d ' ') bytes) del commit $(git rev-parse --short HEAD)"
