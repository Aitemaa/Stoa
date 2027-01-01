#!/usr/bin/env bash
# Proves that a signing key and its password still work: test-key.sh <key file>
# It signs an empty catalog, which Stoa must accept with one of its built-in keys.
set -euo pipefail

key="$(cat "$1")"
folder="$(mktemp -d)"
trap 'rm -rf "$folder"' EXIT
cd "$(dirname "${BASH_SOURCE[0]}")/.."
cargo build -q --release --locked -p stoa-catalog
if [ -z "${STOA_SIGNING_PASSWORD:-}" ]; then
    read -rsp "Password of this key: " STOA_SIGNING_PASSWORD
    echo
fi
export STOA_SIGNING_PASSWORD
echo '{"schema":1,"serial":1,"generated":"a test","apps":[]}' > "$folder/test.json"
STOA_SIGNING_KEY="$key" ./target/release/stoa-catalog sign "$folder/test.json" "$folder/signed" > /dev/null
echo "Stoa accepts this key."
