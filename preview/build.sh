#!/bin/sh
# Compiles the app's core for the browser and fills preview/site, ready to publish.
set -eu
cd "$(dirname "$0")"
RUSTFLAGS="-C target-feature=+simd128" cargo build -q --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/tonearm_preview.wasm site/room.wasm
sed -i.bak -E "s/total=(TOTAL_BYTES|[0-9]+)/total=$(wc -c < site/room.wasm | tr -d ' ')/" site/index.html && rm site/index.html.bak
