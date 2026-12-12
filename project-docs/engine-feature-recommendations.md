# GotG Engine Feature Recommendations

> **IMPLEMENTED — MVP 2 ENGINE CAPABILITIES**
>
> This recommendation set has been implemented. The deferred candidates below remain possible future work, not committed features or release promises.

## Current engine capabilities (MVP 2)

The `gotg-core` engine already implements the following:

- **Setup validation:** validates both complete rosters, home-zone placement, unique squares and piece IDs, and the chosen first player.
- **Movement and turns:** enforces one-square orthogonal moves, ownership, turn order, board bounds, and friendly-piece blocking.
- **Combat:** resolves the rank hierarchy and the Spy, Private, and Flag rules. Unit tests cover every pair of piece types.
- **Flag victory:** handles Flag capture and the back-rank arrival rule, including the opponent's final challenge opportunity.
- **Draw agreement:** supports offering, accepting, and rejecting a draw. An offer alone does not end the match.
- **Canonical actions and resignation:** `BoardState::apply_action` handles moves, draw decisions, and resignation through one transition path. Either player may resign during an active match, and the opponent wins.
- **Replayable history:** `GameRecorder` retains accepted actions, `GameRecord` replays and validates them, and `public_history` creates a rank-redacted player-specific projection.
- **Validated archives:** `GameArchive` encodes private initial deployments and accepted actions in versioned JSON, then restores only after setup validation and complete replay. This is a portable core archive API, not durable server room recovery.
- **Legal-move guidance:** `PlayerView::legal_move_destinations` calculates view-based destinations without revealing opponent ranks; authoritative actions are still validated by the core.

The `gotg-client` crate provides platform-random deployment and an RNG-injected helper for reproducible layouts. Randomness remains outside `gotg-core`.

## Recommendations delivered in MVP 2

This revision's five recommendations are complete:

- Replayable, redacted history backed by authoritative accepted-action records.
- Versioned private game archives with validated restore. Server rooms themselves remain in-memory and are not recovered from these archives automatically.
- Resignation in core transitions, protocol version 2, server handling, shared client behavior, and the three current reference clients.
- Legal-destination guidance from a redacted `PlayerView`, with authoritative validation retained in `gotg-core`.
- Reproducible deployment through an RNG-injected `gotg-client` API, while the convenience helper continues to use the platform RNG.

The engine feature plan is complete. Future recommendations should be written as a new revision so delivered capabilities are not presented as proposals again.

## Deferred candidates for a future recommendations revision

These topics were deliberately deferred from MVP 2. They are not rejected or declared outside the engine's responsibilities. Revisit them in a future recommendations revision, deciding the appropriate system layer and scope before prioritizing them:

- **Additional game rules:** repetition draws, stalemate outcomes, move limits, and clocks. Rule changes may belong in `gotg-core`; clocks may also require protocol, server, and client behavior.
- **AI and product infrastructure:** AI search, frontend redesign, database selection, deployment infrastructure, and durable multiplayer room recovery. These span engine integration, client applications, and server operations.
- **Undoing accepted multiplayer actions:** define authority, history, and synchronization behavior across the server and clients before considering this for network play. Local analysis undo can be evaluated separately.
