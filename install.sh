#!/bin/sh
# Installs SalmOS for you alone, without admin rights, beside everything that you have:
#
#   curl -fsSL https://raw.githubusercontent.com/daniprol/salmos/main/install.sh | sh
#
# The same command updates it, and so does `salmos update`. For more, add ` -s -- ` and an option:
#
#   --version 0.2.0   this version, and not the newest one
#   --no-questions    ask nothing. It also asks nothing when there is no terminal
#   --uninstall       remove it
#
#   ~/.local/lib/salmos         the program
#   ~/.local/bin/salmos         a link to it, for the terminal
#   ~/.local/share/applications an entry in the menu, and its icon in ~/.local/share/icons
#
# Your own files are in ~/SalmOS and ~/.local/share/salmos. This script never touches them. It does more,
# such as a change of your PATH, only when you say yes to it.
# To download from another place, such as a folder of your own, set SALMOS_FROM.

set -eu

releases=${SALMOS_FROM:-https://github.com/daniprol/salmos/releases}
data=${XDG_DATA_HOME:-$HOME/.local/share}
program=$HOME/.local/lib/salmos
link=$HOME/.local/bin/salmos
entry=$data/applications/salmos.desktop
icon=$data/icons/hicolor/scalable/apps/salmos.svg

wanted=
asks=yes
salmon='' white='' bold='' dim='' plain='' tick='-'
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
    salmon=$(printf '\033[38;5;209m') white=$(printf '\033[97m') bold=$(printf '\033[1m')
    dim=$(printf '\033[2m') plain=$(printf '\033[0m')
fi
case ${LC_ALL:-${LC_CTYPE:-${LANG:-}}} in
    *UTF-8* | *utf-8* | *UTF8* | *utf8*) tick='✓' ;;
esac

fail() {
    printf 'salmos: %s\n' "$*" >&2
    exit 1
}

has() {
    command -v "$1" >/dev/null 2>&1
}

done_with() {
    printf '  %s%s%s %s\n' "$salmon" "$tick" "$plain" "$*"
}

# A path as people write it.
short() {
    case $1 in
        "$HOME"/*) echo "~${1#"$HOME"}" ;;
        *) echo "$1" ;;
    esac
}

can_ask() {
    # The script itself can come through stdin, so the answers come from the terminal.
    [ "$asks" = yes ] && [ -t 1 ] && (: </dev/tty) 2>/dev/null
}

# ask QUESTION. Enter means yes. When nobody can answer it means no.
ask() {
    can_ask || return 1
    printf '\n  %s?%s %s %s[Y/n]%s ' "$salmon" "$plain" "$1" "$dim" "$plain"
    read -r answer </dev/tty || return 1
    case $answer in
        '' | [Yy]*) ;;
        *) return 1 ;;
    esac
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

# download ADDRESS FILE. It draws a bar for a large file, when somebody can see it.
download() {
    case $1 in
        /*) cp "$1" "$2" 2>/dev/null ;;
        *)
            if has curl; then
                bar=-s
                if [ -t 2 ] && [ -n "$salmon" ] && [ "${2%.tar.gz}" != "$2" ]; then bar=--progress-bar; fi
                curl -fL "$bar" --retry 3 -o "$2" "$1" || return 1
                # The line with the result takes the place of the bar.
                [ "$bar" = -s ] || printf '\033[1A\033[2K' >&2
            elif has wget; then
                wget -q -O "$2" "$1"
            else
                fail "this needs curl or wget"
            fi
            ;;
    esac
}

# Finds the release, and leaves its checksums in $new and its address in $from.
find_release() {
    if [ -n "$wanted" ]; then
        from=$releases/download/v$wanted
        download "$from/SHA256SUMS" "$new/SHA256SUMS" ||
            fail "can't find SalmOS $wanted. The versions are on $releases"
        return
    fi
    from=$releases/latest/download
    download "$from/SHA256SUMS" "$new/SHA256SUMS" && return
    # The first build has no number.
    from=$releases/download/rolling
    download "$from/SHA256SUMS" "$new/SHA256SUMS" ||
        fail "can't download from $releases. Is this computer online?"
}

install_salmos() {
    archive=$(archive_name)
    before=
    if [ -x "$program/salmos" ]; then
        before=$("$program/salmos" --version 2>/dev/null) || before='an older SalmOS'
        before=${before#salmos }
    fi
    about="A desktop where every window is live data. It goes into your home folder."
    [ -z "$before" ] || about="You have version $before. Looking for ${wanted:-the newest one}."
    printf '\n  %sSalmOS%s\n  %s%s%s\n\n' "$bold$salmon" "$plain" "$dim" "$about" "$plain"

    mkdir -p "$(dirname "$program")" "$(dirname "$link")" "$(dirname "$entry")" "$(dirname "$icon")"
    if [ -e "$link" ] && [ ! -L "$link" ]; then
        fail "$link is there already, and it is not from this script"
    fi
    # Next to the final place, so that moving it there is one step.
    new=$(mktemp -d "$program.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    trap 'exit 1' HUP INT TERM

    find_release
    checksum=$(grep " $archive\$" "$new/SHA256SUMS") || fail "this release has no $archive"
    if [ -n "$before" ] && [ "$(cat "$program/checksum" 2>/dev/null)" = "$checksum" ]; then
        done_with "That is the one you have. There is nothing to do"
        echo
        return
    fi
    replace_program
    ln -sfn "$program/salmos" "$link"
    cp "$program/salmos.svg" "$icon"
    # A menu doesn't always know ~/.local/bin.
    sed "s|^Exec=.*|Exec=\"$program/salmos\"|" "$program/salmos.desktop" >"$entry"
    if has update-desktop-database; then
        update-desktop-database -q "$(dirname "$entry")" || true
    fi
    [ -n "$before" ] || done_with "Added it to your menu"

    command=salmos later=
    case :$PATH: in
        *":$(dirname "$link"):"*) ;;
        *) add_to_path ;;
    esac
    add_missing_libraries
    say_goodbye
}

replace_program() {
    printf '  Downloading %s\n' "$archive"
    download "$from/$archive" "$new/$archive" || fail "can't download $from/$archive. Nothing was changed"
    [ -z "$salmon" ] || printf '\033[1A\033[2K'
    done_with "Downloaded $archive, $(($(wc -c <"$new/$archive") / 1000000)) MB"
    (cd "$new" && echo "$checksum" | sha256sum -c - >/dev/null 2>&1) ||
        fail "the download is damaged: its checksum is not the published one. Nothing was changed"
    done_with "Checked that it is the published file"
    tar -xzf "$new/$archive" -C "$new"
    version=$("$new/salmos/salmos" --version) ||
        fail "the program doesn't run here. It needs glibc 2.28 or newer. Nothing was changed"
    version=${version#salmos }
    echo "$checksum" >"$new/salmos/checksum"

    if [ -e "$program" ]; then
        mv "$program" "$new/old"
    fi
    if ! mv "$new/salmos" "$program"; then
        [ ! -e "$new/old" ] || mv "$new/old" "$program"
        fail "can't write to $program. Nothing was changed"
    fi
    if [ -n "$before" ] && [ "$before" != "$version" ]; then
        done_with "Changed SalmOS $before to $version"
    else
        done_with "Installed SalmOS $version in $(short "$program")"
    fi
}

add_to_path() {
    folder=$(dirname "$link")
    command=$(short "$link")
    line="export PATH=\"$folder:\$PATH\""
    case ${SHELL:-} in
        */bash) file=$HOME/.bashrc ;;
        */zsh) file=${ZDOTDIR:-$HOME}/.zshrc ;;
        */fish) file=${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/salmos.fish line="fish_add_path \"$folder\"" ;;
        *) return 0 ;;
    esac
    # It is there from an earlier time, and works in the next terminal.
    if grep -qsF "$line" "$file"; then return 0; fi
    if [ -z "$before" ] && ask "Add $(short "$folder") to your PATH in $(short "$file"), so that you can type \`salmos\`?"; then
        mkdir -p "$(dirname "$file")"
        printf '\n%s\n' "$line" >>"$file"
        done_with "Added it to your PATH"
        command=salmos later=' in a new terminal'
    fi
}

# Most desktops have these. The program looks for them when it opens its window.
add_missing_libraries() {
    missing=
    known=$(PATH=$PATH:/sbin:/usr/sbin ldconfig -p 2>/dev/null) || return 0
    for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6; do
        case $known in
            *"$library"*) ;;
            *) missing="$missing $library" ;;
        esac
    done
    [ -n "$missing" ] || return 0
    if has apt-get; then
        fix='apt-get install -y libxkbcommon0 libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6'
    elif has dnf; then
        fix='dnf install -y libxkbcommon libxkbcommon-x11 libX11-xcb libXcursor libXi'
    elif has pacman; then
        fix='pacman -S --needed --noconfirm libxkbcommon libxkbcommon-x11 libx11 libxcursor libxi'
    elif has zypper; then
        fix='zypper install -y libxkbcommon0 libxkbcommon-x11-0 libX11-xcb1 libXcursor1 libXi6'
    else
        fix=
    fi
    [ "$(id -u)" = 0 ] || fix=${fix:+sudo $fix}
    printf '\n  The window of SalmOS also needs these libraries:%s\n' "$missing"
    [ -n "$fix" ] || return 0
    printf '    %s\n' "$fix"
    if ask "Run this command now? It is the only thing that needs your password."; then
        if sh -c "$fix" </dev/tty; then
            missing=
            done_with "Installed the libraries"
        else
            printf '  That did not work. SalmOS is installed, but its window will not open yet.\n'
        fi
    fi
}

say_goodbye() {
    if [ -n "$salmon" ] && [ "$tick" = ✓ ]; then
        printf '%s\n' "$salmon" \
            "              ▄▄▄" \
            "          ▄██████" \
            "       ▄▄████████▄" \
            "    ▄█████████████▄   ▄██    $plain${bold}SalmOS $version is ready$plain$salmon" \
            "   ███ ██████████████████    $plain${dim}Every window is live data$plain$salmon" \
            "  ▀██████████████████████" \
            "    $white▀▀████████████▀$salmon   ▀██" \
            "       $white▀▀███████▀▀$plain"
    else
        printf '\n  SalmOS %s is ready\n' "$version"
    fi
    if [ -n "$before" ]; then
        printf '\n  If SalmOS is open now, close it and open it again.\n\n'
        return
    fi
    echo
    tell "Open it" "from your menu, or type $salmon$command$plain$later"
    tell "Try the agent" "$salmon$command --brain demo$plain"
    # The first build can't do it.
    if "$program/salmos" update --help >/dev/null 2>&1; then
        tell "Update it" "$salmon$command update$plain"
    fi
    tell "Your files" "$(short "$HOME/SalmOS")"
    has_browser || tell "Browser app" "needs a program that you don't have. Open it, and it helps you"
    if [ -z "$missing" ] && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] && ask "Open SalmOS now?"; then
        nohup "$program/salmos" </dev/null >/dev/null 2>&1 &
    fi
    echo
}

tell() {
    printf '  %-15s %s\n' "$1" "$2"
}

# The places are the ones where SalmOS looks: see crates/os-adapters/src/browser/launch.rs.
has_browser() {
    for name in chromium chromium-browser google-chrome google-chrome-stable chrome brave-browser \
        microsoft-edge microsoft-edge-stable; do
        if has "$name" || [ -e "/snap/bin/$name" ]; then return 0; fi
    done
    for name in org.chromium.Chromium com.google.Chrome com.brave.Browser com.microsoft.Edge; do
        for folder in /var/lib/flatpak "$HOME/.local/share/flatpak"; do
            if [ -e "$folder/exports/bin/$name" ]; then return 0; fi
        done
    done
    return 1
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
main() {
    job=install_salmos
    while [ $# -gt 0 ]; do
        case $1 in
            --version)
                [ $# -gt 1 ] || fail "--version needs a number, such as 0.2.0"
                wanted=${2#v}
                case $wanted in
                    latest) wanted= ;;
                    '' | *[!0-9a-zA-Z.-]*) fail "$2 is not a version. Write it like 0.2.0" ;;
                esac
                shift
                ;;
            --no-questions) asks=no ;;
            --uninstall) job=uninstall_salmos ;;
            *) fail "unknown option $1. There are --version, --no-questions and --uninstall" ;;
        esac
        shift
    done
    $job
}
main "$@"
