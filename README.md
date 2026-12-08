# Game of the Generals

Rust workspace for the Salpakan rules engine, versioned protocol, hot-seat CLI, and authoritative server.

## Run locally

```sh
cargo run -p gotg-cli
```

The hot-seat CLI asks each player to place all 21 pieces in their home zone, then asks who moves first. It clears the terminal between setup and turns to mask the other player's ranks.

## Run the multiplayer server

```sh
cargo run -p gotg-server
```

The server listens on `0.0.0.0:3000` by default. Set `GOTG_BIND` to choose another socket address. Room state is held in memory and is lost when the process exits.

Create a room and choose the first player:

```sh
curl -X POST http://localhost:3000/rooms \
  -H 'content-type: application/json' \
  -d '{"version":1,"first_player":"White"}'
```

The response contains the room code and the creator's reconnect token. The second player joins with:

```sh
curl -X POST http://localhost:3000/rooms/ROOM_CODE/join
```

Both players connect to `ws://localhost:3000/rooms/ROOM_CODE/ws?token=RECONNECT_TOKEN`. Server messages use the versioned `{"version":1,"event":...}` envelope. A player first sends a deployment command with exactly their 21 pieces and valid home-zone positions:

```json
{
  "version": 1,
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
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
