# Engine Intelligence: Web and TUI Client Integration Plan

> **IN PROGRESS — PHASES 1 AND 2 WEB COMPLETE; TARGET: TBD (post-v0.2.0 candidate)**
>
> This is a follow-up client integration plan. It describes neither implemented behavior nor a release commitment.

## Goal

Bring the existing `gotg-intelligence` features to the browser and terminal clients, with `gotg-web` first: local solo practice against an agent, selectable policy level, reviewable smart deployment, and a watchable two-agent demo. Keep the two local agents' inputs private while letting the local demo display show both armies' ranks.

## Current codebase baseline

- `gotg-intelligence` already provides Practice, Standard, and Strong policies, finite budgets, validated deployment candidates, a human-versus-agent runner, a two-agent autoplay runner, a rank-masked `SpectatorFrame`, and a full-rank `DemoDisplayFrame` intended for local display.
- `gotg-desktop` integrates those features. Each agent still receives only its side's `PlayerView` and public observations. The local autoplay renderer uses `DemoDisplayFrame` to show both armies.
- `gotg-web` provides the `WebGame` wasm-bindgen controller. It supports local hot-seat and server-hosted play, and its `state_json()` sends only the current player view during play. The browser JavaScript owns HTTP/WebSocket transport and renders the current local and network flows. It does not depend on `gotg-intelligence` or expose an agent mode.
- `gotg-tui` supports local hot-seat and network flows using Crossterm and Ratatui. It does not depend on `gotg-intelligence` or expose an agent mode.
- `gotg-intelligence` has Wasm target support. Check its dependency and generated package impact in the actual Web build before release decisions.
- See [the architecture](architecture.md) for current crate boundaries and [the Engine Intelligence plan](engine-intelligence-implementation-plan.md) for the shared policy and desktop implementation.

## Scope

### In scope

- Browser local practice against Practice, Standard, or Strong intelligence.
- Browser smart deployment preview, reroll, and explicit acceptance, preserving manual placements.
- Browser two-agent autoplay with play, pause, step, and stop controls. The local demo display shows both armies' ranks.
- TUI local practice, smart deployment controls, and two-agent autoplay, using terminal-appropriate controls.
- Shared policy behavior through `gotg-intelligence`; client-specific controller state and presentation in each application.

### Out of scope

- Networked AI opponents, server-side agents, protocol changes, matchmaking, or remote demo spectators.
- Changing game rules or allowing a client to bypass `gotg-core` validation.
- Requiring desktop, web, and TUI to use identical interaction patterns or achieve feature parity in the same release.
- A strength rating, canonical strategy claim, or agent explanation based on private beliefs.

## Feature-specific constraints and decisions

- Browser and TUI agents receive only their own `PlayerView` and allowed public observations. Human/network player views stay redacted.
- Full-rank demo output is for local autoplay display only. Keep it out of network messages and policy inputs.
- Each client keeps local agent actions on the existing core-validated path. The protocol and server do not gain intelligence-specific messages.
- Keep deployment candidate preview state separate from accepted/manual placement state so rerolls cannot erase manual placements.
- Preserve deterministic seeds and finite budgets. Make the chosen level and budget visible in the local UI.
- Browser flow must work without a server. Existing network and hot-seat paths remain available.

## Proposed design

`gotg-web` composes the existing `WebGame` controller with `PracticeMatch` and `AutoplayMatch`. The browser UI exposes mode, policy level, budget, preview/accept/reroll, and playback controls. Controller JSON distinguishes ordinary player-redacted state from the local demo display state; it must never include a full-rank frame during a human or network match. Avoid putting HTML, browser storage, or DOM types in Rust policy code.

After the web path is stable, `gotg-tui` composes the same policy and runner APIs with terminal key bindings and text rendering. Do not route either client through the desktop UI or add presentation dependencies to the intelligence crate.

| Crate or component | Proposed change |
| --- | --- |
| `gotg-intelligence` | Reuse current policy and runner APIs. Add a UI-neutral API only if browser or TUI integration proves a concrete missing need. |
| `gotg-web` | Add Wasm dependency on `gotg-intelligence`, controller state and methods for practice/deployment/demo, and tests for state and visibility boundaries. |
| `crates/gotg-web/web` | Add browser controls and renderers for tier selection, candidate review, practice moves, and local autoplay. Keep network mode unchanged. |
| `gotg-tui` | Add local practice/deployment/demo state and terminal controls after web integration; retain its current hot-seat and network modes. |
| `gotg-core`, `gotg-protocol`, `gotg-server` | No planned changes. Existing rules validation and wire protocol remain authoritative. |

## Implementation phases

### Phase 1: Browser practice and smart deployment — Complete

- **Changes:** Add a browser-local choice between hot-seat and playing against intelligence. Expose level and finite budget selection. Add smart deployment preview, reroll, and accept to the browser controller/UI while preserving manual placements. Start the local practice runner only after the human deployment is accepted; generate a valid agent deployment through the existing policy.
- **Dependencies:** Current intelligence policy and runner APIs; verify the Wasm package build with the new dependency.
- **Acceptance criteria:** Controller and browser UI paths are implemented for each policy level. Controller tests verify candidate validation and manual-placement preservation, accepted setup, legal human moves, agent replies, side selection, and redacted views. Browser UI contains preview/accept/reroll/discard controls. Existing hot-seat/network flows remain in their prior mode branches. The browser was rendered and visually reviewed at desktop (1440×1000) and narrow (390×844) viewports. A Chrome DevTools session exercised practice setup, manual placement, preview, reroll, discard, accept, match start, a legal human move, and the intelligence reply; the opponent remained rank-masked.
- **Verification:** `cargo test -p gotg-web` (13 tests), `cargo clippy -p gotg-web --all-targets -- -D warnings`, and `cargo check -p gotg-web --target wasm32-unknown-unknown` passed. `sh crates/gotg-web/build.sh` generated both browser and npm bindings; the declarations include the new practice and candidate methods. `node --check crates/gotg-web/web/ui.js` and `node crates/gotg-web/web/match-library.test.mjs` passed. Chrome headless screenshots and live controller/UI interactions confirmed the desktop and narrow layouts and the local practice flow.

### Phase 2: Browser agent autoplay demo — Complete

- **Changes:** Add a browser-local two-agent demo with independently selectable levels, step/play/pause/stop controls, a clear presentation step cap, and a board renderer that shows both armies' piece artwork. Use a dedicated local display payload for ranks; keep it out of protocol calls and policy input.
- **Dependencies:** Phase 1 controller and browser UI integration.
- **Acceptance criteria:** The demo advances reproducibly, both sides' pieces and ranks render, pause/step/stop work, and a 500-step presentation cap is not reported as a game result. Neither policy receives the full-rank display frame. Existing network rendering remains redacted.
- **Verification:** cargo test -p gotg-web (15 tests) covers deterministic autoplay state and stepping, independently selected levels, full-rank display scoped to demo state, empty local protocol output, network mode without demo data, and the nonterminal 500-step cap. cargo clippy -p gotg-web --all-targets -- -D warnings, cargo fmt --all -- --check, and sh crates/gotg-web/build.sh passed; node --check crates/gotg-web/web/ui.js and node crates/gotg-web/web/match-library.test.mjs passed. Chrome review at 1440×1000 and 390×844 confirmed both armies' ranks render without narrow viewport overflow. Live controls confirmed one-step advancement, continuous Play, Pause holding the step count, Step while paused, and Stop returning to setup.

### Phase 3: TUI intelligence flows — Implemented

- **Changes:** Add a TUI-local choice for human-versus-agent and two-agent demo. Add level/budget controls, smart deployment preview/reroll/accept, human move flow, and autoplay controls using Ratatui/Crossterm conventions. Show both armies' ranks in the local demo view only.
- **Dependencies:** Shared crate APIs and verified behavior from Phases 1 and 2; reuse behavior, not browser presentation.
- **Acceptance criteria:** TUI users can play against all tiers and watch two agents; candidate acceptance and reroll preserve manual placements; both armies appear in autoplay; local human and network views retain their existing visibility boundaries.
- **Verification:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` passed. The 14 TUI tests cover all policy levels for both human sides, redacted practice views, smart deployment preview/reroll/discard preservation, deterministic autoplay with both armies visible, the nonterminal step limit, and rendering at 80×24 and 120×40. PTY runs at 80×24 reached practice setup; a 120×40 run started and stepped the two-agent demo and stopped it. The existing network entry path displayed its expected connection error because no server was running. Existing hot-seat deployment/handoff regression tests passed.
- **Manual review:** **Passed.** The Phase 3 TUI implementation was manually reviewed. The observed piece ownership color/label distinction issue was fixed with owner markers and contrasting colors. Other UI and display followups remain deferred for separate future work; they do not change the Phase 3 review result.

## Compatibility and rollout

This plan requires no protocol or server release change. The web Wasm package gains a dependency on the shared intelligence crate and should be built and tested before publishing the package. TUI can ship independently of web and desktop. A client without these integrations continues to play as before. Release notes should state which local client flows are included rather than imply client parity.

## Privacy and security review

`WebGame::state_json()` must continue to expose only a player-redacted view for human/network play. If autoplay needs rank display, return it only in an explicitly local demo phase and never send it to the server. TUI follows the same rule: policy APIs receive `PlayerView`, not the full recorder. Test both policy inputs and serialized web/controller output; test that no demo-only payload is reused for commands or server messages.

## Risks and open decisions

- The web controller currently owns a `ClientSession`; integrating `PracticeMatch` and `AutoplayMatch` may need an explicit local-mode enum to prevent accidental mixing with network state.
- Wasm dependency size and build time should be measured after adding `gotg-intelligence`; keep the policy free of native-only dependencies.
- Browser-generated deployment previews need a clear provenance shape so the UI can retain manual pieces through rerolls.
- Confirm whether the browser autoplay demo should reveal both armies immediately (desktop behavior) or offer a rank-masked display toggle as well.
- Terminal dimensions constrain board/art presentation; use text labels and ensure controls remain discoverable on smaller terminals.
- Human playtesting should calibrate the tier descriptions; do not infer ratings from a small self-play sweep.

## Completion checks

- Run the repository formatting, workspace Clippy, and workspace test commands from `AGENTS.md`.
- Verify `cargo check -p gotg-web --target wasm32-unknown-unknown` and the documented web package build.
- Run the browser JS test suite and manually exercise local modes, saved formations, and unchanged network mode.
- Run TUI mode/state tests and PTY smoke checks at more than one terminal size.
- Review browser serialized state, protocol payloads, and TUI views for the required rank boundaries.

## Status updates

Phases 1 and 2 are complete, including browser visual and interaction review. Phase 3 implementation, verification, and manual review are complete. The observed piece ownership distinction issue is fixed; remaining UI and display followups are deferred for separate future work. Update [the architecture](architecture.md) only when delivered work changes durable system boundaries or decisions.
