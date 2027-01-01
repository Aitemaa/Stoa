#!/usr/bin/env bash
# Checks the programs of a release: check-release.sh <folder> [.exe]
set -euo pipefail

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
if [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "$GITHUB_REF_NAME" != "v$version" ]; then
    echo "::error::The tag is $GITHUB_REF_NAME and Cargo.toml says $version"
    exit 1
fi
for program in stoa stoactl; do
    if grep -qa STOA_TEST_CATALOG "$1/$program${2:-}"; then
        echo "::error::$program was built with the test catalog"
        exit 1
    fi
done
[ "$("$1/stoactl${2:-}" --version | tr -d '\r')" = "stoactl $version" ]
echo "Stoa $version"
