#!/bin/sh
# Installs, updates and removes SalmOS in a home folder that is deleted afterwards:
#
#   packaging/test-install.sh downloads/salmos-linux-x86_64.tar.gz

set -eu

archive=$(realpath "$1")
script=$(realpath "$(dirname "$0")/../install.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/a home" SALMOS_FROM="$work/releases"
unset XDG_DATA_HOME XDG_CONFIG_HOME
mkdir "$HOME"
name=$(basename "$archive")

# release FOLDER [TEXT]: a release with our archive. With a text it is another archive that works too.
release() {
    mkdir -p "$SALMOS_FROM/$1" "$work/unpacked"
    tar -xzf "$archive" -C "$work/unpacked"
    printf '%s' "${2:-}" >>"$work/unpacked/salmos/LICENSE"
    tar -czf "$SALMOS_FROM/$1/$name" -C "$work/unpacked" salmos
    (cd "$SALMOS_FROM/$1" && sha256sum "$name" >SHA256SUMS)
    rm -rf "$work/unpacked"
}
release download/rolling
cd "$work"

check() {
    echo "- $1"
    shift
    "$@" || { echo "  FAILED: $*"; exit 1; }
}
desk() {
    "$HOME/.local/bin/salmos" --headless --keys "$work/keys.json" "$@"
}
refuses() {
    ! sh "$script" "$@" 2>"$work/error"
}

has_text() {
    grep -q "$1" "$HOME/.local/lib/salmos/LICENSE"
}

# As a person does it: the script comes through stdin.
sh <"$script"
check "the bundled apps are there" desk --run 'open calculator' --run 'type notes body my words'
check "the workspace is in the home folder" test -f "$HOME/SalmOS/notes/Welcome.txt"
check "so is the data" test -f "$HOME/.local/share/salmos/salmos.db"
check "nothing is in the folder where it was started" test ! -e "$work/workspace"
check "the entry in the menu starts it" \
    grep -qx "Exec=\"$HOME/.local/lib/salmos/salmos\"" "$HOME/.local/share/applications/salmos.desktop"
if command -v desktop-file-validate >/dev/null; then
    check "the entry is valid" desktop-file-validate "$HOME/.local/share/applications/salmos.desktop"
fi

mkdir "$HOME/.local/share/salmos/apps"
echo 'app = { title = "Mine" }
function init() return {} end
function update(m) return m end
function view() return Window("Mine", { Text("my own app") }) end' >"$HOME/.local/share/salmos/apps/mine.lua"
sh "$script" >"$work/said"
check "the newest build is not downloaded again" grep -q "nothing to do" "$work/said"
release latest/download "the newest"
release download/v9.1.0 "the old one"
"$HOME/.local/bin/salmos" update >/dev/null
check "an update gets the newest version" has_text "the newest"
"$HOME/.local/bin/salmos" update v9.1.0 >/dev/null
check "or the one that you name" has_text "the old one"
check "a version that is not there is refused" refuses --version 9.9.9
check "and the reason is said" grep -q "can't find SalmOS 9.9.9" "$work/error"
check "an update keeps what was written" desk --run 'assert my words'
check "an update keeps the person's own apps" desk --run 'open mine' --run 'assert my own app'

echo "damaged" >>"$SALMOS_FROM/latest/download/$name"
check "a damaged download is refused" refuses
check "and the reason is said" grep -q checksum "$work/error"
check "and the old program still works" desk --run tree >/dev/null
check "and it is all there" has_text "the old one"
check "and nothing is left over" test "$(ls "$HOME/.local/lib")" = salmos

# In a terminal it asks. The answers are for the PATH, the libraries that may be missing, and more.
if command -v script >/dev/null; then
    rm -rf "$HOME/.local/lib/salmos"
    release latest/download
    printf '\nn\nn\n' | env -u DISPLAY -u WAYLAND_DISPLAY SHELL=/bin/bash TERM=xterm \
        script -qec "sh '$script'" /dev/null
    check "it adds the program to the PATH after a yes" grep -qF "$HOME/.local/bin" "$HOME/.bashrc"
fi

sh "$HOME/.local/lib/salmos/install.sh" --uninstall
check "the program is gone" test ! -e "$HOME/.local/lib/salmos" -a ! -L "$HOME/.local/bin/salmos"
check "the entry in the menu is gone" test ! -e "$HOME/.local/share/applications/salmos.desktop"
check "the person's files are not" test -f "$HOME/SalmOS/notes/Welcome.txt"
