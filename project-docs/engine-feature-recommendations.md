# GotG Engine Feature Recommendations

> **PROPOSED — OUTSIDE MVP 1**
>
> The existing-capabilities section describes the current engine. The recommendations below are future possibilities, not implemented features or release commitments.

## Current engine capabilities (MVP 1)

The `gotg-core` engine already implements the following:

- **Setup validation:** validates both complete rosters, home-zone placement, unique squares and piece IDs, and the chosen first player.
- **Movement and turns:** enforces one-square orthogonal moves, ownership, turn order, board bounds, and friendly-piece blocking.
- **Combat:** resolves the rank hierarchy and the Spy, Private, and Flag rules. Unit tests cover every pair of piece types.
- **Flag victory:** handles Flag capture and the back-rank arrival rule, including the opponent's final challenge opportunity.
- **Draw agreement:** supports offering, accepting, and rejecting a draw. An offer alone does not end the match.

The `gotg-client` crate already provides random deployment and player-view destination guidance. These are client-side helpers; the engine remains authoritative when validating moves.

## Proposed feature recommendations

Prioritize these features for the engine and its surrounding crates:

1. **Replayable game history** — Record accepted actions and outcomes so matches can be replayed and reviewed. Keep complete arbiter records separate from redacted player-facing events so hidden ranks are never exposed.
2. **Validated save and resume** — Add a versioned format for persisting and restoring authoritative game state, and validate state when restoring it. Continue sending clients only `PlayerView`, never the complete `BoardState`.
3. **Resignation** — Add an explicit resignation action and corresponding game-over reason. This is a useful match ending that the engine does not currently represent.
4. **Engine-derived legal actions** — Optionally expose legal destinations from a player's view, making `gotg-core` the single source of move-validation rules. The existing client helper can remain presentation guidance, while the engine validates submitted moves.
5. **Seeded deployment randomization** — If reproducible layouts are useful for tests or saved games, let the existing `gotg-client` random deployment helper accept an explicit RNG or seed. Keep this out of `gotg-core`, whose game rules remain deterministic.

The recommended first three additions are replay history, save/resume, and resignation. Treat alternate rules and clock-based endings as optional future extensions so classic play does not acquire rules implicitly.

## Deferred candidates for a future recommendations revision

These topics are excluded from the current implementation plan, not rejected as future work or declared outside the engine's responsibilities. Revisit them in a future feature-recommendations revision, deciding the appropriate system layer and scope before prioritizing them:

- **Additional game rules:** repetition draws, stalemate outcomes, move limits, and clocks. Rule changes may belong in `gotg-core`; clocks may also require protocol, server, and client behavior.
- **AI and product infrastructure:** AI search, frontend redesign, database selection, deployment infrastructure, and durable multiplayer room recovery. These span engine integration, client applications, and server operations.
- **Undoing accepted multiplayer actions:** define authority, history, and synchronization behavior across the server and clients before considering this for network play. Local analysis undo can be evaluated separately.
