# GotG Engine Feature Implementation Plan — MVP 3

> **PHASE 3 IMPLEMENTATION DELIVERED — VALIDATION INCOMPLETE — TARGET: MVP 3**
>
> Phases 1 and 2 are implemented. Phase 3 code is delivered, but its live completion-to-reload acceptance check remains outstanding. This plan does not imply a release commitment and follows the reusable structure in [the implementation plan template](implementation-plan-template.md).

## Goal

Give players a lightweight way to reuse their own formations and revisit completed network matches, starting with the web client. Use existing core validation and redacted history APIs; keep persistence local and player-controlled for this milestone.

## Current codebase baseline

- `gotg-core` validates deployments and provides `GameRecorder`, `GameRecord`, `GameArchive`, and player-specific `PublicGameHistory` projections. Private records and archives include both complete deployments and must not be sent to a player.
- `gotg-server` owns active room recorders and emits player-specific views, public challenge results, and a redacted completed-history event. Its room state is in memory.
- `gotg-client` now provides a versioned `SavedFormation` value that uses core setup validation for exact roster, unique square, bounds, and home-zone checks.
- `gotg-web` saves, loads, repositions, overwrites, and deletes formations in browser local storage. It also stores validated player-specific completed histories and provides local listing, replay, and deletion. Browser storage is untrusted input.
- The native TUI and desktop clients are independent reference clients. MVP 3 uses the web client as the first delivery target; it does not require native feature parity.
- MVP 2 is complete and remains labeled complete. This proposal does not revise its scope or status.

## Scope

### In scope

- A versioned, player-owned saved-formation format and web UI to save, select, replace, and delete formations.
- Validation of loaded formations before use, including schema/version handling and complete roster/home-zone checks.
- A protocol mechanism for each participant to receive a redacted replay history after a completed network match.
- Local browser storage and a web match-history/replay flow for those player-specific histories.
- Privacy and regression tests proving the opponent's hidden ranks are absent from delivered and persisted history.

### Out of scope

- Account systems, cloud synchronization, server-side player profiles, and durable match storage.
- Recovering a room or match after the server process loses its in-memory state.
- Sending or storing complete `GameRecord` or `GameArchive` values in client-facing messages or browser storage.
- Required feature parity for TUI and desktop.
- Time controls, AI, guided onboarding, and changes to classic game rules.

## Feature-specific constraints and decisions

- Browser storage is scoped to the current browser profile and device. The UI must describe saved data as local to this browser.
- Use an explicitly versioned JSON shape for saved formations. Unknown versions and malformed entries must fail visibly and safely; never silently reinterpret them.
- A formation is the current player's 21 pieces and positions only. Validate it through existing core setup validation before use.
- A replay history is a per-player public projection. The authoritative private record remains inside the server. The server builds a different redacted history for each participant.
- Keep browser persistence behind small functions in the web client. Do not add a database, account dependency, or general persistence framework.
- A completed-history event changes the wire contract. Plan for `PROTOCOL_VERSION` to move from 2 to 3 and release the server and web client together, unless implementation proves a compatible extension that fits existing version checks.

## Proposed design

| Crate or component | Proposed change |
| --- | --- |
| `gotg-core` | Reuse setup validation and `GameRecorder::public_history`; add an API only if the integration demonstrates a specific missing capability. Never serialize the private recorder to a client. |
| `gotg-protocol` | Add a versioned completed-match event containing the receiver's redacted history, with serialization and privacy tests. |
| `gotg-server` | On match completion, derive one public history per player from the authoritative recorder and send only the matching projection to each connected player. Do not retain completed matches beyond the existing room lifetime. |
| `gotg-client` | Add shared, UI-neutral validation/serialization helpers for a versioned saved formation only if both are needed by web behavior; avoid owning browser storage. |
| `gotg-web` | Provide local formation storage and management UI; persist received player-specific completed histories; offer a list and deterministic step-through replay UI. |
| `gotg-tui`, `gotg-desktop` | No required change in this milestone. They may consume the new protocol event compatibly when independently prioritized. |

The history event should carry replay data sufficient to render the public views and outcomes. It must not carry initial private deployments, hidden piece variants, or the complete `GameArchive`. During implementation, confirm the current public-history types meet those needs before designing a second representation.

## Implementation phases

### Phase 1: Saved formation format and web storage

**Status: Implemented.**

- **Changes:** Define a versioned formation JSON shape containing a display name and the player's own deployment. Add validation on load/use, local browser persistence, and web controls to save the current complete deployment, choose a saved formation, overwrite it, and delete it. Allow export/import only if it can use the same validated format without expanding the UI flow substantially.
- **Dependencies:** None. Reuse existing roster and setup validation.
- **Acceptance criteria:** Valid formations can be saved and reused after page reload; malformed, unsupported, incomplete, duplicate-square, or out-of-zone data cannot enter a match; deletion and storage-unavailable errors are communicated clearly; storage contains only the current player's army.
- **Verification:** Unit-test format/version and validation boundaries; exercise save/reload/select/delete in a browser; inspect the browser storage payload.

### Phase 2: Redacted completed-match protocol event

**Status: Implemented.**

- **Changes:** Add a versioned protocol event for completed public history. At completion, the server derives `public_history(White)` and `public_history(Black)` separately and delivers only the corresponding one to each connected player. Update protocol version metadata and the web client together.
- **Dependencies:** Phase 1 is independent; this phase depends on confirming `PublicGameHistory` is sufficient for client replay and wire serialization.
- **Acceptance criteria:** Each participant receives a complete, replayable history after a completed network match; payloads are player-specific; neither projection reveals opponent ranks beyond public game outcomes; disconnected recipients do not cause the server to leak the other projection or fail the match transition.
- **Verification:** Protocol serialization tests; server tests that inspect both players' payloads; tests for finished games, resignation, and a player disconnect; JSON assertions that hidden enemy ranks and private initial setup are absent.

### Phase 3: Local match library and replay UI

- **Changes:** Store each completed redacted history locally in the browser. Add a match list with outcome and date metadata supplied or captured by the web client, plus a replay view that steps through public events and board views. Add deletion and handle unsupported stored versions.
- **Dependencies:** Phase 2.
- **Acceptance criteria:** A completed match remains reviewable after reload; replay advances only through recorded public events; deleting a history removes it from local storage; unsupported or corrupt records do not break setup or other history entries.
- **Verification:** Test replay progression and storage parsing; browser-test completion-to-history, reload, replay, and delete; inspect stored payloads for rank privacy.

## Compatibility and rollout

The completed-history event requires a coordinated protocol/server/web release. The expected change is `PROTOCOL_VERSION` 2 to 3; confirm this during implementation if the wire shape changes. Older clients may not understand the event and should continue to receive the existing completion view/result where protocol design permits. Saved formations are local data and must carry their own format version independently of the network protocol.

Do not claim cloud backup or cross-device history. If persistence is cleared or unavailable, live matches must still work; saving a formation or history is a convenience, not a prerequisite for game rules or match completion.

## Privacy and security review

- Keep `GameRecorder`, `GameRecord`, and `GameArchive` private to the server/core boundary.
- Derive independent `PublicGameHistory` payloads for White and Black and test the actual serialized messages, not only the core projection helper.
- Ensure a client cannot request or select the other player's projection.
- Store only a player's own formation and their received redacted history in browser storage. Explain that local data is visible to anyone with access to that browser profile.
- Validate all imported or restored formation/history data before rendering or using it. Treat local storage as untrusted input.

## Risks and open decisions

- Confirm whether `PublicGameHistory` can be serialized through the protocol without exposing internal/private fields and whether replay can render from its snapshots directly.
- Choose whether stored replay timestamps come from the browser or server. They are display metadata, not authoritative game state.
- Define behavior when the match ends while a player is disconnected. The server currently keeps only in-memory room state; MVP 3 does not promise delivery after room loss. A delivery acknowledgment/retrieval protocol may be a later scope decision.
- Browser storage can be cleared, quota-limited, or unavailable. Handle these cases without affecting live play.
- Decide whether formation import/export is included in Phase 1 after the basic save/reuse UX is concrete.

## Completion checks

- Follow the workspace formatting, Clippy, test, and Wasm checks in `AGENTS.md`.
- Verify the coordinated protocol version and generated docs/examples.
- Perform the browser storage and network replay checks listed in the phase acceptance criteria.
- Review serialized protocol and browser storage fixtures to confirm the privacy constraints.

## Status updates

Phase 1 is implemented: saved formations use a versioned shared format, core-backed validation, local browser storage, and web controls for save, load, overwrite, and delete. A controller regression test verifies malformed JSON, unsupported versions, incomplete rosters, duplicate squares, and out-of-zone pieces are rejected without changing the active deployment.

Phase 2 is implemented: protocol version 3 carries a redacted `CompletedHistory` event; the server derives independent histories for White and Black after every terminal action; and the shared client validates the history version, viewer, and terminal final view before retaining it. The Wasm controller exposes the received history as JSON for the local match library.

Phase 1 verification passed: `cargo fmt --all -- --check`; focused client/web tests and Clippy; the Wasm web build; JavaScript syntax checking; and the browser flow for save, reload, select, overwrite, and delete. The stored payload contained only `format_version`, `name`, and the player's 21 pieces. A simulated storage quota error was shown to the player. Full-workspace tests and Clippy passed in a temporary copy using the checksum-matching `wgpu-core` crate archive because the local Cargo source for that dependency was corrupted; Clippy reported one upstream `wgpu-core` lint-expectation warning.

Phase 2 verification passed: protocol serialization tests confirmed the version 3 envelope, replay contents, and hidden-rank redaction in every snapshot for each viewer. Server tests confirmed separate recipient histories and that a disconnected recipient neither receives another player's history nor prevents the connected player's resignation from completing. The web-controller test confirmed the received player-specific history is available as JSON. The affected protocol, client, web, and server crates passed their tests and Clippy checks.

Phase 3 implementation is delivered: the browser stores completed player-specific histories in versioned local storage, validates records through the Wasm controller, lists outcomes and capture dates, and steps through recorded public views/events. Individual deletion is supported, and unsupported or corrupt records are skipped with a visible notice while other saved matches remain available. The finished screen waits for the server's completed-history event before claiming local persistence. Full phase completion is pending the live completion-to-reload acceptance check.

Phase 3 code checks passed: `cargo +stable fmt --all -- --check`, `cargo +stable clippy --workspace --all-targets -- -D warnings`, `cargo +stable test --workspace`, the Wasm browser build, `node --check crates/gotg-web/web/ui.js`, and `node crates/gotg-web/web/match-library.test.mjs` (three tests). Browser checks covered loading a valid history alongside a corrupt record, replaying backward and forward, deleting a saved record, and confirming local storage removal. The Node regression suite covers waiting for a completed history, save/reload, duplicate delivery, corrupt-record isolation, deletion, and unsupported store versions. The required two-player live completion-to-reload browser flow remains unverified: the computer-use browser host was unavailable on repeated inventory checks. Workspace tests and Clippy both passed with Rust stable 1.100.0; the server WebSocket integration test required permission to bind localhost. An earlier Rust 1.99.1 test attempt had crashed internally while compiling `image`, but that failure did not reproduce on stable.

Phase 3 acceptance is not yet complete because browser-driven completion-to-history, reload, replay, and delete have not been verified together against a live server. The supported browser control host is currently unavailable. Update this status when that check can run; do not mark Phase 3 implemented until every acceptance criterion is verified. Update [the architecture](architecture.md) only if delivered behavior changes durable system boundaries or decisions.
