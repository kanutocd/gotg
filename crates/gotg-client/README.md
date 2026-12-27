# gotg-client

`gotg-client` provides UI-neutral deployment helpers, move guidance, startup
configuration, and session state shared by the GotG terminal, desktop, and
browser clients.

Published crate: [gotg-client on crates.io](https://crates.io/crates/gotg-client).

## Add the dependency

```toml
[dependencies]
gotg-client = "0.1"
gotg-core = "0.1"
gotg-protocol = "0.1"
```

## Start a local session

Build deployments with `HotSeatSetup` and `place_deployment_piece`, or fill an
army with `randomize_deployment`. For seeded, reproducible layouts, pass an RNG
to `randomize_deployment_with_rng`. Once both deployments are complete, create
a session:

```rust,ignore
let session = ClientSession::hot_seat(white, black, Player::White)?;
let player_view = session.view().expect("initial player view");
```

`ClientSession` exposes redacted `PlayerView` data rather than the full board.
For network play, create `ClientSession::network(player)`, dispatch protocol
commands, and pass server events to `receive`. The server remains authoritative;
`is_legal_move_destination` delegates to `PlayerView::legal_move_destinations`
in `gotg-core` and is UI guidance only.

Native applications can use `NetworkConnection` for shared HTTP room setup and
WebSocket transport. `ClientConfig::from_env_and_args` reads the common startup
settings on non-wasm targets.

See the generated [API documentation](https://docs.rs/gotg-client).

## Local intelligence play

The `local_play` module starts human-versus-intelligence matches, applies Smart
deployment to a draft, and runs the two-agent demo with its step limit.
