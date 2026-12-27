#!/usr/bin/env sh
# Repository checks, run locally and by .github/workflows/ci.yml.
set -eu
cd "$(dirname "$0")/.."

# Fail early on missing tools instead of partway through the run.
command -v node >/dev/null 2>&1 || {
  echo "check.sh: Node.js is required for the browser JavaScript checks" >&2
  exit 1
}
[ -d "$(rustc --print sysroot)/lib/rustlib/wasm32-unknown-unknown" ] || {
  echo "check.sh: missing target; run: rustup target add wasm32-unknown-unknown" >&2
  exit 1
}

step() {
  printf '\n==> %s\n' "$*"
  "$@"
}

step cargo fmt --all -- --check
step cargo clippy --locked --workspace --all-targets -- -D warnings
step cargo test --locked --workspace
step env RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
step cargo check --locked -p gotg-web --target wasm32-unknown-unknown
for file in crates/gotg-web/web/*.js crates/gotg-web/web/*.mjs; do
  step node --check "$file"
done
step node --test crates/gotg-web/web/*.test.mjs
