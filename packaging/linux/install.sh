#!/usr/bin/env bash
# Installs Stoa Hub for the current user, without root. --uninstall removes it again.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin="${XDG_BIN_HOME:-$HOME/.local/bin}"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$share/applications/stoa.desktop"
icon="$share/icons/hicolor/scalable/apps/stoa.svg"

refresh_menus() {
    update-desktop-database -q "$share/applications" 2> /dev/null || true
    gtk-update-icon-cache -q -t -f "$share/icons/hicolor" 2> /dev/null || true
}

case "${1:-}" in
    "") ;;
    --uninstall)
        rm -f "$bin/stoa" "$bin/stoactl" "$entry" "$icon"
        refresh_menus
        echo "Stoa Hub is removed. The apps you installed with it stay."
        exit 0
        ;;
    *)
        echo "usage: install.sh [--uninstall]" >&2
        exit 64
        ;;
esac

mkdir -p "$bin"
for program in stoa stoactl; do
    install -m755 "$here/$program" "$bin/.$program.new"
    mv -f "$bin/.$program.new" "$bin/$program"
done
install -Dm644 "$here/assets/icon.svg" "$icon"
install -Dm644 "$here/packaging/linux/stoa.desktop" "$entry"
sed -i "s|^Exec=stoa$|Exec=\"$bin/stoa\"|" "$entry"
refresh_menus

echo "Stoa Hub is installed. Open it from your app menu, or run: $bin/stoa"
command -v curl > /dev/null || echo "Stoa needs curl to download apps. Please install it."
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "To use the stoactl command, add $bin to your PATH." ;;
esac
