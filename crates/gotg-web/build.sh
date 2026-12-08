#!/usr/bin/env sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$repo_root"
cargo build -p gotg-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir crates/gotg-web/web/pkg \
  target/wasm32-unknown-unknown/release/gotg_web.wasm
