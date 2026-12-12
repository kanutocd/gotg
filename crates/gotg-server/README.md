# gotg-server

`gotg-server` hosts authoritative multiplayer rooms for Game of the Generals.
It validates deployments and actions through `gotg-core`, resolves challenges,
and sends each player a rank-redacted view.

Published crate: [gotg-server on crates.io](https://crates.io/crates/gotg-server).

## Run from the workspace

```sh
cargo run -p gotg-server
```

The server listens on `0.0.0.0:3000` by default. Set `GOTG_BIND` or pass
`--bind ADDRESS` to change the address. Browser origins default to `*`; set
`GOTG_CORS_ORIGINS` to a comma-separated allowlist or pass `--cors-origin`
values. Use `--verbose` or `VERBOSE=1` for lifecycle and protocol-type logs.
Verbose logs omit reconnect tokens, deployments, and hidden ranks. Room state is
in memory and is lost when the process exits.

## Room endpoints

- `POST /rooms` creates a room; JSON body includes protocol `version` and
  `first_player`.
- `POST /rooms/{code}/join` joins an open room.
- `GET /rooms` lists rooms available to join.
- `GET /health` reports service status.
- `GET /rooms/{code}/ws?token=...` connects using the assigned reconnect token.

Clients exchange versioned JSON from `gotg-protocol`. The server is the
authority for all game actions and never sends hidden opponent ranks.

Each active room records accepted actions alongside its live board in memory.
The server does not expose a history endpoint or persist rooms across process
restarts. The core archive API can validate and restore a private match record,
but room codes, reconnect credentials, and live network sessions are outside
that archive and still require a separate persistence design.

To install the server binary from crates.io:

```sh
cargo install gotg-server
gotg-server
```
