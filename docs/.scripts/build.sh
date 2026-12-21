#!/usr/bin/env sh
set -eu

docs_imgs="docs/images"
logo_base="crates/gotg-assets/assets/gotg-logo"
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$repo_root"
mkdir -p "$docs_imgs"
cp "$logo_base.png" "$logo_base.svg" "$docs_imgs"
.venv-zensical/bin/zensical build --clean --strict



