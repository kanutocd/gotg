#!/usr/bin/env sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$repo_root"
mkdir -p crates/gotg-web/web/assets
cp -R crates/gotg-assets/assets/pieces crates/gotg-web/web/assets/
cp crates/gotg-assets/assets/favicon.ico crates/gotg-web/web/assets/
cargo build -p gotg-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir crates/gotg-web/web/pkg \
  target/wasm32-unknown-unknown/release/gotg_web.wasm

# Keep the npm package's generated module in sync with the browser demo.
mkdir -p crates/gotg-web/npm/pkg
cp -R crates/gotg-web/web/pkg/. crates/gotg-web/npm/pkg/
