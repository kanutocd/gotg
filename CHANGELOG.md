# Changelog

This file records released behavior and meaningful changes prepared for the next release.

## Unreleased

### Added

- The server closes sockets with code 4001 (room or token rejected) or 4002 (seat taken by a newer connection), and pings every 20 seconds.
- `NetworkStatus::Rejected` and `NetworkStatus::SeatTaken`.

### Fixed

- Native clients no longer reconnect in a loop with a rejected token.
- Reconnecting to a finished match resends the completed history.
- The browser client reconnects after a dropped socket and offers to rejoin after a reload.

## `0.3.4`

### Added

- Standard and Strong remember what challenges reveal about enemy pieces. Probers test unidentified pieces, Privates go after suspected Spies, and weak pieces sometimes advance as a bluff.

### Changed

- AI moves at Standard and Strong differ from `0.3.3`. More agent-versus-agent games reach the 500-step limit. Practice is unchanged.

### Fixed

- Standard and Strong no longer attack unidentified pieces with their Flag.

### Compatibility

- Public Rust APIs from `0.3.3` are unchanged.
- The wire protocol remains version 3 and the game rules version remains 1.

## `0.3.3`

### Added

- Simplified board-sized piece art with font-free labels, used on the desktop and browser boards. Deployment previews keep the full art.

### Fixed

- The desktop app now renders the names on the full piece art.
- The desktop board scales with the window, pieces keep their 3:2 shape, and the side panel wraps and scrolls instead of clipping.
- The terminal board and its mouse targets scale with the terminal size, and menu screens are centred.

## `0.3.2`

### Added

- AI pieces are classified by combatant role (`PieceRole`), and automated deployment builds formations from named opening strategies (`DeploymentStrategy`).
- The two-agent demo lets you choose a deployment candidate for White and for Black before starting the game, in the TUI, desktop, and browser apps.
- The apps show the strategy name with each Smart deployment and demo formation.
- `start_practice_seeded` reproduces a practice match from a seed.

### Changed

- Practice uses Linear Assault; Standard and Strong move to another strategy on each reroll. Formations and AI moves differ from `0.3.1`.
- Automated formations leave no more than two empty squares side by side, and keep at least one Spy and three Privates off the back row. Manual placements are never moved.
- Standard and Strong stop advancing into the enemy half once both of their four- and five-star Generals are gone and they are outnumbered.
- The practice opponent draws a new seed for each match, so its formation and moves vary.
- The browser and desktop setup screens show "First move" as a setting for every new match, not only hot-seat.

### Compatibility

- Public Rust APIs from `0.3.1` are unchanged; this release only adds to them.
- The wire protocol remains version 3 and the game rules version remains 1.

## `0.3.1`

### Added

- `gotg_client::local_play`, shared practice setup, Smart deployment, and the two-agent demo with its 500-step limit.

### Changed

- The desktop, TUI, and browser apps no longer depend on `gotg-intelligence` directly; `gotg-client` does, so it is now published first.
- The Practice AI no longer rewards advancing its own Flag. All AI tiers now take a Flag move that wins immediately, so AI moves differ from `0.3.0`.
- CI now runs `scripts/check.sh`, which adds the browser JavaScript tests and a rustdoc warning check.

### Fixed

- Hidden opponent ranks could be inferred from piece IDs in hot-seat and local intelligence matches. Local IDs now derive from each piece's starting square. Server-hosted matches were not affected.
- When a Flag was awaiting its final challenge, the opponent could win by moving their own Flag to the far back rank. The waiting Flag now wins if it survives that turn.
- `GET /rooms` listed every room, including full and in-progress matches. It now lists only rooms with a free seat.
- Desktop autoplay sped up whenever the window repainted, such as while the mouse moved. It now waits 450 ms between steps.

### Compatibility

- The wire protocol remains version 3 and the game rules version remains 1.
- A recorded match that ended in the Flag race described above now replays with the corrected winner.

## `0.3.0`
### Added

- Added `gotg-client::DeploymentDraft` for editable, validated deployments and integrated it into `gotg-desktop`. Manual placement, movement/removal, random completion, and smart candidate acceptance now remain editable until explicit finalization in hot-seat, network, and practice modes.
- Added the `gotg-intelligence` proposal and local-runner crate in implementation-plan Phases 1 and 2: reproducible deployments, player-safe move proposals, human-versus-intelligence practice, and local agent autoplay with both armies' ranks visible in the demo display.
- Added `Practice`, `Standard`, and `Strong` policy presets in Phase 3. Standard adds formation coverage and rank-aware movement; Strong adds broader formation scoring and public challenge-outcome adjustments. All presets use finite candidate and recent-history budgets with player-safe inputs.
- Added browser-local practice setup in `gotg-web`, with policy level and budget selection plus smart deployment preview, reroll, acceptance, and discard.
- Added a browser-local two-agent demo with independently selected policy levels, full-rank local display, and Play, Pause, Step, and Stop controls. The 500-step cap is a presentation limit and does not declare a game result.
- Added TUI-local intelligence practice with selectable side, policy level, budget, and first player; smart deployment preview, reroll, acceptance, and discard; and a two-agent demo with play, pause, step, and stop controls. Full ranks are shown only in the local demo, which has a nonterminal presentation step limit.
- Made TUI piece ownership easier to distinguish with `W:` / `B:` labels and contrasting white / cyan text, while keeping hidden opponent ranks masked.

### Implementation status

- Deployment workflow Phase 1 implementation and automated checks pass; desktop manual UI review is still pending. Phases 2 and 3 have not started.
- Phase 3 policy API, desktop tier selection, and a repeatable calibration procedure are implemented. Broader seeded runs and human playtesting remain; this entry does not claim the full feature plan is complete.
- Web Phase 1 controller and browser UI implementation pass crate, Wasm, package-build, and JavaScript syntax checks. Chrome review covered practice setup, smart deployment preview/reroll/discard/accept, a human move and intelligence reply, and desktop/narrow viewport layouts.
- Web Phase 2 autoplay passes controller and browser checks, including deterministic stepping, rank separation, controls, and desktop/narrow viewport review.
- TUI Phase 3 passed workspace formatting, Clippy, tests, and manual review. PTY smoke checks at 80×24 and 120×40 reached practice setup and started/stepped/stopped the two-agent demo; the unchanged network path reported the expected connection error with no server running. Automated checks cover hot-seat regressions, practice setup across all levels and both human sides, redacted views, smart deployment preservation, deterministic autoplay, and narrow/wide terminal rendering. The observed piece ownership distinction issue is fixed; remaining UI and display followups are deferred for separate future work.
- Phase 2 desktop flows are implemented and have automated checks. Manual visual review remains an optional follow-up because no computer-use app surface was available during implementation.

## `0.2.0`
### Added

- Canonical game actions, accepted-action recording, deterministic replay, validated private archives, and player-specific public match histories.
- Player-view legal-move guidance and reproducible deployment randomization.
- Resignation across the rules engine, protocol, server, and reference clients.
- Versioned saved formations in the web client, validated before use and stored locally.
- Player-specific completed-match histories delivered by the server and a browser-local match library with replay and deletion.
- Architecture, development, operations, and quickstart documentation for the expanded workspace.

### Compatibility

- The wire protocol moved from version 1 in `v0.1.3` to version 3. Version 2 added resignation; version 3 adds player-specific completed-match history delivery. The protocol does not negotiate versions, so clients and server must use the same version.
- Workspace crates and the npm package are aligned at `0.2.0`, and internal crate dependency requirements target the same version.

### Not included

- Engine Intelligence, AI opponents, agent-versus-agent demos, guided onboarding, and an in-app rank/rules guide remain proposed work. See [the Engine Intelligence sketch](project-docs/engine-intelligence-sketch.md).
- Time controls, cloud history sync, and durable server-side room or match storage are not part of this change set.

## `v0.1.3` — current 0.1.x baseline

The latest tagged 0.1.x release provides the classic rules engine and setup validation, shared client and versioned protocol v1, hot-seat and network play, an authoritative room server, TUI, native desktop and browser clients, and shared piece artwork. Room state is held in server memory. The README at the tag documents the user-facing baseline and startup flows.

The 0.1.x line is pre-1.0. It should not be read as a guarantee that every public API or wire contract is stable; the next release notes should call out compatibility changes explicitly.
