#!/usr/bin/env bash
# Builds the grid module and the tile decoder for the browser spike page in www/.
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli matching
# the workspace's wasm-bindgen (0.2.118). Serve www/ with any static server.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target/wasm-surfaces}"
cargo build --release --target wasm32-unknown-unknown -p maple-surfaces-web -p maple-thumb-web
for crate in maple_surfaces_web maple_thumb_web; do
	wasm-bindgen --target web --no-typescript \
		--out-dir maple-surfaces-web/www/pkg \
		"$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/$crate.wasm"
done
ls -l maple-surfaces-web/www/pkg
