#!/usr/bin/env bash
# An installed Stoa updates itself: test-update.sh <old tarball> <folder with the new one> <pictures>
# Both are built with the test-catalog feature. Needs what test-stoa.sh needs.
set -euo pipefail

tarball="$(realpath "$1")"
STOA_TEST_CATALOG="$(realpath "$2")"
mkdir -p "$3"
pictures="$(realpath "$3")"
stoa="$HOME/.local/bin/stoa"
stoactl="$HOME/.local/bin/stoactl"
export STOA_TEST_CATALOG
# shellcheck source=scripts/desktop.sh
source "$(dirname "${BASH_SOURCE[0]}")/desktop.sh"

new_file="$(basename "$STOA_TEST_CATALOG"/stoa-*-linux-x64.tar.gz)"
new="$(cut -d- -f2 <<< "$new_file")"
unpacked="$(mktemp -d)"
tar -xzf "$tarball" -C "$unpacked" --strip-components=1
old="$("$unpacked/stoactl" --version | cut -d' ' -f2)"
[ "$old" != "$new" ] || die "both are version $old"

version_is() { [ "$("$stoa" --version)" = "stoa $1" ] && [ "$("$stoactl" --version)" = "stoactl $1" ]; }
runs_from() { [ "$(readlink "/proc/$pid/exe")" = "$1" ]; }
is_gone() { ! kill -0 "$pid" 2> /dev/null; }

echo "The install script puts Stoa $old in the home folder"
"$unpacked/install.sh"
version_is "$old" || die "the install script didn't install $old"
grep -qxF "Exec=\"$stoa\"" "$HOME/.local/share/applications/stoa.desktop" || die "the menu entry has no full path"

echo "The window updates Stoa and opens again as $new"
"$stoa" & pid=$!
wait_for "the window" is_shown
sleep 1
picture 1-available
keys Tab Tab Tab Return
wait_for "the update" version_is "$new"
wait_for "Stoa to start again" runs_from "$stoa"
wait_for "the new window" is_shown
sleep 1
picture 2-updated
keys Escape
wait_for "Stoa to close" is_gone

echo "A damaged download changes nothing"
"$unpacked/install.sh" > /dev/null
cp "$STOA_TEST_CATALOG/$new_file" "$unpacked/good"
printf 'x' | dd of="$STOA_TEST_CATALOG/$new_file" bs=1 seek=5000 conv=notrunc status=none
code=0
"$stoactl" update stoa --yes || code=$?
[ "$code" -eq 4 ] || die "a damaged update ended with $code"
version_is "$old" || die "a damaged update changed Stoa"
cp "$unpacked/good" "$STOA_TEST_CATALOG/$new_file"

echo "stoactl updates Stoa too, and can remove it"
"$stoactl" update stoa --yes
version_is "$new" || die "stoactl didn't update Stoa"
"$stoactl" list
"$stoactl" uninstall stoa --yes
[ ! -e "$stoa" ] && [ ! -e "$stoactl" ] || die "Stoa is still there"

echo "A copy that was only unpacked says it can't update itself"
code=0
"$unpacked/stoactl" update stoa --yes || code=$?
[ "$code" -eq 1 ] || die "updating an unpacked copy ended with $code"
"$unpacked/stoa" & pid=$!
wait_for "the window" is_shown
sleep 1
picture 3-unpacked
keys Escape
wait_for "Stoa to close" is_gone
echo "All update checks passed."
