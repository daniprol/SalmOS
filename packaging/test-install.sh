#!/bin/sh
# Installs, updates and removes SalmOS in a home folder that is deleted afterwards:
#
#   packaging/test-install.sh downloads/salmos-linux-x86_64.tar.gz

set -eu

archive=$(realpath "$1")
script=$(realpath "$(dirname "$0")/../install.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/a home" SALMOS_FROM="$work/downloads"
unset XDG_DATA_HOME XDG_CONFIG_HOME
mkdir "$HOME" "$SALMOS_FROM"
cp "$archive" "$SALMOS_FROM"
(cd "$SALMOS_FROM" && sha256sum -- *.tar.gz >SHA256SUMS)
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

sh "$script"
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
sh "$script" >/dev/null
check "an update keeps what was written" desk --run 'assert my words'
check "an update keeps the person's own apps" desk --run 'open mine' --run 'assert my own app'

echo "damaged" >>"$SALMOS_FROM/$(basename "$archive")"
check "a damaged download is refused" refuses
check "and the reason is said" grep -q checksum "$work/error"
check "and the old program still works" desk --run tree >/dev/null
check "and nothing is left over" test "$(ls "$HOME/.local/lib")" = salmos

sh "$HOME/.local/lib/salmos/install.sh" --uninstall
check "the program is gone" test ! -e "$HOME/.local/lib/salmos" -a ! -L "$HOME/.local/bin/salmos"
check "the entry in the menu is gone" test ! -e "$HOME/.local/share/applications/salmos.desktop"
check "the person's files are not" test -f "$HOME/SalmOS/notes/Welcome.txt"
