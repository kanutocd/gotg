# Deployment Configuration Workflow Plan

> **IN PROGRESS — PHASE 1 IMPLEMENTED; MANUAL REVIEW PENDING — TARGET: TBD**
>
> This plan describes proposed behavior, not implemented behavior or a release commitment.

## Goal

Give players in `gotg-desktop`, `gotg-web`, and `gotg-tui` one consistent deployment lifecycle for local hot-seat, network, and practice against intelligence. Players can combine manual placement with random or smart completion, continue editing the resulting draft, and explicitly finalize only when they are satisfied.

## Current codebase baseline

- `gotg-client` provides roster-aware manual placement and random completion helpers, plus UI-neutral provenance-aware `DeploymentDraft` operations for place/move/remove, automated reroll, candidate application, and validated finalization. Manually placed and manually moved pieces are protected while automation-generated placements can be replaced. The draft also tracks repeated roster pieces correctly when determining the next unplaced piece.
- `gotg-web` has an explicit Continue action after a complete deployment and permits moving deployed pieces. Random completion fills the remaining pieces. Smart deployment is exposed in practice mode; accepting its candidate submits the deployment immediately.
- `gotg-desktop` keeps deployment drafts editable and has an explicit finalize action in hot-seat, network, and practice. During setup, players can place a piece by clicking an empty square and move any placed piece either by selecting it and clicking an empty square or by dragging it there. It also supports confirmed removal, random reroll, and smart candidate review/acceptance. Smart level/budget changes request a fresh candidate; Previous is disabled at the first candidate, and Next advances to another deterministic candidate. Discard deployment also asks for confirmation.
- `gotg-tui` advances when manual placement or random completion reaches the full roster. Smart deployment is available in practice, and accepting its candidate starts the practice match immediately.
- Deployment validity is checked through the existing client/core path. Network deployment is sent in the existing versioned `Deploy` command; the server remains authoritative.
- See [the architecture](architecture.md) for crate boundaries, client ownership, and privacy invariants.

## Scope

### In scope

- The same deployment draft semantics in local hot-seat, network, and practice against intelligence for all three reference clients.
- Manual placement of unplaced pieces and repositioning of any deployed piece, whether manually placed or automated, before finalization.
- Random or smart completion of unplaced pieces and rerolling of automation-generated placements while preserving manually placed and manually adjusted pieces.
- Confirmation before removing any placed piece, whether it was manually placed or automated.
- Smart candidate preview, reroll, discard, and acceptance as draft-editing actions.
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
- Random and Smart controls are available while automation-eligible pieces remain: unplaced pieces and existing automation-generated pieces. The UI should communicate how many unplaced pieces remain separately from whether automation can reroll generated placements.
- Changing the Smart level or candidate budget automatically requests a fresh Smart candidate. Candidate generation and Previous/Next navigation do not mutate the draft. An explicit Accept action applies the displayed candidate to the automated portion and returns to editing; it does not finalize or advance the match.
- Previous and Next are enabled only when another candidate exists in that direction. The UI must expose an explicit way to accept the current Smart candidate; candidate navigation alone never applies it.
- Finalization is enabled only for a complete deployment that passes existing validation.
- Discard deployment and Finalize/Confirm have visible enabled/disabled states appropriate to the current draft. Finalize/Confirm stays disabled until the draft is complete and valid. Discard returns the current draft to its initial empty state; confirmation behavior for this whole-draft action is an open UI decision.
- Apply the same local smart-deployment option in hot-seat, network, and practice modes. In network play, only the final deployment is sent to the server; the generation policy and candidate remain on the player's device.
- Keep the two players' setup private during local hot-seat handoff. Network clients and the server must not receive the other player's unfinalized draft.
- Preserve the existing practice-match boundary: finalizing the human deployment may then create the intelligence deployment and start the local practice match.

## Proposed design

Treat deployment as an editable draft with an unplaced roster and placed pieces that retain provenance. A piece is **manual/protected** if the player placed it manually or manually repositioned it. A piece is **automated** if Random or an accepted Smart candidate placed it and the player has not subsequently repositioned it. Until finalization, the player may move any placed piece to another legal empty home square, regardless of its provenance. Moving it makes the placement manual/protected. Removing any piece first requires confirmation, then returns it to the unplaced roster.

Random and Smart may place unplaced pieces and reroll existing automated pieces. They never move or replace manual/protected pieces. Smart level and budget selections trigger candidate generation. A Smart preview is non-mutating and previews changes to the automated and unplaced portion only. Previous/Next navigate available candidates; an explicit Accept applies the selected candidate. Rerolling keeps the protected portion fixed. Accepting a candidate replaces the automated portion and completes the unplaced roster in the draft; it does not finalize. Random completion applies the equivalent changes directly to the draft. If a player removes a piece, they can place it manually or let automation place it.

The UI presents deployment completion separately from deployment finalization. Reaching 21 pieces changes the draft to complete and enables Finalize / Continue, but does not submit, start, or advance. The player may still move or confirm removal of any piece in the complete draft. Removing a piece makes it incomplete, and Random or Smart can fill that piece while rerolling any still-automated placements. Smart acceptance applies the candidate to the editable draft; the finalization action remains separate.

Each client must preserve this state transition model while using its native UI. Evaluate whether `gotg-client` should own reusable UI-neutral draft operations. Add a shared draft type only if it reduces duplicated correctness-sensitive behavior without forcing frontend presentation into the shared crate.

| Crate or component | Proposed change |
| --- | --- |
| `gotg-client` | Extend `DeploymentDraft` with manual/automated provenance, protected repositioning, automated rerolls, confirmed-removal support, completion validation, and finalization. |
| `gotg-desktop` | First implementation: use provenance-aware drafts in hot-seat, network, and practice; keep all pieces editable, preserve manual edits across automation, confirm removals, generate Smart candidates when level/budget changes, expose candidate navigation and acceptance, and separate automation acceptance from explicit finalization. Manually review this client before starting the web slice. |
| `gotg-web` | Update `WebGame` and browser controls so every mode supports provenance-aware editing, automation rerolls that preserve manual edits, confirmed removal, and separate finalization. |
| `gotg-tui` | Update deployment state and controls in all modes for provenance-aware editing, automation rerolls, confirmed removal, candidate review, and explicit finalization. |
| `gotg-core`, `gotg-protocol`, `gotg-server` | No planned rule or protocol changes. The existing validated deployment command remains the network finalization boundary. |

## Implementation phases

### Phase 1: Desktop draft workflow and manual review — Implementation complete; review pending

- **Changes:** Implemented the draft lifecycle in `gotg-desktop` for local hot-seat, network, and practice. Setup supports click-to-place, click-to-select-and-move, and drag-and-drop to another legal empty home square. The shared draft tracks manual/protected versus automated placements; moving a piece protects it from rerolls. Random and Smart can reroll automation-generated placements and fill unplaced pieces. Piece removal and whole-draft discard require confirmation. Smart level/budget changes refresh the candidate preview, candidate navigation is available, and acceptance remains separate from finalization.
- **Dependencies:** Existing deployment validation and `gotg-intelligence` candidate API.
- **Acceptance criteria:** In all three modes, while the draft is unfinalized, the player can manually place an unplaced piece and move any placed piece—manual, Random, or Smart—to another legal empty home square by click-select/click-destination or drag-and-drop. Manually placed or moved pieces survive Random and Smart rerolls. Automation may place unplaced pieces and replace prior automated placements only. Removing either kind of piece requires confirmation; cancel preserves the draft and confirm returns the piece to the unplaced roster. Smart level/budget changes refresh the preview; Previous/Next availability follows candidate bounds; only Accept applies the selected candidate, changing its automated portion only. Random and Smart availability reflects whether unplaced or rerollable automated pieces remain. A complete draft remains editable. Finalize is disabled until the deployment is complete and valid; Discard reflects whether there is a draft to clear. Finalizing causes private hot-seat progression, network submission, or practice start as appropriate.
- **Verification:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` passed before the deployment drag-and-drop change. After that change, `cargo test -p gotg-desktop` (3 tests) and `cargo clippy -p gotg-desktop --all-targets -- -D warnings` passed. Client tests cover repeated roster pieces, automated rerolls, moving an automated piece and protecting its new square, candidate application, removal, and finalization validation; desktop tests cover home-zone and occupancy checks for drag destinations. Manual desktop UI review is pending. Review both click-select/click-destination and drag-and-drop for manual, Random, and Smart pieces while the draft is unfinalized; then verify repeated rerolls preserve player-moved placements, plus removal confirmation, whole-draft discard, incomplete-finalize prevention, and finalization outcomes in hot-seat, network (with server), and practice. Record results before Phase 2.

### Phase 2: Web draft workflow

- **Changes:** Bring `WebGame` and browser UI to the same draft semantics in local hot-seat, network, and practice. Expose random/smart completion in each mode, preserve the draft through preview and edits, and use a separate Continue action to finalize.
- **Dependencies:** Phase 1 desktop behavior and review results; existing Wasm and browser controller contracts.
- **Acceptance criteria:** The browser passes the same provenance, reroll, move, confirmed-removal, and finalization scenarios as Phase 1. Candidate acceptance does not submit or start a match. Network output contains no draft changes before Continue and only the finalized deployment after Continue. Existing saved formations still load into, remain editable within, and save from a valid complete draft.
- **Verification:** Add controller tests for each mode and JS/UI interaction tests for placement, move/removal, random and smart completion, preview and acceptance, and finalization. Build the Wasm package and run the existing JS checks. Manually review desktop and narrow browser viewports for each relevant deployment control and verify the network payload boundary.

### Phase 3: TUI draft workflow

- **Changes:** Bring Ratatui/Crossterm deployment controls to the same lifecycle in local hot-seat, network, and practice. Add clear actions for placing, moving/removing pieces, random/smart completion, candidate review, and explicit finalization.
- **Dependencies:** Phase 1 desktop manual review and Phase 2 web behavior; existing TUI controls and intelligence APIs.
- **Acceptance criteria:** TUI users can perform the same provenance, reroll, move, confirmed-removal, and finalization transitions as in Phases 1 and 2. Filling all 21 pieces does not automatically advance. Smart acceptance returns to the editable draft. Finalize is available only for a valid full deployment and produces the proper mode-specific transition.
- **Verification:** Add TUI state/input tests for each lifecycle and mode. Run formatting, TUI tests, and Clippy. Run PTY smoke checks at narrow and wide terminal sizes for draft editing, preview/acceptance, and finalization; verify hot-seat privacy and the network submission boundary.

## Compatibility and rollout

No game rule, wire shape, protocol version, or server behavior change is planned. Network clients continue to send the existing deployment command, but send it only after explicit player finalization. The three clients may release independently; each release should describe which deployment workflow is available in that client. A client without this workflow continues to use its current deployment behavior.

## Privacy and security review

Unfinalized deployment drafts remain local to the active player. Local hot-seat UI must cover the board during handoff. Network mode sends only the finalized deployment through the existing protocol command; inspect outgoing messages to confirm previews, random seeds, smart candidate metadata, and intermediate draft edits are absent. Intelligence receives only the active player's existing placed deployment data and does not gain access to opponent ranks or drafts.

## Risks and open decisions

- A shared draft abstraction in `gotg-client` could reduce divergence, but should be justified by Phase 1 rather than introduced only for API symmetry.
- The interface needs a discoverable way to move any placed piece and confirm its removal, especially in terminal UI.
- Automation provenance must remain correct after repeated generation, manual movement, removal, cancellation, and acceptance of a smart preview.
- Desktop is the first manual-review gate. Review findings may change the plan before web and TUI work begins.
- Network finalization sends a command and then waits; avoid wording that suggests the opponent has already finalized unless the server confirms it.

## Completion checks

- Verify each mode's draft and finalization transitions in all three clients.
- Confirm random and smart completion preserve manually placed/adjusted pieces, while rerolling only automated placements and filling unplaced roster entries.
- Confirm removing any manually placed or automated piece requires confirmation and cancellation leaves the draft unchanged.
- Confirm no client auto-finalizes on reaching 21 pieces or accepting a smart candidate.
- Inspect network messages to verify only final deployment is sent.
- Complete the desktop manual review before Phase 2; then review web and TUI interactions at relevant viewport/terminal sizes.
- Run repository formatting, workspace Clippy, and workspace tests as required by [`AGENTS.md`](../AGENTS.md).

## Status updates

Phase 1 implementation is committed and the focused client/desktop checks pass. Manual UI review remains pending. Do not begin Phase 2 until the desktop review is recorded. Update the architecture only if delivered work changes a durable system boundary or decision.
