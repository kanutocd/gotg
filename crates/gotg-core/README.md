# gotg-core

`gotg-core` is the authoritative, deterministic rules engine for Game of the
Generals. It contains the board model, deployment validation, challenge
resolution, turn lifecycle, draw agreement, and Flag victory rules.

Published crate: [gotg-core on crates.io](https://crates.io/crates/gotg-core).

## Add the dependency

```toml
[dependencies]
gotg-core = "0.1"
```

## Example

```rust
use gotg_core::{resolve_challenge, ChallengeResult, Piece, Player, Position, ROSTER};

assert_eq!(ROSTER.len(), 21);
assert_eq!(Player::White.opponent(), Player::Black);
assert_eq!(Position::new(0, 0).unwrap().row, 0);
assert_eq!(
    resolve_challenge(Piece::Spy, Piece::General5Star),
    ChallengeResult::AttackerWins,
);
```

`BoardState::setup` validates the complete 21-piece roster for each player,
home-zone placement, and unique piece IDs and squares. `BoardState::move_piece`
validates a turn and move, resolves challenges, updates the lifecycle, and
returns a `GameError` when an action is invalid.

## Hidden ranks

`BoardState` contains true piece ranks and is arbiter-side state. Never serialize
it to a player. Use `BoardState::to_player_view(viewer)` to produce a view that
shows the viewer's ranks and masks the opponent's ranks.

See the generated [API documentation](https://docs.rs/gotg-core) for the full
rule and type reference.
