# Game of the Generals

[![CI](https://img.shields.io/github/actions/workflow/status/kanutocd/gotg/ci.yml?logo=github&label=CI)](https://github.com/kanutocd/gotg/actions/workflows/ci.yml) [![Documentation](https://img.shields.io/github/actions/workflow/status/kanutocd/gotg/docs.yml?logo=github&label=Documentation)](https://github.com/kanutocd/gotg/actions/workflows/docs.yml) [![Latest tag](https://img.shields.io/github/v/tag/kanutocd/gotg?label=Latest+Tag&logo=github)](https://github.com/kanutocd/gotg/tags) [![License](https://img.shields.io/github/license/kanutocd/gotg?logo=opensourceinitiative&logoColor=white&label=License)](LICENSE.txt) [![gotg-core](https://img.shields.io/crates/v/gotg-core?label=gotg-core&logo=rust&color=396839)](https://crates.io/crates/gotg-core) [![gotg-assets](https://img.shields.io/crates/v/gotg-assets?logo=rust&label=gotg-assets&color=396839)](https://crates.io/crates/gotg-assets) [![gotg-protocol](https://img.shields.io/crates/v/gotg-protocol?color=396839&logo=rust&label=gotg-protocol)](https://crates.io/crates/gotg-protocol) [![gotg-client](https://img.shields.io/crates/v/gotg-client?label=gotg-client&logo=rust&color=396839)](https://crates.io/crates/gotg-client) [![gotg-server](https://img.shields.io/crates/v/gotg-server?label=gotg-server&logo=rust&color=396839)](https://crates.io/crates/gotg-server) [![gotg-tui](https://img.shields.io/crates/v/gotg-tui?color=396839&label=gotg-tui&logo=rust)](https://crates.io/crates/gotg-tui) [![gotg-desktop](https://img.shields.io/crates/v/gotg-desktop?label=gotg-desktop&logo=rust&color=396839)](https://crates.io/crates/gotg-desktop) [![gotg-web](https://img.shields.io/crates/v/gotg-web?logo=rust&label=gotg-web&color=396839)](https://crates.io/crates/gotg-web) [![npm version](https://img.shields.io/npm/v/%40kanutocd/gotg-web?color=CB3837&logoColor=white&logo=npm&labelColor=grey&&label=%40kanutocd/gotg-web)](https://www.npmjs.com/package/@kanutocd/gotg-web) [![npm downloads](https://img.shields.io/npm/dm/%40kanutocd/gotg-web?label=%40kanutocd/gotg-web+downloads&logo=npm&color=CB3837)](https://www.npmjs.com/package/@kanutocd/gotg-web)

Rust workspace for the Salpakan rules engine, versioned protocol, hot-seat TUI, and authoritative server.

## Published packages

The Rust crates are published on crates.io: [gotg-core](https://crates.io/crates/gotg-core), [gotg-assets](https://crates.io/crates/gotg-assets), [gotg-protocol](https://crates.io/crates/gotg-protocol), [gotg-client](https://crates.io/crates/gotg-client), [gotg-server](https://crates.io/crates/gotg-server), [gotg-tui](https://crates.io/crates/gotg-tui), [gotg-desktop](https://crates.io/crates/gotg-desktop), and [gotg-web](https://crates.io/crates/gotg-web).

The browser client’s JavaScript bindings and WebAssembly module are published as [`@kanutocd/gotg-web` on npm](https://www.npmjs.com/package/@kanutocd/gotg-web).

## Engine capabilities

`gotg-core` owns authoritative setup validation, movement, challenges, draw
agreement, resignation, and Flag victory. It can record and replay accepted
actions, produce rank-redacted player histories, and validate private JSON game
archives before restoring them. Archives contain both deployments and must be
kept private. They do not provide automatic recovery for server rooms, which
remain in memory. Player-view legal-move guidance is available without exposing
opponent ranks, and `gotg-client` can complete deployments with either the
platform RNG or a caller-supplied RNG for reproducible layouts.

## Run locally

```sh
cargo run -p gotg-tui
```

The Ratatui hot-seat interface asks who moves first, then gives each player a private 21-piece deployment screen. Click a home square to place a piece; during play, click a piece and then its destination, or drag a piece and release it on a square. The scroll wheel moves the cursor, and the arrow keys and `Enter` remain available. Press `d` to offer a draw (`y`/`n` to respond). A private handoff screen appears between turns; press `Enter` when the next player is ready. Press `q` or `Esc` to leave.

The TUI can also play through `gotg-server`. Start the server, then run `cargo run -p gotg-tui`. By default, press `n` to create a room or set `GOTG_ROOM_CODE` and press `j` to join. For scripted startup, use `--mode create|join|interactive` or `GOTG_MODE=create|join|interactive`; interactive remains the default. Join mode requires a room code. Command-line arguments override environment settings: `--server URL`, `--room CODE`, and `--first-player white|black`. The matching environment variables are `GOTG_SERVER`, `GOTG_ROOM_CODE`, and `GOTG_FIRST_PLAYER`. The TUI displays the room code for the other player; deployments and moves are sent through the server's versioned WebSocket protocol.

The native desktop client supports local hot-seat and server-hosted rooms; its setup screen accepts the server URL and room code. It also reads `GOTG_SERVER`, `GOTG_ROOM_CODE`, `GOTG_FIRST_PLAYER`, and `GOTG_MODE` at launch. The browser client can create or join server-hosted rooms from its setup screen and accepts `?server=URL`, `?room=CODE`, and `?first_player=white|black` URL parameters.

## Native desktop and browser clients

Run the native egui client with:

```sh
cargo run -p gotg-desktop
```

Build the WebAssembly browser client with `crates/gotg-web/build.sh`, then serve `crates/gotg-web/web` over HTTP. The page uses `wasm-bindgen` output from `web/pkg` and its local `web/assets/pieces` artwork. See `crates/gotg-assets/assets/pieces/ATTRIBUTION.md` for the artwork authorship and CC BY-SA 4.0 terms; application code is MIT licensed.

## Run the multiplayer server

```sh
cargo run -p gotg-server
```

The server listens on `0.0.0.0:3000` by default. Set `GOTG_BIND` or pass `--bind ADDRESS` to choose another socket address; the command-line argument takes precedence. Browser CORS origins default to `*`; set `GOTG_CORS_ORIGINS` to a comma-separated exact-origin allowlist (for example, `http://localhost:8000,http://127.0.0.1:8000`) or pass one or more `--cors-origin ORIGIN` arguments. Command-line origins replace the environment list. Enable lifecycle and protocol-type logs with `--verbose` or `VERBOSE=1`. Verbose logs omit reconnect tokens, deployments, and hidden ranks. Room state is held in memory and is lost when the process exits.

Create a room and choose the first player:

```sh
curl -X POST http://localhost:3000/rooms \
  -H 'content-type: application/json' \
  -d '{"version":3,"first_player":"White"}'
```

The response contains the room code and the creator's reconnect token. The second player joins with:

```sh
curl -X POST http://localhost:3000/rooms/ROOM_CODE/join
```

Both players connect to `ws://localhost:3000/rooms/ROOM_CODE/ws?token=RECONNECT_TOKEN`. Server messages use the versioned `{"version":3,"event":...}` envelope. The server and clients must use the same exact protocol version; version negotiation is not supported. Protocol version 3 includes resignation and delivers each participant a separate redacted completed-match history. A player first sends a deployment command with exactly their 21 pieces and valid home-zone positions:

```json
{
  "version": 3,
  "command": {
    "type": "deploy",
    "pieces": [
      {"piece":"General5Star","position":{"row":0,"col":0}}
    ]
  }
}
```

The example shows one entry; send all 21. Once both deployments pass core validation, the server assigns opaque piece IDs and sends each player a separately redacted view. During play, clients send `move`, `offer_draw`, or `respond_draw` commands using the same versioned envelope. `/health` reports service status.

Run the workspace checks with:

```sh
./scripts/check.sh
```

The script needs Node.js and the `wasm32-unknown-unknown` Rust target. CI runs
the same script.

## License

[MIT](LICENSE.txt)
