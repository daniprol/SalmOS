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
# in_terminal ANSWERS COMMAND: runs it as in a terminal, where a person gives these answers.
in_terminal() {
    printf '%b' "$1" | env -u DISPLAY -u WAYLAND_DISPLAY SHELL=/bin/bash TERM=xterm script -qec "$2" /dev/null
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
echo 9.2.0 >"$SALMOS_FROM/latest/download/VERSION"
release download/v9.1.0 "the old one"
check "nothing is updated without a yes" refuses
check "and the reason is said" grep -q "update --yes" "$work/error"
check "and the program is the old one" eval '! has_text "the newest"'
if command -v script >/dev/null; then
    in_terminal 'n\n' "'$HOME/.local/bin/salmos' update" >"$work/said"
    check "it says which version there is" grep -q "Found SalmOS 9.2.0" "$work/said"
    check "a no changes nothing" eval '! has_text "the newest"'
    in_terminal 'y\n' "'$HOME/.local/bin/salmos' update" >/dev/null
    check "a yes updates it" has_text "the newest"
fi
"$HOME/.local/bin/salmos" update v9.1.0 --yes >/dev/null
check "it can get the version that you name" has_text "the old one"
"$HOME/.local/bin/salmos" update --yes >/dev/null
check "and the newest one" has_text "the newest"
"$HOME/.local/bin/salmos" update 9.1.0 --yes >/dev/null
check "a version that is not there is refused" refuses --version 9.9.9
check "and the reason is said" grep -q "can't find SalmOS 9.9.9" "$work/error"
check "an update keeps what was written" desk --run 'assert my words'
check "an update keeps the person's own apps" desk --run 'open mine' --run 'assert my own app'

echo "damaged" >>"$SALMOS_FROM/latest/download/$name"
check "a damaged download is refused" refuses --no-questions
check "and the reason is said" grep -q checksum "$work/error"
check "and the old program still works" desk --run tree >/dev/null
check "and it is all there" has_text "the old one"
check "and nothing is left over" test "$(ls "$HOME/.local/lib")" = salmos

program=$HOME/.local/lib/salmos
is_gone() {
    test ! -e "$program" -a ! -L "$HOME/.local/bin/salmos" -a ! -e "$HOME/.local/share/applications/salmos.desktop"
}
has_files() {
    test -f "$HOME/SalmOS/notes/Welcome.txt" -a -f "$HOME/.local/share/salmos/salmos.db"
}

mkfifo "$work/typed"
"$program/salmos" --headless --keys "$work/keys.json" <"$work/typed" >/dev/null &
exec 3>"$work/typed"
until [ "$(readlink "/proc/$!/exe")" = "$program/salmos" ]; do sleep 0.1; done
check "an open SalmOS is not removed" refuses --uninstall --delete-files
check "and the reason is said" grep -q "SalmOS is open" "$work/error"
check "and it is all there" has_files
exec 3>&-
wait

"$HOME/.local/bin/salmos" uninstall >"$work/said"
check "an uninstall removes the program" is_gone
check "and keeps the files when nobody can answer" has_files
check "and says where they are" grep -q "/SalmOS  " "$work/said"

# In a terminal it asks. The answers are for the PATH, the libraries that may be missing, and more.
release latest/download
if command -v script >/dev/null; then
    in_terminal '\nn\nn\n' "sh '$script'"
    check "it adds the program to the PATH after a yes" grep -qF "$HOME/.local/bin" "$HOME/.bashrc"
    mkdir -p "$HOME/.config/salmos" "$HOME/.SalmOS-trash" "$work/outside"
    echo '{"keys":{"openai":"sk-old"}}' >"$HOME/.config/salmos/keys.json"
    touch "$work/outside/mine"
    ln -s "$work/outside" "$HOME/SalmOS/link"
    for answers in '\n' '2\n\n' '2\nyes\n'; do
        in_terminal "$answers" "'$program/salmos' uninstall"
        check "it removes nothing without a clear answer" test -x "$program/salmos" -a -f "$HOME/.config/salmos/keys.json"
    done
    in_terminal '1\n' "'$program/salmos' uninstall"
    check "the first answer removes the program" is_gone
    check "and keeps the files" has_files
    sh "$script" >/dev/null
    in_terminal '2\ndelete\n' "'$program/salmos' uninstall"
else
    sh "$script" >/dev/null
    mkdir -p "$work/outside"
    touch "$work/outside/mine"
    "$program/salmos" uninstall --delete-files
fi
check "it can delete the files too" is_gone
check "all of them" test "$(cd "$HOME" && find . -iname '*salmos*')" = ""
check "but nothing that a link in them points to" test -f "$work/outside/mine"
sh "$script" --uninstall >"$work/said"
check "a second time there is nothing to do" grep -q "not on this computer" "$work/said"
