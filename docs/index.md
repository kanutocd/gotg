---
title: Game of the Generals
description: Play Salpakan locally or online with the Rust clients.
---

# Game of the Generals

/// caption
![Project Logo](images/gotg-logo.svg){ width="300" class="gotg-logo"}
///

**Game of the Generals**, also known as **Salpakan**, is a two-player strategy
game. Each player arranges an army of 21 hidden-rank pieces, then tries to
capture the opposing Flag or move their own Flag to the far edge of the board.

This project provides a command-line client, a native desktop client, a browser
client, and an optional server for online matches. In hot-seat play, the game
covers the board while the players pass the device so each player can see only
their own ranks. In an online match, the server performs the referee role and
sends each player a view with opposing ranks hidden.

## Published packages

The Rust crates are available on crates.io. The browser controller is also
published on npm with its generated JavaScript bindings and Wasm binary.

| Package                                                                  | Registry page | Purpose                                      |
| ------------------------------------------------------------------------ | ------------- | -------------------------------------------- |
| [`gotg-core`](https://crates.io/crates/gotg-core)                        | crates.io     | Game rules, state, and transitions           |
| [`gotg-assets`](https://crates.io/crates/gotg-assets)                    | crates.io     | Shared piece artwork and favicon             |
| [`gotg-protocol`](https://crates.io/crates/gotg-protocol)                | crates.io     | Versioned messages and player views          |
| [`gotg-client`](https://crates.io/crates/gotg-client)                    | crates.io     | Shared setup and client session APIs         |
| [`gotg-server`](https://crates.io/crates/gotg-server)                    | crates.io     | Authoritative multiplayer server             |
| [`gotg-tui`](https://crates.io/crates/gotg-tui)                          | crates.io     | Terminal client                              |
| [`gotg-desktop`](https://crates.io/crates/gotg-desktop)                  | crates.io     | Native desktop client                        |
| [`gotg-web`](https://crates.io/crates/gotg-web)                          | crates.io     | Rust/Wasm library API                        |
| [`@kanutocd/gotg-web`](https://www.npmjs.com/package/@kanutocd/gotg-web) | npm           | JavaScript bindings and Wasm browser package |

## Choose how to play

- [Quick start](quickstart.md) — build and run a client from the source checkout.
- [Rules](rules.md) — deployment, movement, challenges, and winning.
- [Browser demo](browser-demo.md) — open the static browser client or run it locally.
- [Online play and operations](operations.md) — run a server and connect clients.
- [Development](development.md) — build, check, and document the project.

!!! tip "Just want to try the browser client?"

    [Open the browser demo](demo/web "Opens in another tab"){:target="_blank" rel="noopener"} when the demo has been published with the
    documentation site. It supports local hot-seat play without a game server.
