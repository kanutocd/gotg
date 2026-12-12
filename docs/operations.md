---
title: Online play and operations
description: Start the game server and connect clients to a room.
---

# Online play and operations

The optional `gotg-server` hosts two-player rooms and acts as the game referee.
It validates deployments and actions, resolves challenges, and sends each
player a view that hides the opponent's ranks. Rooms, reconnect state, and
accepted-action records are stored in memory; restarting the server ends active
matches.
Installable server and client crates include
[`gotg-server`](https://crates.io/crates/gotg-server),
[`gotg-tui`](https://crates.io/crates/gotg-tui), and
[`gotg-desktop`](https://crates.io/crates/gotg-desktop). The browser client is
published as [`gotg-web`](https://crates.io/crates/gotg-web) and
[`@kanutocd/gotg-web` on npm](https://www.npmjs.com/package/@kanutocd/gotg-web).

## Start the server

Install Rust, clone the repository, and start the server:

```bash
cargo run -p gotg-server
```

By default it listens on `0.0.0.0:3000`. Check that it is responding:

```bash
curl http://127.0.0.1:3000/health
```

Use `--bind ADDRESS` or `GOTG_BIND` to change the listening address. Command-line
options take precedence over environment variables.

## Configure browser access

Browsers enforce Cross-Origin Resource Sharing (CORS) when a web client hosted
on one origin connects to a server on another. By default, the server allows
all origins. For deployment, set a comma-separated origin allowlist with
`GOTG_CORS_ORIGINS`, or pass each permitted origin with `--cors-origin`:

```bash
GOTG_CORS_ORIGINS="https://example.github.io" cargo run -p gotg-server
```

```bash
cargo run -p gotg-server -- --cors-origin https://example.github.io
```

Use the web page's exact origin (scheme, host, and optional port), without a
path. Command-line origins replace the environment list. Allowing `*` is
convenient for local experimentation; restrict origins when exposing a server
for regular use.

For lifecycle and protocol event logs, use `--verbose` or `VERBOSE=1`. Logs omit
reconnect tokens, deployments, and hidden ranks.

## Create or join a room

In the TUI, start with `cargo run -p gotg-tui`. Press `n` to create a room; the
client displays the room code to share with the second player. To join, set
`GOTG_ROOM_CODE` and press `j`:

```bash
GOTG_ROOM_CODE=ABCD cargo run -p gotg-tui
```

The TUI uses `http://127.0.0.1:3000` by default. Set `GOTG_SERVER` or pass
`--server URL` to connect to another server. `--mode create|join|interactive`
or `GOTG_MODE` chooses startup behavior, and `--first-player white|black` or
`GOTG_FIRST_PLAYER` selects who moves first. Command-line values override the
environment.

In the desktop app, enter the server URL and choose **Create room** or enter a
room code and choose **Join room**. The app also reads `GOTG_SERVER`,
`GOTG_ROOM_CODE`, `GOTG_FIRST_PLAYER`, and `GOTG_MODE` at startup.

In the browser app, use the server URL and room controls on the setup screen.
You can also prefill them with `?server=https://server.example`,
`?room=ABCD`, and `?first_player=white` or `black`. A secure hosted page needs a
secure server URL (`https://` for the REST API and `wss://` for WebSockets).

Both players deploy their own 21-piece armies. The server starts the game once
both deployments are accepted. Online clients must remain connected for the
match; room state is not persisted across server restarts.

## Server endpoints

The server exposes a small API for room management and WebSocket play:

| Endpoint | Purpose |
| --- | --- |
| `GET /health` | Check server health and protocol version. |
| `GET /rooms` | List rooms available to join. |
| `POST /rooms` | Create a room and receive player credentials. |
| `POST /rooms/{code}/join` | Join a room and receive credentials. |
| `GET /rooms/{code}/ws?token=…` | Connect to a room using a reconnect token. |

Clients use the versioned protocol. They send deployments, moves, draw, and
resignation commands; the server emits redacted views and challenge outcomes.
Accepted actions are recorded in the room's in-memory game recorder, but there
is no history endpoint or recovery after a server restart. Use the provided
clients for normal play rather than constructing protocol messages by hand.
