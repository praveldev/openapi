#!/usr/bin/env bash
# Writes the Swagger UI files that `pravel-openapi` embeds (assets). To change the version, change
# VERSION and the two checksums, run this script, set the version in the ETags of src/page.rs and
# the checksums in tests/serve.rs, and check the page by hand in Firefox and Chromium.
set -euo pipefail

VERSION=5.36.0
BUNDLE_SHA256='sWTFoiU15A2uCMACcWdKZ+Q37BlQmMVfzt+P+sesPIg='
STYLE_SHA256='frn1oSXkvJs/C3GGm2bRo9fFAfly9T1E75HCrmxb2l4='

assets="$(cd "$(dirname "$0")/.." && pwd)/assets"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Downloads one file of the package.
fetch() {
    curl --proto '=https' --fail --silent --show-error --location \
        --output "$work/$1" "https://unpkg.com/swagger-ui-dist@$VERSION/$1"
}

# Fails unless the file has the pinned checksum.
verify() {
    actual="$(openssl dgst -sha256 -binary "$work/$1" | openssl base64)"
    if [[ "$actual" != "$2" ]]; then
        echo "$1: checksum $actual, expected $2" >&2
        exit 1
    fi
}

for file in swagger-ui-bundle.js swagger-ui.css LICENSE NOTICE; do
    fetch "$file"
done
verify swagger-ui-bundle.js "$BUNDLE_SHA256"
verify swagger-ui.css "$STYLE_SHA256"

mkdir -p "$assets"
# `-n` leaves name and time out, so that the same input gives the same bytes.
gzip -9 -n -c "$work/swagger-ui-bundle.js" >"$assets/swagger-ui-bundle.js.gz"
gzip -9 -n -c "$work/swagger-ui.css" >"$assets/swagger-ui.css.gz"
cp "$work/LICENSE" "$work/NOTICE" "$assets/"
