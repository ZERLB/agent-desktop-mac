#!/bin/sh
# Installs agent-desktop for Mac from the latest release: two programs, no compiler, no administrator password.
#
#   curl -fsSL https://raw.githubusercontent.com/ZERLB/agent-desktop-mac/main/zerlb/install.sh | sh
#
# Run it again to update. Two variables change what it does:
#   AGENT_DESKTOP_DIR      folder for the programs (default: ~/.local/bin)
#   AGENT_DESKTOP_VERSION  a release other than the latest, for example 1.4.1-mac.1

set -eu

REPO="https://github.com/ZERLB/agent-desktop-mac"
PACKAGE="agent-desktop-mac-arm64.tar.gz"
PROGRAMS="agent-desktop agent-desktop-macos-helper"

fail() {
    echo "install: $1" >&2
    exit 1
}

check_mac() {
    [ "$(uname -s)" = "Darwin" ] || fail "this build is for macOS. For Windows and Linux use the original: https://github.com/vercel-labs/agent-desktop"
    [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = "1" ] ||
        fail "the ready-made programs are for Apple silicon. On an Intel Mac, build them: $REPO#install"
}

download_base() {
    if [ -n "${AGENT_DESKTOP_BASE_URL:-}" ]; then
        echo "$AGENT_DESKTOP_BASE_URL"
    elif [ -n "${AGENT_DESKTOP_VERSION:-}" ]; then
        echo "$REPO/releases/download/$AGENT_DESKTOP_VERSION"
    else
        echo "$REPO/releases/latest/download"
    fi
}

download() {
    curl -fsSL --retry 3 -o "$2" "$1" || fail "could not download $1"
}

say_where_it_is() {
    installed="$1/agent-desktop"
    found="$(command -v agent-desktop 2>/dev/null || true)"
    if [ "$found" = "$installed" ]; then
        run="agent-desktop"
    elif [ -n "$found" ]; then
        run="$installed"
        echo "Another agent-desktop comes first in your PATH: $found"
        echo "Remove it, or put $1 before it in PATH."
    else
        run="$installed"
        echo "Add the folder to your PATH, for example: echo 'export PATH=\"$1:\$PATH\"' >> ~/.zshrc"
    fi
    echo "Next, give your terminal its macOS permissions: $run permissions --guide"
}

main() {
    check_mac
    folder="${AGENT_DESKTOP_DIR:-$HOME/.local/bin}"
    base="$(download_base)"
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM

    echo "Downloading $base/$PACKAGE"
    download "$base/$PACKAGE" "$work/$PACKAGE"
    download "$base/$PACKAGE.sha256" "$work/$PACKAGE.sha256"
    expected="$(cut -d ' ' -f 1 "$work/$PACKAGE.sha256")"
    received="$(shasum -a 256 "$work/$PACKAGE" | cut -d ' ' -f 1)"
    [ -n "$expected" ] && [ "$expected" = "$received" ] ||
        fail "the download does not match its checksum, so nothing was installed. Try again."

    mkdir "$work/programs"
    for program in $PROGRAMS; do
        tar -xzf "$work/$PACKAGE" -C "$work/programs" "$program" || fail "the package has no $program"
    done
    "$work/programs/agent-desktop" version >/dev/null || fail "the program does not run on this Mac, so nothing was installed"

    mkdir -p "$folder"
    folder="$(cd "$folder" && pwd)"
    for program in $PROGRAMS; do
        install -m 755 "$work/programs/$program" "$folder/.$program.new"
        mv -f "$folder/.$program.new" "$folder/$program"
    done
    echo "Installed $("$folder/agent-desktop" --version) in $folder"
    say_where_it_is "$folder"
}

main "$@"
