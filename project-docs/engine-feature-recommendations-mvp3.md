# GotG Engine Feature Recommendations — MVP 3

> **PROPOSED — TARGET: MVP 3**
>
> This is a product-focused proposal based on the MVP 2 codebase. It is not evidence of implemented behavior or a release commitment. The detailed sequencing is in [GotG Engine Feature Implementation Plan — MVP 3](engine-feature-implementation-plan-mvp3.md).

## MVP 3 intent: player continuity and review

MVP 2 completed core APIs for recording, replaying, archiving, and redacting games, and clients can create randomized deployments. Players still cannot keep a preferred deployment or revisit a completed match through a client workflow. MVP 3 should connect these existing capabilities to a useful player-facing experience, with the web client as the first product target.

This milestone should remain a client and protocol integration effort. It should not expand the responsibilities of `gotg-core` unless implementation reveals a concrete missing rule-neutral API.

## Recommended MVP 3 capabilities

### 1. Save and reuse deployment formations

Let a player name, save, edit, select, and delete their own deployment formations. Start with local browser storage in `gotg-web`; keep the data versioned and validate the complete roster and home-zone placement with existing core setup rules before applying a saved formation. Saving is an explicit user action, and a saved formation contains only that player's own pieces.

The storage format should be portable JSON where practical, so players can export or back up formations without accounts. Other clients may adopt the format independently; MVP 3 does not require client feature parity.

### 2. Keep a local player match history with replay

After a server-hosted match ends, let each web player review and replay the match from their own perspective. Build on `GameRecorder::public_history` and the existing redacted history types. Persist only the player's redacted projection in local browser storage; never place a full `GameRecord` or `GameArchive` in a player-facing event or browser history store.

The history should identify match outcome and replayable public events without requiring accounts or a permanent server database. The server remains authoritative while the room exists. Durable room recovery, cross-device synchronization, and social/profile features are separate decisions.

## Prioritization and boundaries

1. Saved formations are the lower-risk first delivery and immediately support repeat play.
2. Match history and replay follow, because they require a versioned protocol change and careful privacy review.
3. Optional time controls remain a future candidate. Clocks change match semantics and require server-authoritative timing across clients.
4. Guided onboarding and solo AI remain outside the engine and outside this milestone's scope; retain them in the future product backlog.

The proposal intentionally favors local player-controlled persistence over accounts or server storage. If the product later needs cross-device continuity, first decide identity, retention, deletion, and data-access rules in a separate plan.

## Success criteria

- A player can reuse a valid saved formation in a later web match, and invalid or incompatible saved data is rejected safely.
- A completed network match appears in each participant's local history as a player-specific replay.
- A history payload and its persisted copy reveal no opponent rank except information already made public through challenge outcomes and play.
- Clearing local browser data removes locally stored formations and match history; no account or server persistence is implied.
- The live server remains the authority for accepted actions and final results.
