---
title: Quick start
description: Install Rust and start a local Game of the Generals match.
---

# Quick start

The clients are built from this source repository with Rust. You can play a
local two-player hot-seat match in the terminal, desktop window, or browser.
The clients are published as [`gotg-tui`](https://crates.io/crates/gotg-tui),
[`gotg-desktop`](https://crates.io/crates/gotg-desktop), and
[`gotg-web`](https://crates.io/crates/gotg-web) crates. The browser controller
is also available as
[`@kanutocd/gotg-web` on npm](https://www.npmjs.com/package/@kanutocd/gotg-web).

## Requirements

- A supported Rust toolchain installed with `rustup`.
- For the browser build: the `wasm32-unknown-unknown` Rust target and
  `wasm-bindgen` CLI.

Clone the repository and enter its directory:

```bash
git clone https://github.com/kanutocd/gotg.git
cd gotg
```

## Play in the terminal

```bash
cargo run -p gotg-tui
```

Choose who moves first with the left and right arrow keys, then press `Enter`.
Use the arrows to move around your home rows and `Enter` to place each piece.
You can also click a home square to place a piece and use the scroll wheel to
move the cursor. Press `r` to randomize the remaining deployment. After both
players deploy, pass the device at the handoff prompt so each player sees only
their own ranks.

During play, use the arrows to select a board square. Press `Enter` on one of
your pieces, move to an adjacent destination, then press `Enter` again. Press
`d` to offer a draw; respond to an opponent's offer with `y` to accept or `n`
to decline. Press `r` and then `y` to confirm resignation. You can click a
piece and then a destination or drag the piece and release it on a square; the
scroll wheel moves the cursor. Press `q` or `Esc` to quit.

## Play in the desktop client

```bash
cargo run -p gotg-desktop
```

Choose the first player and select **Begin local hot-seat**. Click squares to
deploy, or choose **Randomize remaining pieces**. During a turn, click a piece
and then its destination; you can also drag your visible piece to an adjacent
legal square. The **Resign** button asks for confirmation before ending the
match. The app covers the board during handoffs.

## Build the browser client

Add the WebAssembly target and install `wasm-bindgen-cli` using the version that
matches the workspace dependency. Then build the client and serve its output:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
crates/gotg-web/build.sh
python3 -m http.server 8000 --directory crates/gotg-web/web
```

Open <http://127.0.0.1:8000>. Choose **Local hot-seat** to start without a
server. Deploy by clicking home squares, or randomize the remaining pieces.
During play, click a piece and destination or drag the piece onto an adjacent
legal square. Use **Resign** and confirm to end the match. The board is hidden
between players.

## Connect to an online game

Online play needs a running `gotg-server`. See [Online play and
operations](operations.md) for server setup and room instructions.
