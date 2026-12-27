#!/usr/bin/env sh
set -eu

logo_base="crates/gotg-assets/assets/gotg-logo"
web_assets="crates/gotg-web/web/assets"
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$repo_root"
mkdir -p "$web_assets"
cp -R crates/gotg-assets/assets/pieces crates/gotg-assets/assets/board "$web_assets"
cp "$logo_base.png" "$logo_base.svg" "$web_assets"
cargo build -p gotg-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir crates/gotg-web/web/pkg \
  target/wasm32-unknown-unknown/release/gotg_web.wasm

# Keep the npm package's generated module in sync with the browser demo.
mkdir -p crates/gotg-web/npm/pkg
cp -R crates/gotg-web/web/pkg/. crates/gotg-web/npm/pkg/
