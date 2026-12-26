#!/usr/bin/env bash
# Updates the SalmOS that is installed here to a build of our own, and looks if everything is still there. It
# is for a computer that nobody uses, such as the one of a CI job, also with Windows:
#
#   packaging/test-from-public.sh releases      # with the archives in releases/latest/download

set -euo pipefail

releases=$(realpath "$1")
salmos=$HOME/.local/bin/salmos
if command -v cygpath >/dev/null; then
    releases=$(cygpath -m "$releases")
    salmos=$(cygpath "$LOCALAPPDATA")/Programs/SalmOS/salmos.exe
fi
version=$(cat "$(dirname "$0")/public-version.txt")
(cd "$releases/latest/download" && sha256sum --text salmos-* >SHA256SUMS && echo "$version" >VERSION)

desk() {
    "$salmos" --headless --keys keys.json "$@"
}
windows() {
    desk --run tree | grep -o '^window #[^ ]*' | sort
}

"$salmos" --version
desk --run 'open notes' --run 'type notes body my words' --run 'open files' --run 'open terminal' \
    --run 'open settings' --run 'open calculator' >/dev/null
before=$(windows)
# 0.2.0 doesn't know --yes, and doesn't ask.
SALMOS_FROM=$releases "$salmos" update --yes || SALMOS_FROM=$releases "$salmos" update
built=$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml")
[[ $("$salmos" --version) == "salmos $built"* ]] || { echo "FAILED: it is not the new build"; exit 1; }
echo "- it is the new build"
desk --run 'assert my words' >/dev/null
echo "- the note is still there"
[ "$(windows)" = "$before" ] || { echo "FAILED: the windows are not the same: $(windows)"; exit 1; }
echo "- and so are the windows"
desk --run 'open notes' --run 'type notes body more words' --run 'assert more words' >/dev/null
echo "- and it can go on"
