#!/usr/bin/env bash
# Builds Stoa twice for the update tests, as this version and as 99.0.0: build-update-test.sh <out>
# It changes the version in Cargo.toml for a moment, so use it in CI or in a copy.
set -euo pipefail

out="$1"
build() {
    cargo build --release -p stoa-app -p stoactl --features stoa-app/test-catalog,stoactl/test-catalog
    mkdir -p "$out/$1"
    for program in stoa stoactl; do
        cp "${CARGO_TARGET_DIR:-target}/release/$program${EXE:-}" "$out/$1/"
    done
}

build old
cp Cargo.toml Cargo.lock "$out/"
sed -i.bak '0,/^version = ".*"/s//version = "99.0.0"/' Cargo.toml
build new
mv "$out/Cargo.toml" "$out/Cargo.lock" .
rm -f Cargo.toml.bak
