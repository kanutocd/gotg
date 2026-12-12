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

## Follow-up findings for the next MVP sketch

The items below were identified after the MVP 2 plan was marked complete. They are candidates for a future implementation plan, not additions to the completed plan.

### Fix before calling the current multiplayer baseline sound

These are implementation defects or reliability gaps, rather than new engine features:

- **Web room creation uses the wrong protocol version.** [`ui.js`](../crates/gotg-web/web/ui.js) sends version 1 when creating a room, while [`RoomManager::create`](../crates/gotg-server/src/lib.rs) accepts only the current protocol version, which is 2. This breaks web-client room creation; joining an existing room uses a separate request path.
- **The health endpoint reports stale protocol metadata.** [`health()`](../crates/gotg-server/src/main.rs) reports protocol version 1 although [`PROTOCOL_VERSION`](../crates/gotg-protocol/src/lib.rs) is 2. Monitoring and diagnostics can therefore report the wrong version.
- **Native clients do not clearly detect or recover from a dropped WebSocket.** The [`NetworkConnection` worker](../crates/gotg-client/src/lib.rs) exits on socket closure without emitting a connection-closed event. The server accepts reconnects with the room token while the room remains in memory, but the native clients do not automatically reconnect or present a timely disconnected state.
- **Add behavioral coverage for the web create-room flow.** CI checks `ui.js` syntax, but that does not catch a protocol-version mismatch between the browser host and server.

### Strong MVP 2 product candidates

These build on delivered engine APIs and belong in the server or client product layers:

- **Player-facing match history and replay.** The core can record, replay, archive, and redact match history, but the server has no history endpoint and the clients have no saved-history or playback flow. Decide whether to provide local export/import, server-hosted history, or both. Archives contain hidden deployments and require strict privacy controls. Replay and match-history features are also advertised by [Henerals](https://henerals.com/) and [Game of the Generals Mobile](https://apps.apple.com/us/app/game-of-the-generals-mobile/id1538299546).
- **Saved deployment formations.** The clients can randomize a deployment but cannot save and reuse a player's custom layout. Start with local, user-controlled storage if useful; keep roster and position validation in `gotg-core`. [Henerals](https://henerals.com/) advertises saved formations, and [Game of the Generals Mobile](https://play.google.com/store/apps/details?id=com.mawkins.gotg) lists army settings.
- **Optional time controls.** Timed modes could reduce stalled online matches and give players a choice of pace. Make clock rules explicit and server-authoritative, and keep them out of classic play unless selected. [Henerals](https://henerals.com/) currently presents Blitz, Rapid, and Classic modes with different durations.

### Nice later, outside the engine

Keep these visible for the next product-oriented MVP sketch. They may improve onboarding and solo play, but they do not belong in `gotg-core`:

- **Guided onboarding and an in-app rank/rules reference.** The docs explain the rules, but a short interactive lesson and searchable rank guide could help new players learn inside the web client. Henerals offers a guided lesson and rank guide.
- **Solo practice against an AI.** This could help players practice without finding an opponent. Put AI policy in a separate application or crate that uses the engine; keep decision-making out of the deterministic rules core. Game of the Generals Mobile advertises play against AI.
