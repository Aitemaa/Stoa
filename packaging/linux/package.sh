#!/usr/bin/env bash
# Packs the built programs: package.sh <folder with stoa and stoactl> <output folder>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
programs="$1"
out="$2"
version="$("$programs/stoactl" --version | cut -d' ' -f2)"
name="stoa-$version-linux-x64"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

cd "$root"
for file in LICENSE THIRD-PARTY-LICENSES.txt assets/icon.svg packaging/linux/stoa.desktop packaging/niri/stoa.kdl; do
    install -Dm644 "$file" "$stage/$name/$file"
done
install -Dm755 packaging/linux/install.sh "$stage/$name/install.sh"
cd - > /dev/null
install -m755 "$programs/stoa" "$programs/stoactl" "$stage/$name/"
mkdir -p "$out"
tar --owner=0 --group=0 --sort=name -C "$stage" -czf "$out/$name.tar.gz" "$name"
echo "packed $name.tar.gz"
