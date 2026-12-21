# Deployment Configuration Workflow Plan

> **PHASE 1 IMPLEMENTED AND MANUALLY VERIFIED — PHASE 2 IMPLEMENTED AND REVIEWED — PHASE 3 NOT STARTED — TARGET: TBD**
>
> This plan describes proposed behavior, not implemented behavior or a release commitment.

## Goal

Give players in `gotg-desktop`, `gotg-web`, and `gotg-tui` one consistent deployment lifecycle for local hot-seat, network, and practice against intelligence. Players can combine manual placement with random or smart completion, continue editing the resulting draft, and explicitly finalize only when they are satisfied.

## Current codebase baseline

- `gotg-client` provides roster-aware manual placement and random completion helpers, plus UI-neutral provenance-aware `DeploymentDraft` operations for place/move/remove, automated reroll, candidate application, and validated finalization. Manually placed and manually moved pieces are protected while automation-generated placements can be replaced. The draft also tracks repeated roster pieces correctly when determining the next unplaced piece.
- `gotg-web` uses `gotg-client::DeploymentDraft` for local hot-seat, network, and practice setup. Random and Smart can fill unplaced pieces and reroll automation-generated placements while preserving manual and manually moved pieces. Smart setting changes and Previous/Next apply candidates directly to the draft. Pieces can be placed, selected and moved, or dragged to another empty home square; removal and whole-draft discard require confirmation. Explicit Finalize / Confirm is enabled only for a complete valid deployment. Network submission occurs only after finalization. Saved formations remain supported.
- `gotg-desktop` keeps deployment drafts editable and has an explicit finalize action in hot-seat, network, and practice. During setup, players can place a piece by clicking an empty square and move any placed piece either by selecting it and clicking an empty square or by dragging it there. It also supports confirmed removal, random reroll, and Smart deployments applied directly to the draft. Smart level/budget changes and Previous/Next apply another candidate to the automated portion. Discard deployment asks for confirmation. The screen shows the placed count and next unplaced piece; it does not separately label the number of unplaced pieces or the count of automated pieces eligible for reroll.
- `gotg-tui` advances when manual placement or random completion reaches the full roster. Smart deployment is available in practice, and accepting its candidate starts the practice match immediately.
- Deployment validity is checked through the existing client/core path. Network deployment is sent in the existing versioned `Deploy` command; the server remains authoritative.
- See [the architecture](architecture.md) for crate boundaries, client ownership, and privacy invariants.

## Scope

### In scope

- The same deployment draft semantics in local hot-seat, network, and practice against intelligence for all three reference clients.
- Manual placement of unplaced pieces and repositioning of any deployed piece, whether manually placed or automated, before finalization.
- Random or smart completion of unplaced pieces and rerolling of automation-generated placements while preserving manually placed and manually adjusted pieces.
- Confirmation before removing any placed piece, whether it was manually placed or automated.
- Smart level/budget selection and Previous/Next candidate changes that directly update the automated portion of the draft. Smart deployment does not require a separate acceptance action.
- A distinct explicit Finalize / Continue action after the player has a complete valid deployment.
- Desktop implementation and manual review as the first client slice, followed by web and then TUI.

### Out of scope

- Changes to the game roster, home zones, setup validity rules, or move/combat rules.
- Server-side randomization or intelligence, opponent-visible draft state, or network protocol changes.
- Changes to smart policy strength, tier calibration, or claims that one policy is a canonical/best deployment.
- Saved formation behavior beyond keeping it compatible with the same editable-draft and finalize lifecycle.
- Identical visual presentation or input controls across the three applications.

## Feature-specific constraints and decisions

- A player's deployment remains a local draft until explicit finalization. In network mode, no `Deploy` command is sent before that action.
- While the deployment remains an unfinalized draft, the player can move any placed piece—whether placed manually, randomly, or by Smart—to another legal empty home square. The move makes the placement player-controlled and protects it from later automation rerolls.
- Automation fills unplaced roster pieces and may replace any previous automation-generated placements. It must preserve every manually placed or manually adjusted piece. Repeated Random or Smart actions reroll only the automation-generated portion and fill any newly unplaced roster pieces into available home squares.
- Removing any deployed piece requires a confirmation dialog first. On confirmation the piece returns to the unplaced roster and is eligible for manual placement or automation. Cancelling leaves the draft unchanged.
- Random and Smart controls are available while automation-eligible pieces remain: unplaced pieces and existing automation-generated pieces. The desktop screen shows the placed count and enables controls according to automation eligibility; a separate unplaced-piece count is a possible UI refinement, not a current implementation claim.
- Changing the Smart level or candidate budget automatically generates and applies a Smart deployment to the automated portion of the draft. Previous and Next also generate and apply the selected deterministic candidate; they do not finalize or advance the match.
- Previous and Next are enabled only when another candidate exists in that direction. No separate Accept action is shown after a Smart deployment; Finalize / Confirm and Discard deployment remain the draft-level actions for manual, Random, and Smart placements alike.
- Finalization is enabled only for a complete deployment that passes existing validation.
- Discard deployment and Finalize/Confirm have visible enabled/disabled states appropriate to the current draft. Finalize/Confirm stays disabled until the draft is complete and valid. Discard returns the current draft to its initial empty state after confirmation.
- Apply the same local smart-deployment option in hot-seat, network, and practice modes. In network play, only the final deployment is sent to the server; the generation policy and candidate remain on the player's device.
- Keep the two players' setup private during local hot-seat handoff. Network clients and the server must not receive the other player's unfinalized draft.
- Preserve the existing practice-match boundary: finalizing the human deployment may then create the intelligence deployment and start the local practice match.

## Proposed design

Treat deployment as an editable draft with an unplaced roster and placed pieces that retain provenance. A piece is **manual/protected** if the player placed it manually or manually repositioned it. A piece is **automated** if Random or a generated Smart deployment placed it and the player has not subsequently repositioned it. Until finalization, the player may move any placed piece to another legal empty home square, regardless of its provenance. Moving it makes the placement manual/protected. Removing any piece first requires confirmation, then returns it to the unplaced roster.

Random and Smart may place unplaced pieces and reroll existing automated pieces. They never move or replace manual/protected pieces. Random applies directly to the draft. Smart level and budget changes trigger candidate generation and immediately apply that candidate; Previous/Next likewise replace the automated portion with the selected candidate. Neither automation flow finalizes the deployment. Finalize / Confirm and Discard deployment are the only draft-level completion actions, whether the draft currently contains manual, Random, or Smart placements. If a player removes a piece, they can place it manually or let either automation method place it.

The UI presents deployment completion separately from deployment finalization. Reaching 21 pieces changes the draft to complete and enables Finalize / Continue, but does not submit, start, or advance. The player may still move or confirm removal of any piece in the complete draft. Removing a piece makes it incomplete, and Random or Smart can fill that piece while rerolling any still-automated placements. Switching between Random and Smart remains available while automation can still place or reroll pieces. Finalization remains separate from either automation action.

Each client must preserve this state transition model while using its native UI. Evaluate whether `gotg-client` should own reusable UI-neutral draft operations. Add a shared draft type only if it reduces duplicated correctness-sensitive behavior without forcing frontend presentation into the shared crate.

| Crate or component | Proposed change |
| --- | --- |
| `gotg-client` | Own UI-neutral draft operations for manual/automated provenance, protected repositioning, automated rerolls, removal, completion validation, and finalization. Clients provide any confirmation dialogs before invoking removal. |
| `gotg-desktop` | First implementation: use provenance-aware drafts in hot-seat, network, and practice; keep all pieces editable, preserve manual edits across automation, confirm removals, apply Smart deployments when level/budget changes, and apply Previous/Next candidates directly to the draft. Keep Random and Smart interchangeable while automation remains applicable; Finalize / Confirm and Discard deployment operate on the whole draft. Manually review this client before starting the web slice. |
| `gotg-web` | Update `WebGame` and browser controls so every mode supports provenance-aware editing, interchangeable Random/Smart rerolls that preserve manual edits, confirmed removal, and separate draft finalization/discard. Smart candidate changes apply directly to the draft without an Accept button. |
| `gotg-tui` | Update deployment state and controls in all modes for provenance-aware editing, interchangeable Random/Smart rerolls, confirmed removal, directly applied Smart candidate navigation, and explicit finalization/discard. |
| `gotg-core`, `gotg-protocol`, `gotg-server` | No planned rule or protocol changes. The existing validated deployment command remains the network finalization boundary. |

## Implementation phases

### Phase 1: Desktop draft workflow and manual review — Implemented and manually verified

- **Changes:** Implemented the draft lifecycle in `gotg-desktop` for local hot-seat, network, and practice. Setup supports click-to-place, click-to-select-and-move, and drag-and-drop to another legal empty home square. The shared draft tracks manual/protected versus automated placements; moving a piece protects it from rerolls. Random and Smart can reroll automation-generated placements and fill unplaced pieces. Piece removal and whole-draft discard require confirmation. Smart level/budget changes and Previous/Next apply generated deployments directly to the editable draft. There is no Smart Accept action; finalization and whole-draft discard are separate.
- **Dependencies:** Existing deployment validation and `gotg-intelligence` candidate API.
- **Acceptance criteria:** In all three modes, while the draft is unfinalized, the player can manually place an unplaced piece and move any placed piece—manual, Random, or Smart—to another legal empty home square by click-select/click-destination or drag-and-drop. Manually placed or moved pieces survive Random and Smart rerolls. Automation may place unplaced pieces and replace prior automated placements only. Removing either kind of piece requires confirmation; cancel preserves the draft and confirm returns the piece to the unplaced roster. Smart level/budget changes and Previous/Next immediately apply a candidate to the automated portion; no Accept button is shown. Random remains available after Smart and Smart after Random whenever automation can still place or reroll pieces. A complete draft remains editable. Finalize is disabled until the deployment is complete and valid, and Discard is enabled when there is a draft to clear; both actions behave the same regardless of whether pieces were placed manually, randomly, or by Smart. Finalizing causes private hot-seat progression, network submission, or practice start as appropriate.
- **Verification:** `cargo fmt --all -- --check`, `cargo test -p gotg-client` (17 tests), `cargo test -p gotg-desktop` (3 tests), and `cargo clippy -p gotg-client -p gotg-desktop --all-targets -- -D warnings` passed after the direct-Smart-application change. The client test covers switching Random to Smart and back while preserving moved manual placements; desktop tests cover legal drag destinations. Workspace Clippy and tests passed before the latest focused UI change. **Manual desktop review: passed, as reported by the user.**

### Phase 2: Web draft workflow — Implemented and manually verified

- **Changes:** Bring `WebGame` and browser UI to the same draft semantics in local hot-seat, network, and practice. Expose interchangeable Random/Smart completion in each mode, preserve the draft through automation and edits, apply Smart candidate changes directly to the draft, and use a separate Continue action to finalize.
- **Dependencies:** Phase 1 desktop behavior and review results; existing Wasm and browser controller contracts.
- **Acceptance criteria:** The browser passes the same provenance, interchangeable Random/Smart reroll, move, confirmed-removal, and finalization scenarios as Phase 1. Smart candidate generation updates the editable draft directly and never submits or starts a match; there is no separate Smart Accept action. Network output contains no draft changes before Continue and only the finalized deployment after Continue. Existing saved formations still load into, remain editable within, and save from a valid complete draft.
- **Verification:** `cargo fmt --all -- --check`, `cargo test -p gotg-web` (17 tests), `cargo clippy -p gotg-web --all-targets -- -D warnings`, `node --test web/*.test.mjs` (8 tests), and the WebAssembly build completed successfully. Controller tests cover all three modes, direct Smart/Random switching, editable Smart placements, and network output only after finalization; UI tests cover placement, movement, drag/drop, confirmations, and settings/navigation. Headless Chrome review at 1440×1000 and 390×844 verified hot-seat setup, manual placement, real pointer drag, Random/Smart in both orders, Smart level and budget changes, Previous/Next, confirmed removal, whole-draft discard, and Finalize disabled/enabled states. Deployment screenshots at both viewport sizes were visually inspected. The network boundary is verified by controller tests: no output before finalization and one versioned 21-piece deployment after Continue. **Manual review: passed, as reported by the user. Phase 2 implementation and review passed.**

### Phase 3: TUI draft workflow — Implemented and verified

- **Changes:** Bring Ratatui/Crossterm deployment controls to the same lifecycle in local hot-seat, network, and practice. Add clear actions for placing, moving/removing pieces, interchangeable Random/Smart completion, direct Smart candidate changes, and explicit finalization/discard.
- **Dependencies:** Phase 1 desktop manual review and Phase 2 web behavior; existing TUI controls and intelligence APIs.
- **Acceptance criteria:** TUI users can perform the same provenance, interchangeable Random/Smart reroll, move, confirmed-removal, and finalization transitions as in Phases 1 and 2. Filling all 21 pieces does not automatically advance. Smart candidate changes update the editable draft directly; Finalize is available only for a valid full deployment and produces the proper mode-specific transition.
- **Verification:** `cargo fmt --all -- --check`, `cargo test -p gotg-tui` (20 tests), `cargo clippy -p gotg-tui --all-targets -- -D warnings`, and the full workspace format, Clippy, and test suite passed. TUI tests cover incomplete and complete finalization, hot-seat handoff, practice setup for both sides, Random/Smart switching, protected manual adjustments, confirmed removal and discard, and the nonterminal completion state. PTY smoke checks at 80×24 and 120×40 verified readable deployment controls, Random and Smart draft editing, explicit finalization, practice startup, and hot-seat privacy. A local server smoke check confirmed no deployment was submitted after Random completion; pressing `f` submitted the valid 21-piece deployment and received `waiting_for_opponent`. **Manual review: passed, as reported by the user. Phase 3 implementation and review passed.**

## Compatibility and rollout

No game rule, wire shape, protocol version, or server behavior change is planned. Network clients continue to send the existing deployment command, but send it only after explicit player finalization. The three clients may release independently; each release should describe which deployment workflow is available in that client. A client without this workflow continues to use its current deployment behavior.

## Privacy and security review

Unfinalized deployment drafts remain local to the active player. Local hot-seat UI must cover the board during handoff. Network mode sends only the finalized deployment through the existing protocol command; inspect outgoing messages to confirm random seeds, smart candidate metadata, and intermediate draft edits are absent. Intelligence receives only the active player's existing placed deployment data and does not gain access to opponent ranks or drafts.

## Risks and open decisions

- `gotg-client::DeploymentDraft` is now the shared state and rules boundary used by desktop. Web and TUI should reuse it where their state ownership permits, while keeping dialogs and input behavior in their client UI.
- The interface needs a discoverable way to move any placed piece and confirm its removal, especially in terminal UI.
- Automation provenance must remain correct after repeated Random/Smart switching, manual movement, removal, cancellation, and direct Smart candidate changes.
- Desktop is the first manual-review gate and has passed. Web and TUI reviews may identify client-specific follow-up work.
- Network finalization sends a command and then waits; avoid wording that suggests the opponent has already finalized unless the server confirms it.

## Completion checks

- Verify each mode's draft and finalization transitions in all three clients.
- Confirm random and smart completion preserve manually placed/adjusted pieces, while rerolling only automated placements and filling unplaced roster entries.
- Confirm removing any manually placed or automated piece requires confirmation and cancellation leaves the draft unchanged.
- Confirm no client auto-finalizes on reaching 21 pieces or applying a Smart candidate.
- Inspect network messages to verify only final deployment is sent.
- Desktop, web, and TUI manual reviews are complete at their relevant viewport and terminal sizes.
- Run repository formatting, workspace Clippy, and workspace tests as required by [`AGENTS.md`](../AGENTS.md).

## Status updates

Phase 1 implementation is committed, focused client/desktop checks pass, and the user has reported the desktop manual review passed. Phase 2 implementation is committed in `gotg-web`; automated checks and network finalization boundary tests passed, and the user has reported the manual review passed. Phase 3 is implemented in `gotg-tui`, verified with the focused and workspace checks plus narrow, wide, hot-seat, practice, and local-server smoke reviews, and manually reviewed as passed by the user. The shared crate boundaries did not change; the TUI now uses the existing `gotg-client::DeploymentDraft` API.
