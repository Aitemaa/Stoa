# Shared by the window tests: a screenless desktop, keys and pictures. Needs $pictures.
# shellcheck shell=bash disable=SC2154

die() {
    echo "FAILED: $1" >&2
    picture failed || true
    exit 1
}

picture() {
    grim "$pictures/$1.png"
}

wait_for() {
    local what="$1"
    shift
    for _ in $(seq 400); do
        if "$@"; then return; fi
        sleep 0.05
    done
    die "waited 20 seconds for $what"
}

keys() {
    for key in "$@"; do
        wtype -s 30 -k "$key" -s 60
    done
}

is_shown() { swaymsg -t get_tree | jq -e '.. | select(.app_id? == "stoa" and .visible)' > /dev/null; }

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
chmod 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
config="$(mktemp)"
echo 'output HEADLESS-1 resolution 1000x800
default_border none
for_window [app_id="stoa"] floating enable, resize set 880 695, move position 60 50
for_window [app_id="io.github.aitemaa.klio"] move scratchpad
for_window [app_id="klio"] move scratchpad
exec env > '"$XDG_RUNTIME_DIR"'/session' > "$config"
sway --unsupported-gpu -c "$config" > "$XDG_RUNTIME_DIR/sway.log" 2>&1 &
trap 'kill %1 2> /dev/null || true' EXIT
wait_for "the desktop" test -s "$XDG_RUNTIME_DIR/session"
WAYLAND_DISPLAY="$(sed -n 's/^WAYLAND_DISPLAY=//p' "$XDG_RUNTIME_DIR/session")"
SWAYSOCK="$(sed -n 's/^SWAYSOCK=//p' "$XDG_RUNTIME_DIR/session")"
export WAYLAND_DISPLAY SWAYSOCK
