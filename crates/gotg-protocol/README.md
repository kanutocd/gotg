# gotg-protocol

`gotg-protocol` defines the versioned JSON messages exchanged by GotG clients
and the authoritative room server. It re-exports the player-view types used in
server events.

Published crate: [gotg-protocol on crates.io](https://crates.io/crates/gotg-protocol).

## Add the dependency

```toml
[dependencies]
gotg-protocol = "0.1"
serde_json = "1"
```

## Encode and decode commands

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
use gotg_protocol::{ClientCommand, ClientMessage, Position, PROTOCOL_VERSION};

let message = ClientMessage {
    version: PROTOCOL_VERSION,
    command: ClientCommand::Move {
        from: Position { row: 2, col: 3 },
        to: Position { row: 3, col: 3 },
    },
};
let json = serde_json::to_string(&message)?;
let decoded = ClientMessage::decode(&json)?;
assert_eq!(decoded.version, PROTOCOL_VERSION);
Ok(())
}
```

Messages carry a top-level protocol version. The current `PROTOCOL_VERSION` is
3; it includes resignation and the redacted completed-history event.
`ClientMessage::decode`
rejects unsupported versions and invalid JSON. There is no version negotiation,
so clients and servers must use the same protocol version. Servers validate
every command against authoritative game state. A `ServerEvent::View` contains
only the receiving player's redacted view. Challenge events report outcomes
and removed piece IDs, not hidden ranks. A `ServerEvent::CompletedHistory`
contains a `PublicGameHistory` projection whose `viewer` must match its
recipient; it contains no private initial deployment or authoritative record.

See the generated [API documentation](https://docs.rs/gotg-protocol).
