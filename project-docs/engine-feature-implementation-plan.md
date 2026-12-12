# GotG Engine Feature Implementation Plan

> **PROPOSED — OUTSIDE MVP 1**
>
> This is a candidate sequence for future work, not a statement that the features are implemented or committed to a release.

## Goal

Add replay and validated archives, resignation, engine-derived legal-action guidance, and reproducible random deployment while preserving the current core, protocol, and privacy boundaries.

This plan turns the recommendations in [GotG Engine Feature Recommendations](engine-feature-recommendations.md) into sequenced, reviewable work. It is based on the current crate boundaries: `gotg-core` owns authoritative rules and full board state, `gotg-protocol` owns network messages, `gotg-server` arbitrates network matches, and `gotg-client` supplies shared client behavior.

## Current codebase baseline (MVP 1 plus Phase 1 progress)

This is the same MVP 1 baseline described in [the project architecture](architecture.md). Its TUI, desktop, and browser applications are reference implementations that may evolve independently; this plan does not assume equal features or support levels.

- `gotg-core::BoardState::setup` validates two complete deployments and starts the selected player's turn.
- `BoardState::move_piece` validates and applies moves, resolves challenges, advances turns, and handles Flag victory.
- Draw offers and acceptance are represented by `offer_draw` and `respond_draw`.
- `BoardState::to_player_view` redacts opponent ranks. `BoardState` itself is not serialized.
- `gotg-protocol` currently uses protocol version 2. Commands cover deployment, moves, draws, and resignation. Server events deliver challenge outcomes and player views; resignation is represented in the public terminal game state.
- `gotg-core` now has the canonical `GameAction`/`GameTransition` API and supports resignation. Existing move and draw methods delegate through the canonical action path.
- `gotg-core::GameRecorder` now pairs a live board with a versioned private record and appends only accepted actions.
- `gotg-core::GameRecord` replays validated actions and can produce a versioned, rank-redacted history for a player.
- `gotg-core::GameArchive` defines a versioned private JSON envelope and restores through setup validation plus complete action replay; it never trusts a serialized board.
- `gotg-core::PlayerView::legal_move_destinations` provides redacted, view-based move guidance; `gotg-client::is_legal_move_destination` delegates to that core query.
- `gotg-server::RoomManager` keeps live rooms in memory. Reconnect tokens and board state are held in the room object; there is no durable room storage.
- `gotg-client::is_legal_move_destination` provides view-based UI guidance; deployment randomization has both a platform-RNG convenience function and an RNG-injected entry point.
- The TUI, desktop, and web reference clients now expose confirmed resignation in hot-seat and network sessions.

## Scope

### In scope

- Resignation as an explicit game action and result.
- Authoritative accepted-action history, replay, and a validated portable match archive.
- Legal-destination guidance derived from a redacted player view.
- Reproducible random deployment through an injected RNG in `gotg-client`.

### Out of scope for this plan

- New classic-game rules such as repetition draws, stalemate outcomes, move limits, or clocks.
- AI search, frontend redesign, database selection, deployment infrastructure, and durable multiplayer room recovery.
- Undoing accepted actions in an authoritative multiplayer game.

## Feature-specific constraints and decisions

Follow the reusable privacy, core-ownership, determinism, client-independence, and verification requirements in [`AGENTS.md`](../AGENTS.md) and [the architecture](architecture.md); they are intentionally not copied here. Feature-specific archive and protocol-version decisions are recorded in Phase 0.

## Affected crates and components

| Crate or component | Planned responsibility |
| --- | --- |
| `gotg-core` | Canonical action/result API, resignation, recorder/replay, archive validation, and legal-action query. |
| `gotg-protocol` | Resignation command and compatible public terminal result representation. |
| `gotg-server` | Apply resignations authoritatively and record accepted actions in room state. |
| `gotg-client` | Dispatch resignation, delegate legal-action guidance, and support RNG-injected deployment completion. |
| Selected reference clients | Expose resignation only where actively supported; keep frontend-specific controls in each application. |
| Wasm build | Check target compatibility if shared client or protocol changes affect `gotg-web`. |

## Proposed design

- Route all new state changes through one core action API so live play, history, and replay share validation.
- Store accepted actions with the exact private initial setup; derive replay results instead of trusting stored outcomes.
- Keep authoritative archives separate from redacted player history and player views.
- Add view-based move guidance without reconstructing or exposing hidden opponent ranks.
- Inject randomness only into the shared deployment helper, leaving core rules deterministic.

## Phase 0: Set compatibility and record boundaries

Before implementation, settle and document these decisions:

- The initial archive contains the full setup and accepted action sequence. It is authoritative private data, suitable for a trusted server or local owner to store, not for distribution to either player during a match.
- Replay recomputes every outcome from the setup and actions. Stored or received claimed outcomes are never trusted as a substitute for running the rules.
- Public history is a projection. It may include actor, move coordinates, public challenge result, removed opaque piece IDs, draw decisions, and game result, but never hidden rank identities.
- The first persistence deliverable is an importable/exportable match archive. Durable `RoomManager` recovery, credential persistence, and deployment of a database are separate server work.
- Adding resignation changes protocol behavior. The resignation command and terminal reason require protocol version 2; do not silently change version 1 semantics.

### D1 — Transition API (resolved)

Use `GameAction` as the canonical core action enum, with `Move { player, from, to }`, `OfferDraw { player }`, `RespondDraw { player, accept }`, and `Resign { player }` variants. This is a domain/history type, not a `gotg-protocol` wire command; protocol messages remain separately versioned.

Add `BoardState::apply_action(GameAction) -> Result<GameTransition, GameError>`. `GameTransition` records the accepted action, an optional public `ChallengeResult`, removed opaque `PieceId`s, and an optional `GameOverReason`. It contains no `Piece` values or hidden ranks. The `GameOverReason::Resigned { player }` variant identifies the player who resigned; the winner is `player.opponent()`.

Keep the existing `move_piece`, `offer_draw`, and `respond_draw` signatures as compatibility wrappers over `apply_action`. `move_piece` continues returning only the optional challenge result, while the draw wrappers continue returning `Result<(), GameError>`. All validation and mutation live in the canonical action path.

### D2 — Wire compatibility (resolved)

Represent resignation with a new `ClientCommand::Resign` command and `GameOverReason::Resigned` terminal result in protocol version 2. The current protocol accepts one exact version and has no version negotiation, so the server and each participating network client must use releases that support protocol version 2. Version 1 peers are incompatible with this feature and are rejected; do not add dual-version support as part of this plan. Coordinate the server and selected client releases. The application package version for that release will be assigned when implementation is scheduled; the wire compatibility floor is protocol version 2.

Keep `PROTOCOL_VERSION` at 1 until the protocol change is implemented. Update the constant and protocol fixtures together in P1-S2.

### D3 — Frontend scope (resolved)

Add resignation controls to all three current reference clients: `gotg-tui`, `gotg-desktop`, and `gotg-web`. Support resignation in both hot-seat and network sessions. In hot-seat mode, confirm before ending the match; in network mode, submit the authenticated player's resignation to the server. This selection applies to the current references only and does not create a feature-parity requirement for future clients.

### D4 — Archive format (resolved)

Use UTF-8 JSON as the portable archive codec, represented by a `GameArchive` envelope with independent `format_version` and `rules_version` fields. The first supported values are both `1`; archive and rules versions are independent of the network protocol version. Reject unsupported format or rules versions and malformed JSON. Do not attempt automatic migration; any future migration must be explicit and separately reviewed.

Archives contain the private initial deployments and accepted actions. Restore only by validating the deployments with `BoardState::setup` and replaying every action; never deserialize an unchecked `BoardState`. Keep JSON encoding and decoding at the persistence boundary rather than adding JSON parsing to rule execution. Document the archive schema and validation errors in public Rustdoc before treating format version 1 as stable.

**Phase 0 exit criteria:** D1–D4 are resolved here, and the protocol crate documents the current exact-version/no-negotiation policy. Before any proposed action or archive format becomes a stable public API, document its implemented schema, versioning, and errors in the relevant crate Rustdoc. The current protocol and archive format remain at their existing state until their implementation slices are delivered.

## Phase 1: Add a unified action model and resignation

**Dependencies:** D1, D2, and D3 are resolved. P1-S2 depends on P1-S1; P1-S3 depends on P1-S2.

### Core API

#### P1-S1: Core action model and resignation

Add a serializable action type in `gotg-core`, conceptually:

```rust
pub enum GameAction {
    Move { player: Player, from: Position, to: Position },
    OfferDraw { player: Player },
    RespondDraw { player: Player, accept: bool },
    Resign { player: Player },
}
```

Add `GameOverReason::Resigned { player }` (or an equivalently explicit result) and a canonical `BoardState::apply_action` entry point. It should return a typed transition result describing the accepted action, any public challenge result, removed opaque IDs, and any terminal result. It must not include piece ranks in its public fields.

Initially keep `move_piece`, `offer_draw`, and `respond_draw` as compatibility wrappers over the canonical action path. This prevents separate validation and mutation logic from emerging. Resignation is allowed for either player while the game is in progress, independent of whose turn it is; the opponent wins. It is unavailable after the game has finished. If a draw offer is pending, resignation ends the match and clears the pending offer as part of the terminal state.

### Protocol, server, client, and frontends

#### P1-S2: Protocol, server, and shared client support

- Add `ClientCommand::Resign` and the protocol representation of the resigned terminal result.
- Bump and document `PROTOCOL_VERSION` when needed for safe command/event compatibility. Update the server and the clients selected to support resignation. Other clients may evolve independently, but must reject an unsupported protocol version rather than misread the terminal result.
- Route the command through `RoomManager::submit`; the server remains authoritative and broadcasts the resulting redacted views.
- Add a `ClientSession` dispatch path for hot-seat and network sessions.

#### P1-S3: Current reference-client controls

- Add resignation controls to `gotg-tui`, `gotg-desktop`, and `gotg-web` for hot-seat and network sessions. For hot-seat play, request confirmation before submitting the action and then show the public terminal result without exposing the opponent's ranks. For network play, submit the authenticated player's action and show the server's public result. Keep UI presentation outside the core crate.

### Acceptance and verification criteria

- Resignation by either player yields the other player as winner, even when the resigning player is not on turn.
- Resignation is rejected after any terminal result and is not accepted before a match starts.
- Resignation while a draw is pending ends in resignation, not draw; no later move or draw response is accepted.
- Both player views show the same public terminal reason and no private piece information.
- Existing move, draw, challenge, and Flag outcomes remain unchanged.

## Phase 2: Add replayable history

**Dependencies:** P1-S1, so the record can capture and replay one canonical action model, including resignation.

### Core representation

#### P2-S1: Record accepted actions

Introduce an authoritative `GameRecord` (name provisional) containing:

- record/archive format version and rules version;
- the exact initial `PlacedPiece` list, including stable piece IDs;
- the chosen first player;
- accepted `GameAction`s in order.

Use a recorder/builder around `BoardState::apply_action` so only successfully applied actions are appended. The record must not accept arbitrary caller-supplied `GameEvent` outcomes.

#### P2-S2: Replay and public projection

This slice depends on P2-S1.

Replaying creates a fresh board from the recorded setup and applies the actions in order, failing with an indexed error if setup or an action is invalid. Record no implicit wall-clock timestamps; if an application needs timestamps, it can keep them in an outer metadata envelope.

Provide a redacted projection for review or export to a player. Build it from replayed transitions and `to_player_view` rather than serializing the authoritative board. Keep the authority record and the projection as distinct types so a caller cannot accidentally use the former as a wire event.

### Server integration

#### P2-S3: In-memory room recording

This slice depends on P2-S1 and P2-S2.

After core replay behavior is stable, each `Room` retains a `GameRecorder` that owns the current board and private record. Action application and log append happen in one operation so the in-memory board and record cannot diverge if validation fails. Do not expose a history endpoint in this phase. The server's current in-memory lifetime remains unchanged; archive persistence is Phase 3.

### Acceptance and verification criteria

- Replaying a complete valid record reaches a state equal to the original board, including turn, draw state, Flag grace, surviving piece IDs, and final result.
- Invalid setup, an illegal action, an action after game end, or an unsupported rules version returns a useful error with the relevant action index.
- Rejected commands are not recorded.
- Every accepted action type is replayed, including draw offer/rejection/acceptance and resignation.
- Redacted history serialization contains no `Piece`/rank for opponent pieces. Test both direct projections and JSON output.

## Phase 3: Add validated save and resume

**Dependencies:** P2-S1 and P2-S2. D4 is resolved.

#### P3-S1: Define versioned archive format

Use the replayable record as the first portable save format rather than serializing `BoardState` directly. Add a versioned `GameArchive` JSON envelope with independent format and rules versions, both initially `1`. Reject unknown versions and malformed input; provide no implicit migrations. Keep JSON encoding and decoding at the persistence boundary, outside rule execution.

### Restore flow

#### P3-S2: Validate and restore archive

This slice depends on P3-S1.

1. Check archive format and rules versions before interpreting fields.
2. Validate the initial deployment through `BoardState::setup`.
3. Replay actions in order using the canonical action API.
4. Reject the archive on any invalid action or inconsistent terminal state; do not partially return a board.
5. Return the restored authoritative board and recorder position only after complete validation.

For large matches, add checkpoints only after measuring replay cost. A checkpoint must be validated and tied to a log position; replay from the initial state remains the reference behavior. Never deserialize an unchecked `BoardState` into live use.

### Server persistence boundary

The archive is not, by itself, durable multiplayer recovery. A later server change must decide how to persist room codes, reconnect credentials or credential hashes, player deployments, archive data, connection generations, and expiry. Avoid writing raw reconnect tokens into match archives or public logs. Keep storage backend work out of `gotg-core`.

### Acceptance and verification criteria

- Round-trip an active match, a match with a pending draw offer, a Flag-grace position, and every terminal result.
- Reject unsupported format/rules versions, malformed coordinates, duplicate IDs/squares, invalid deployments, and illegal action sequences.
- Restored and uninterrupted games produce the same views and results for every subsequent action.
- Documentation states clearly that archives contain hidden deployments and must be protected as private data.

## Phase 4: Centralize legal-action guidance

**Dependencies:** none of Phases 1–3. This work depends on the current `PlayerView` contract and existing client helper, so it may be scheduled independently.

#### P4-S1: Core view-based query

The network client has only a `PlayerView`, so expose a legal-action query that can operate on that redacted data without reconstructing hidden ranks. Prefer a core API on `PlayerView` (or a core function taking `&PlayerView`) that returns legal destinations for one of the viewer's visible pieces.

The query should account for:

- the view's viewer being the active player;
- an in-bounds orthogonal adjacent destination;
- a source piece owned by the viewer;
- no friendly piece occupying the destination;
- no pending draw offer that suspends moves.

It may classify a destination as empty or occupied by an opponent because occupancy and positions are already public. It must not use or return the opponent's rank. Keep actual move submission validation in `BoardState::apply_action`.

#### P4-S2: Delegate client guidance

Update `gotg-client::is_legal_move_destination` to delegate to the core query so clients using the shared helper retain consistent guidance without duplicating rules. This slice depends on P4-S1.

**Acceptance and verification criteria:** compare generated actions with authoritative accepted/rejected moves over representative and boundary positions; verify all four board edges; verify draw-pending, wrong-turn, hidden source, and friendly-blocked cases; ensure JSON does not gain hidden rank data.

## Phase 5: Make random deployment reproducible

**Dependencies:** none of Phases 1–4. This work is isolated to the existing `gotg-client` deployment helper.

#### P5-S1: Add RNG-injected helper

Keep random deployment in `gotg-client`; it is a setup convenience, not a game rule. Add an RNG-taking function, for example `randomize_deployment_with_rng<R: rand::Rng + ?Sized>(..., rng: &mut R)`, and have the current convenience function delegate using the platform RNG. Do not add RNG use to `gotg-core`.

#### P5-S2: Verify reproducibility and targets

Use a seeded RNG in tests (for example `rand::rngs::StdRng` with `SeedableRng`) to prove that the same seed and existing placements yield the same completed army. Preserve current behavior: keep existing placements, fill the remaining roster multiset exactly once, use only unoccupied home-zone squares, and complete exactly 21 pieces. Verify both native and WebAssembly builds because random-number support is target-sensitive.

**Acceptance criteria:** identical seeds and starting deployments produce identical valid 21-piece rosters; existing placements remain unchanged; all new pieces occupy distinct home-zone squares. Native and Wasm builds succeed.

## Compatibility and rollout

- Publish the protocol v2 server and supported clients together. Older clients that cannot decode a new terminal result must be rejected safely.
- Deliver core and protocol support before the server command path, then add controls to the three current reference clients selected by D3. Future clients may omit the feature or choose different controls.
- Keep authoritative archive formats private and separate from public protocol messages. Do not expose a history endpoint or durable room recovery as part of this plan.
- P1-S1 precedes P1-S2, which precedes P1-S3. P2-S1 → P2-S2 → P2-S3; P3-S1 → P3-S2. P2 may start once P1-S1 is complete; P3 follows P2-S1 and P2-S2. Phases 4 and 5 are independent of Phases 1–3; within each, the S1 slice precedes S2.

## Privacy and security review

- Archives contain full deployments and accepted actions, so treat them as private authoritative data and do not send them to players during a match.
- Public history and normal client events must be derived through redacted views and must not identify hidden ranks.
- Validate restored archives before returning a live board. Never deserialize unchecked `BoardState` into use.
- Test serialized player-facing messages and history projections to ensure they contain neither full `BoardState` nor hidden ranks or archive contents.

## Risks and open decisions

- **Replay cost:** use the action log as the reference behavior; add checkpoints only if replay performance is measured to require them.
- **Durability:** server rooms remain in memory. Durable recovery, room credentials, and storage lifecycle need separate scope and design.

## Completion checks

- Each selected slice meets its acceptance criteria and has focused tests or target-specific verification.
- Run the repository verification suite documented in `AGENTS.md` after integration.
- Build the Wasm target when changes affect crates used by `gotg-web` or target-specific randomness.
- Review protocol/archive fixtures and confirm the privacy checks above pass.
- Confirm that unsupported protocol and archive versions fail safely.

## Status updates

- Keep this plan marked **PROPOSED — OUTSIDE MVP 1** until work begins; track each slice ID as not started, in progress, or complete.
- **P1-S1 complete:** added the canonical core action/transition API and resignation with compatibility wrappers.
- **P1-S2 complete:** added protocol v2 resignation, authoritative server handling, and shared client dispatch.
- **P1-S3 complete:** added confirmed resignation controls to all three current reference clients.
- **P2-S1 complete:** added versioned authoritative records and accepted-action recording in `gotg-core`.
- **P2-S2 complete:** added version-checked replay, indexed invalid-action errors, and a player-specific redacted history projection.
- **P2-S3 complete:** each server room now owns a recorder; only accepted actions enter its private record, with no history endpoint or durable storage.
- **P3-S1 complete:** added a strict JSON archive envelope with independent format/rules versions and malformed/unsupported-version checks.
- **P3-S2 complete:** archives now restore into a live recorder only after version, setup, and full action-log validation; coverage includes recoverable states, all terminal outcomes, and tampered inputs.
- **P4-S1 complete:** added a core view-based destination query with occupancy-only opponent classification and authoritative move-parity/privacy tests.
- **P4-S2 complete:** the shared client helper now delegates to the core query, with parity coverage across sources, board coordinates, and interaction states.
- **P5-S1 complete:** added `randomize_deployment_with_rng`; the existing helper now delegates using the platform RNG.
- **P5-S2 complete:** seeded tests prove repeatable, valid deployments that preserve prior pieces; native client tests and the Wasm web build both pass.
- Mark a feature implemented only after code and completion checks have been verified.
- Update the architecture only if delivered changes alter durable system boundaries or decisions. Do not add links from the architecture to this plan.
