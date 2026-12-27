---
title: Development
description: Build, verify, and contribute to the Game of the Generals clients.
---

# Development

This page is for people building the project from source or contributing
changes. The repository is a Rust workspace with separate crates for game
rules, the shared client layer, network protocol, server, and frontends.

## Build and check

From the repository root, build the workspace and run its checks:

```bash
cargo build --workspace
./scripts/check.sh
```

The script needs Node.js and the `wasm32-unknown-unknown` Rust target. CI runs
the same script.

To build the browser frontend, install the WebAssembly target and matching
`wasm-bindgen` CLI, then run:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
crates/gotg-web/build.sh
```

The script builds the Wasm app, generates browser bindings, and copies the
shared piece artwork into `crates/gotg-web/web/assets`.

## Build the documentation

Install the pinned Zensical dependencies in a local virtual environment:

```bash
python3 -m venv .venv-zensical
.venv-zensical/bin/python -m pip install --requirement requirements-zensical.txt
```

Build a strict site or serve it locally:

```bash
.venv-zensical/bin/zensical build --clean --strict
```

To serve:

```bash
.venv-zensical/bin/zensical serve # IP and port binding defaults to localhost:8000. Override with -a or --dev-addr or use --help to see more details 
```

To see the browser demo alongside the documentation then in separate terminal:

```bash
./crates/gotg-web/build.sh && mkdir -p ./site/demo && cp -R crates/gotg-web/web site/demo/web
```

## Project layout

| Crate or directory | Purpose |
| --- | --- |
| [`gotg-core`](https://crates.io/crates/gotg-core) | Board state, deployment validation, movement, challenges, and victory rules. |
| [`gotg-assets`](https://crates.io/crates/gotg-assets) | Shared piece illustrations and favicon assets. |
| [`gotg-protocol`](https://crates.io/crates/gotg-protocol) | Versioned messages and player-view data types. |
| [`gotg-client`](https://crates.io/crates/gotg-client) | Shared setup, client state, and native network transport. |
| [`gotg-tui`](https://crates.io/crates/gotg-tui) | Terminal hot-seat and network client. |
| [`gotg-desktop`](https://crates.io/crates/gotg-desktop) | Native graphical client. |
| [`gotg-web`](https://crates.io/crates/gotg-web) | WebAssembly client and static browser interface. |
| [`@kanutocd/gotg-web`](https://www.npmjs.com/package/@kanutocd/gotg-web) | Generated JavaScript bindings and Wasm package. |
| `gotg-server` | Authoritative online rooms and WebSocket API ([crates.io](https://crates.io/crates/gotg-server)). |
| `crates/gotg-assets/assets/pieces` | Shared piece illustrations and their license attribution. |

When contributing, keep game rules in `gotg-core`, preserve rank masking in
client-facing views, and update tests and end-user docs when behavior changes.
The piece artwork is CC BY-SA 4.0; see its attribution file before modifying
or redistributing those assets.
