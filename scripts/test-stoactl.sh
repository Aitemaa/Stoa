#!/usr/bin/env bash
# Runs stoactl against the live catalog and real releases: test-stoactl.sh <stoactl> <small-disk>
# Needs a throwaway $HOME, because it installs and removes every app there, except Stoa. The small
# disk is an empty folder on a disk of about 6 MB, too small to install Enki.
set -euo pipefail

stoactl="$(realpath "$1")"
small="$(realpath "$2")"
data="$HOME/.local/share/stoa/installed.json"

die() {
    echo "FAILED: $1" >&2
    exit 1
}

expect() {
    local wanted="$1" code=0
    shift
    "$@" || code=$?
    [ "$code" = "$wanted" ] || die "'$*' ended with $code, expected $wanted"
}

program_files() {
    find "$HOME/.local/bin" "$HOME/.local/share" -type f ! -name '*.cache' ! -path "$data" | sort
}

state() {
    "$stoactl" list --json | jq -r --arg id "$1" '.apps[] | select(.id == $id) | .state'
}

[ ! -e "$HOME/.local/bin" ] || die "$HOME is not empty"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share"

expect 0 "$stoactl" check
"$stoactl" list
apps="$("$stoactl" list --json | jq -r '.apps[].id | select(. != "stoa")')"

for app in $apps; do
    [ "$(state "$app")" = not-installed ] || die "$app should not be installed"
    expect 2 "$stoactl" update "$app" --yes
    expect 64 "$stoactl" install "$app" < /dev/null
    expect 0 "$stoactl" install "$app" --yes
    expect 2 "$stoactl" install "$app" --yes
    [ "$(state "$app")" = current ] || die "$app should be current"
    latest="$("$stoactl" list --json | jq -r --arg id "$app" '.apps[] | select(.id == $id) | .latest')"
    printed="$("$HOME/.local/bin/$app" --version)" || die "$app does not start"
    grep -qwF "$latest" <<< "$printed" || die "$app printed '$printed', expected $latest"
    mkdir -p "$HOME/.config/$app"
    echo mine > "$HOME/.config/$app/settings"
done
if grep -hE '^Exec=' "$HOME"/.local/share/applications/*.desktop | grep -vF "Exec=$HOME/.local/bin/"; then
    die "a menu entry has no full path"
fi
before="$(program_files)"

sed -i 's/"version": "[^"]*"/"version": "0.0.1"/' "$data"
expect 0 "$stoactl" update --all --yes
expect 2 "$stoactl" update --yes
[ "$(program_files)" = "$before" ] || die "updating changed the list of files"

exec 9< "$HOME/.local/state/stoa/lock"
flock 9
expect 1 "$stoactl" uninstall klio --yes
flock -u 9

for app in $apps; do
    expect 0 "$stoactl" uninstall "$app" --yes
    expect 2 "$stoactl" uninstall "$app" --yes
    [ "$(cat "$HOME/.config/$app/settings")" = mine ] || die "$app lost its settings"
done
[ -z "$(program_files)" ] || die "left behind: $(program_files)"

https_proxy=http://127.0.0.1:9 expect 3 "$stoactl" check
https_proxy=http://127.0.0.1:9 expect 3 "$stoactl" install klio --yes
https_proxy=http://127.0.0.1:9 expect 0 "$stoactl" list
[ -z "$(program_files)" ] || die "a failed download left behind: $(program_files)"

HOME="$small" expect 0 "$stoactl" check
HOME="$small" expect 1 "$stoactl" install enki --yes
[ -z "$(find "$small/.local/bin" "$small/.local/share" -type f)" ] || die "a full disk left files behind"
HOME="$small" expect 0 "$stoactl" install klio --yes

echo "PASSED: $(wc -w <<< "$apps") apps"
