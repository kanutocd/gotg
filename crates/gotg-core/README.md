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
home-zone placement, and unique piece IDs and squares. `BoardState::apply_action`
is the canonical transition API for moves, draw offers and responses, and
resignation. It returns a `GameTransition` for an accepted action or a
`GameError` when the action is invalid. The older `move_piece`, `offer_draw`,
and `respond_draw` methods remain compatibility wrappers. Either player can
resign during an active match, including while the opponent has the turn; the
opponent wins.

## Hidden ranks

`BoardState` contains true piece ranks and is arbiter-side state. Never serialize
it to a player. Use `BoardState::to_player_view(viewer)` to produce a view that
shows the viewer's ranks and masks the opponent's ranks.

`PlayerView::legal_move_destinations(from)` provides view-based move guidance
for a visible piece. It reports only adjacent coordinates and whether a square
is empty or occupied by an opponent; it does not inspect or expose enemy ranks.
Use `BoardState::apply_action` as the authoritative move check.

## Private game archives

`GameArchive` stores the complete initial deployments and accepted action log
in a versioned JSON envelope. Archives reveal hidden ranks and must be treated
as private game data; do not send them to players or publish them. Use
`GameRecord::public_history` for a player-specific, redacted history.

Restore only through `GameArchive::restore`. It checks the archive and rules
versions, validates both deployments, and replays the complete action log before
returning a `GameRecorder`. The current board and subsequent record position are
derived from the validated actions; the archive never stores or trusts a
serialized `BoardState`.

`GameRecorder` keeps the live board and private accepted-action record together.
`GameRecord::replay` rebuilds a match from its initial deployments and actions;
`GameRecord::public_history` exposes a player-specific projection that does not
identify hidden ranks. Archives are portable data, not a multiplayer room
storage service: applications must decide where to store them and protect them
as private data.

See the generated [API documentation](https://docs.rs/gotg-core) for the full
rule and type reference.
