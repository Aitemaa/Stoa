#!/usr/bin/env bash
# Opens the real window on a screenless desktop and uses it with keys: test-stoa.sh <stoa> <pictures>
# Needs sway, grim, wtype and jq, and a throwaway $HOME, because it installs and removes Klio there.
set -euo pipefail

stoa="$(realpath "$1")"
mkdir -p "$2"
pictures="$(realpath "$2")"
klio="$HOME/.local/bin/klio"
record="$HOME/.local/share/stoa/installed.json"
# shellcheck source=scripts/desktop.sh
source "$(dirname "${BASH_SOURCE[0]}")/desktop.sh"

is_gone() { ! kill -0 "$pid" 2> /dev/null; }
klio_runs() { pgrep -x klio > /dev/null; }
klio_stopped() { ! klio_runs; }
has_catalog() { [ -s "$HOME/.local/state/stoa/catalog.v1" ]; }
klio_is() { [ "$(jq -r '.apps.klio.version // "none"' "$record" 2> /dev/null)" = "$1" ]; }
has_klio() { [ -x "$klio" ] && ! klio_is none; }
no_klio() { [ ! -e "$klio" ]; }
ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }

[ ! -e "$HOME/.local/bin" ] || die "$HOME is not empty"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share"
echo "First start: the app list loads by itself"
"$stoa" & pid=$!
wait_for "the window" is_shown
wait_for "the catalog" has_catalog
sleep 0.5
picture 1-first-run

echo "Enter installs the selected app"
keys Return
wait_for "Klio to be installed" has_klio
sleep 0.5
picture 2-installed

echo "Enter opens it, and U updates it after asking"
keys Return
wait_for "Klio to open" klio_runs
latest="$(jq -r .apps.klio.version "$record")"
sed -i "s/\"version\": *\"$latest\"/\"version\": \"0.0.1\"/" "$record"
klio_is 0.0.1 || die "the record was not changed"
wtype -s 30 -M ctrl -k r -m ctrl -s 60
sleep 2
picture 3-update
keys u
sleep 0.5
picture 4-question
klio_is 0.0.1 || die "Stoa updated a running app without asking"
keys Return
wait_for "the update" klio_is "$latest"
wait_for "Klio to open again" klio_runs

echo "Nothing happens while nothing is asked"
sleep 1
before="$(ticks)"
sleep 5
used=$(($(ticks) - before))
[ "$used" -eq 0 ] || die "used $used ticks of processor time while idle"
private="$(awk '/RssAnon/ {print $2}' "/proc/$pid/status")"
echo "idle, with $private KB of private memory"
[ "$private" -le 15360 ] || die "over 15 MB of private memory"

echo "Right opens the page of an app, and a question mark opens the help"
keys Right
sleep 0.5
picture 5-page
keys question
sleep 0.5
picture 6-help
keys Escape Escape

echo "Uninstalling works from the menu"
keys Tab Tab Tab Tab Return Up Return
sleep 0.5
picture 7-uninstall
has_klio || die "Stoa uninstalled without asking"
keys Return
wait_for "Klio to be gone" no_klio
wait_for "Klio to close" klio_stopped
sleep 0.5
picture 8-uninstalled

echo "Esc closes the window and leaves nothing running"
keys Escape
wait_for "Stoa to close" is_gone
wait "$pid" || die "Stoa ended with an error"
echo "All window checks passed."
