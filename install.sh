#!/bin/sh
# Installs SalmOS for you alone, without admin rights, beside everything that you have:
#
#   curl -fsSL https://raw.githubusercontent.com/daniprol/salmos/main/install.sh | sh
#
# The same command updates it. To remove it, add ` -s -- --uninstall`.
#
#   ~/.local/lib/salmos         the program
#   ~/.local/bin/salmos         a link to it, for the terminal
#   ~/.local/share/applications an entry in the menu, and its icon in ~/.local/share/icons
#
# Your own files are in ~/SalmOS and ~/.local/share/salmos. This script never touches them.
# For another place to download from, such as a folder of your own, set SALMOS_FROM.

set -eu

from=${SALMOS_FROM:-https://github.com/daniprol/salmos/releases/download/rolling}
data=${XDG_DATA_HOME:-$HOME/.local/share}
program=$HOME/.local/lib/salmos
link=$HOME/.local/bin/salmos
entry=$data/applications/salmos.desktop
icon=$data/icons/hicolor/scalable/apps/salmos.svg

fail() {
    echo "salmos: $*" >&2
    exit 1
}

has() {
    command -v "$1" >/dev/null 2>&1
}

# The name of the download for this computer.
archive_name() {
    [ "$(uname -s)" = Linux ] ||
        fail "there is no download for $(uname -s) yet. Build it: https://github.com/daniprol/salmos"
    case $(uname -m) in
        x86_64 | amd64) echo salmos-linux-x86_64.tar.gz ;;
        aarch64 | arm64) echo salmos-linux-aarch64.tar.gz ;;
        *) fail "there is no download for the processor $(uname -m)" ;;
    esac
}

# download NAME FILE
download() {
    case $from in
        /*) cp "$from/$1" "$2" ;;
        *)
            if has curl; then
                curl -fsSL --retry 3 -o "$2" "$from/$1"
            elif has wget; then
                wget -q -O "$2" "$from/$1"
            else
                fail "this needs curl or wget"
            fi
            ;;
    esac || fail "can't download $from/$1"
}

install_salmos() {
    archive=$(archive_name)
    mkdir -p "$(dirname "$program")" "$(dirname "$link")" "$(dirname "$entry")" "$(dirname "$icon")"
    if [ -e "$link" ] && [ ! -L "$link" ]; then
        fail "$link is there already, and it is not from this script"
    fi

    # Next to the final place, so that moving it there is one step.
    new=$(mktemp -d "$program.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    trap 'exit 1' HUP INT TERM

    echo "Downloading $archive"
    download "$archive" "$new/$archive"
    download SHA256SUMS "$new/SHA256SUMS"
    (cd "$new" && grep " $archive\$" SHA256SUMS | sha256sum -c - >/dev/null 2>&1) ||
        fail "the download is damaged: its checksum is not the published one. Nothing was changed"
    tar -xzf "$new/$archive" -C "$new"
    "$new/salmos/salmos" --version >/dev/null ||
        fail "the program doesn't run here. It needs glibc 2.28 or newer. Nothing was changed"

    if [ -e "$program" ]; then
        mv "$program" "$new/old"
    fi
    if ! mv "$new/salmos" "$program"; then
        [ ! -e "$new/old" ] || mv "$new/old" "$program"
        fail "can't write to $program. Nothing was changed"
    fi
    ln -sfn "$program/salmos" "$link"
    cp "$program/salmos.svg" "$icon"
    # A menu doesn't always know ~/.local/bin.
    sed "s|^Exec=.*|Exec=\"$program/salmos\"|" "$program/salmos.desktop" >"$entry"
    if has update-desktop-database; then
        update-desktop-database -q "$(dirname "$entry")" || true
    fi

    echo "Installed $("$program/salmos" --version). Open SalmOS from the menu, or type: salmos"
    case :$PATH: in
        *":$(dirname "$link"):"*) ;;
        *) echo "For the terminal, add $(dirname "$link") to your PATH, or type: $link" ;;
    esac
    name_missing_libraries
}

# Most desktops have these. The program looks for them when it opens its window.
name_missing_libraries() {
    known=$(PATH=$PATH:/sbin:/usr/sbin ldconfig -p 2>/dev/null) || return 0
    missing=
    for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6; do
        case $known in
            *"$library"*) ;;
            *) missing="$missing $library" ;;
        esac
    done
    [ -n "$missing" ] || return 0
    echo
    echo "The window of SalmOS also needs these libraries:$missing"
    if has apt-get; then
        echo "  sudo apt install libxkbcommon0 libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6"
    elif has dnf; then
        echo "  sudo dnf install libxkbcommon libxkbcommon-x11 libX11-xcb libXcursor libXi"
    elif has pacman; then
        echo "  sudo pacman -S --needed libxkbcommon libxkbcommon-x11 libx11 libxcursor libxi"
    elif has zypper; then
        echo "  sudo zypper install libxkbcommon0 libxkbcommon-x11-0 libX11-xcb1 libXcursor1 libXi6"
    fi
}

uninstall_salmos() {
    rm -rf "$program"
    rm -f "$entry" "$icon"
    if [ -L "$link" ]; then
        rm -f "$link"
    fi
    echo "SalmOS is removed. Your files are still there:"
    for path in "$HOME/SalmOS" "$HOME/.SalmOS-trash" "$data/salmos" "${XDG_CONFIG_HOME:-$HOME/.config}/salmos"; do
        if [ -e "$path" ]; then
            echo "  $path"
        fi
    done
}

# At the end, so that half of a download does nothing.
case ${1:-} in
    '') install_salmos ;;
    --uninstall) uninstall_salmos ;;
    *) fail "unknown option $1. There is only --uninstall" ;;
esac
