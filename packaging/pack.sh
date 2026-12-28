#!/bin/sh
# Puts everything that an installed SalmOS on Linux needs in one archive:
#
#   packaging/pack.sh target/release/salmos downloads/salmos-linux-x86_64.tar.gz
#
# Before it, `cargo about` collects the licenses of the code of others: see the workflow Downloads.

set -eu

program=$1
archive=$2
root=$(dirname "$0")/..

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/salmos" "$work/salmos/licenses"
cp "$program" "$work/salmos/salmos"
cp -R "$root/apps" "$root/LICENSE" "$root/install.sh" "$work/salmos"
cp "$root/packaging/salmos.svg" "$root/packaging/salmos.desktop" "$work/salmos"
cp "$root"/crates/os-look/licenses/* "$root/target/THIRD-PARTY.txt" "$work/salmos/licenses"
cp -R "$root/crates/os-adapters/dictionaries/licenses" "$work/salmos/licenses/dictionaries"

mkdir -p "$(dirname "$archive")"
tar -czf "$archive" --owner=0 --group=0 -C "$work" salmos
