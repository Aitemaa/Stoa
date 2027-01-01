#!/usr/bin/env bash
# Installs every app the way Stoa will and starts it: test-linux.sh <catalog.json> <releases-dir>
# Run it in a clean container, because it writes to $HOME/.local.
set -euo pipefail

catalog="$1"
releases="$2"
prefix="$HOME/.local"
system="$(getconf GNU_LIBC_VERSION | cut -d' ' -f2)"
failed=0

fail() {
    echo "::error::$1"
    failed=1
}

is_newer() {
    [ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]
}

while read -r app; do
    get() { jq -r "$1" <<< "$app"; }
    id="$(get .id)"
    version="$(get .version)"
    tarball="$releases/$id/$(basename "$(get .linux.url)")"
    echo "$(get .linux.sha256)  $tarball" | sha256sum --check --quiet || { fail "$id: wrong checksum"; continue; }

    stage="$(mktemp -d)"
    tar -xzf "$tarball" -C "$stage" --strip-components=1
    while IFS=$'\t' read -r from to mode; do
        install -Dm"$mode" "$stage/$from" "$prefix/$to"
    done < <(jq -r '.linux.files[] | [.from, .to, .mode] | @tsv' <<< "$app")
    rm -rf "$stage"

    allowed="$(get .linux.min_glibc)"
    while read -r bin; do
        needed="$(objdump -p "$prefix/$bin" | { grep -o 'GLIBC_[A-Z0-9._]*' || true; } |
            sed 's/GLIBC_ABI_DT_RELR/2.36/; s/GLIBC_//' | sort -Vu | tail -1)"
        is_newer "$needed" "$allowed" && fail "$id: $bin needs glibc $needed, the catalog says $allowed"
    done < <(jq -r '.linux.files[].to | select(startswith("bin/"))' <<< "$app")

    if is_newer "$allowed" "$system"; then
        echo "not started: $id needs glibc $allowed and this system has $system"
        continue
    fi
    if printed="$(timeout 10 "$prefix/bin/$id" --version 2>&1)" && grep -qwF "$version" <<< "$printed"; then
        echo "ok: $id $version"
    else
        fail "$id: --version printed '$printed', expected $version"
    fi
done < <(jq -c '.apps[] | select(.linux)' "$catalog")

exit "$failed"
