#!/usr/bin/env bash
# Downloads the latest published release of every app: fetch.sh <releases-dir>
set -euo pipefail

suite="$(dirname "${BASH_SOURCE[0]}")/suite.json"
out="$1"

fetch() {
    local id="$1" repo="${2#https://github.com/}" version name
    mkdir -p "$out/$id"
    gh api "repos/$repo/releases/latest" > "$out/$id/release.json"
    version="$(jq -r '.tag_name | ltrimstr("v")' "$out/$id/release.json")"
    for name in "$id-$version-windows-x64-setup.exe" "$id-$version-linux-x64.tar.gz"; do
        gh release download "v$version" -R "$repo" -D "$out/$id" -p "$name" --clobber
    done
    echo "$id $version"
}

jobs=()
while read -r id repo; do
    fetch "$id" "$repo" &
    jobs+=($!)
done < <(jq -r '.apps[] | "\(.id) \(.repo)"' "$suite")
for job in "${jobs[@]}"; do wait "$job"; done
