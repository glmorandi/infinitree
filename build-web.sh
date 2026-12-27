#!/usr/bin/env bash
# Builds the web game into dist/. `./build-web.sh dev` is faster and keeps ?grow= previews.
set -euo pipefail
cd "$(dirname "$0")"

profile=${1:-release}
flag=$([ "$profile" = release ] && echo --release || true)
folder=$([ "$profile" = release ] && echo release || echo debug)

# wasm-bindgen's CLI must match the library version in Cargo.lock exactly.
version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3 }' Cargo.lock)
tool=target/tools/bin/wasm-bindgen
if [ "$("$tool" --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
  cargo install wasm-bindgen-cli --version "$version" --locked --root target/tools
fi

cargo build $flag --target wasm32-unknown-unknown
rm -rf dist
# The name section is most of the download and only serves debugging.
strip=$([ "$profile" = release ] && echo "--remove-name-section --remove-producers-section" || true)
"$tool" --target web --no-typescript $strip --out-dir dist "target/wasm32-unknown-unknown/$folder/infinitree.wasm"
cp index.html dist/
ls -lh dist
