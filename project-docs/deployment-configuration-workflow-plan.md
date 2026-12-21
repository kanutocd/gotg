# Deployment Configuration Workflow Plan

> **IN PROGRESS — PHASE 1 DESKTOP IMPLEMENTED; MANUAL REVIEW PENDING — TARGET: TBD**
>
> This plan describes proposed behavior, not implemented behavior or a release commitment.

## Goal

Give players in `gotg-desktop`, `gotg-web`, and `gotg-tui` one consistent deployment lifecycle for local hot-seat, network, and practice against intelligence. Players can combine manual placement with random or smart completion, continue editing the resulting draft, and explicitly finalize only when they are satisfied.

## Current codebase baseline

- `gotg-client` provides roster-aware manual placement and random completion helpers, plus the new UI-neutral `DeploymentDraft` operations for place/move/remove, remaining-piece fill, candidate application, and validated finalization.
- `gotg-web` has an explicit Continue action after a complete deployment and permits moving deployed pieces. Random completion fills the remaining pieces. Smart deployment is exposed in practice mode; accepting its candidate submits the deployment immediately.
- `gotg-desktop` advances hot-seat/network setup when manual placement reaches the complete roster and random completion also advances immediately. In practice, a complete manual layout has a separate Use manual deployment action. Accepting a smart candidate advances immediately.
- `gotg-tui` advances when manual placement or random completion reaches the full roster. Smart deployment is available in practice, and accepting its candidate starts the practice match immediately.
- Deployment validity is checked through the existing client/core path. Network deployment is sent in the existing versioned `Deploy` command; the server remains authoritative.
- See [the architecture](architecture.md) for crate boundaries, client ownership, and privacy invariants.

## Scope

### In scope

- The same deployment draft semantics in local hot-seat, network, and practice against intelligence for all three reference clients.
- Manual placement of unplaced pieces, repositioning of deployed pieces, and returning a deployed piece to the unplaced roster before finalization.
- Random or smart completion of unplaced pieces while preserving all pieces already in the draft.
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
- Manual placement and repositioning remain available after random or smart completion. A player can return a deployed piece to the unplaced roster, then manually place it or generate the remaining deployment again.
- Random and smart completion operate only on unplaced roster pieces and available home squares. They preserve every piece already in the draft.
- Smart preview and reroll do not mutate the draft. Accepting a candidate updates the draft and returns to editing; it does not finalize or advance the match.
- Finalization is enabled only for a complete deployment that passes existing validation.
- Apply the same local smart-deployment option in hot-seat, network, and practice modes. In network play, only the final deployment is sent to the server; the generation policy and candidate remain on the player's device.
- Keep the two players' setup private during local hot-seat handoff. Network clients and the server must not receive the other player's unfinalized draft.
- Preserve the existing practice-match boundary: finalizing the human deployment may then create the intelligence deployment and start the local practice match.

## Proposed design

Treat deployment as an editable draft with a roster of unplaced pieces and placed pieces. The player can place an unplaced piece into an empty square in their home zone, move a placed piece to an empty home square, or remove a placed piece back to the unplaced roster. Random completion fills the unplaced roster into available home squares. Smart completion builds a candidate from the current placed pieces and fills the remaining roster, so prior manual choices stay fixed.

The UI presents deployment completion separately from deployment finalization. Reaching 21 pieces changes the draft to complete and enables Finalize / Continue, but does not submit, start, or advance. The player may still edit the complete draft. If the player removes a piece, the draft becomes incomplete and random/smart completion can be used again. Smart acceptance applies the candidate to the editable draft; the finalization action remains separate.

Each client must preserve this state transition model while using its native UI. Evaluate whether `gotg-client` should own reusable UI-neutral draft operations. Add a shared draft type only if it reduces duplicated correctness-sensitive behavior without forcing frontend presentation into the shared crate.

| Crate or component | Proposed change |
| --- | --- |
| `gotg-client` | If justified by the desktop slice, add UI-neutral draft operations for placement, movement, removal, completion validation, and fill-remaining behavior. Otherwise retain client-local draft state and share tested semantics. |
| `gotg-desktop` | First implementation: keep setup editable in hot-seat, network, and practice modes; separate random/smart fill and smart acceptance from explicit finalization. Manually review this client before starting the web slice. |
| `gotg-web` | Update `WebGame` and browser controls so every mode supports the draft lifecycle and smart deployment; acceptance returns to editing and Continue finalizes. |
| `gotg-tui` | Update deployment key controls and screen state so all modes support manual edits, remaining-piece completion, smart candidate review, and explicit finalization. |
| `gotg-core`, `gotg-protocol`, `gotg-server` | No planned rule or protocol changes. The existing validated deployment command remains the network finalization boundary. |

## Implementation phases

### Phase 1: Desktop draft workflow and manual review — Implementation complete; review pending

- **Changes:** Implement the complete draft lifecycle in `gotg-desktop` for local hot-seat, network, and practice. Keep manual edit controls available after either random or smart completion. Separate smart candidate acceptance from Finalize / Continue. Add or reuse UI-neutral draft behavior only where the desktop implementation demonstrates a concrete shared need.
- **Dependencies:** Existing deployment validation and `gotg-intelligence` candidate API.
- **Acceptance criteria:** In all three modes, manual placement, repositioning, and removal remain available before finalization. Random/smart completion fills only unplaced pieces. Smart preview/reroll/discard leave the draft unchanged; accepting a candidate changes the draft only. A complete draft can still be edited. Finalize is disabled until the deployment is complete and valid. Finalizing causes the expected mode-specific result: private hot-seat progression, network submission, or practice start.
- **Verification:** `cargo test -p gotg-client` (16 tests), `cargo test -p gotg-desktop` (2 tests), and `cargo clippy -p gotg-client -p gotg-desktop --all-targets -- -D warnings` passed. Tests cover draft edits and validation, preserving placements during random/smart completion, mode-specific finalization routing, and preventing an unfinalized complete network draft from being resent after reconnect. Manual desktop UI review is pending because the available computer-use environment reported no running apps and no available browser host. Before Phase 2, manually review partial manual placement, random completion followed by edits, smart preview/reroll/discard/accept followed by edits, invalid/incomplete finalize prevention, and finalization outcomes in hot-seat, network (with server), and practice. Record review results.

### Phase 2: Web draft workflow

- **Changes:** Bring `WebGame` and browser UI to the same draft semantics in local hot-seat, network, and practice. Expose random/smart completion in each mode, preserve the draft through preview and edits, and use a separate Continue action to finalize.
- **Dependencies:** Phase 1 desktop behavior and review results; existing Wasm and browser controller contracts.
- **Acceptance criteria:** The browser passes the same lifecycle scenarios as Phase 1. Candidate acceptance does not submit or start a match. Network output contains no draft changes before Continue and only the finalized deployment after Continue. Existing saved formations still load into, remain editable within, and save from a valid complete draft.
- **Verification:** Add controller tests for each mode and JS/UI interaction tests for placement, move/removal, random and smart completion, preview and acceptance, and finalization. Build the Wasm package and run the existing JS checks. Manually review desktop and narrow browser viewports for each relevant deployment control and verify the network payload boundary.

### Phase 3: TUI draft workflow

- **Changes:** Bring Ratatui/Crossterm deployment controls to the same lifecycle in local hot-seat, network, and practice. Add clear actions for placing, moving/removing pieces, random/smart completion, candidate review, and explicit finalization.
- **Dependencies:** Phase 1 desktop manual review and Phase 2 web behavior; existing TUI controls and intelligence APIs.
- **Acceptance criteria:** TUI users can perform the same state transitions as in Phases 1 and 2. Filling all 21 pieces does not automatically advance. Smart acceptance returns to the editable draft. Finalize is available only for a valid full deployment and produces the proper mode-specific transition.
- **Verification:** Add TUI state/input tests for each lifecycle and mode. Run formatting, TUI tests, and Clippy. Run PTY smoke checks at narrow and wide terminal sizes for draft editing, preview/acceptance, and finalization; verify hot-seat privacy and the network submission boundary.

## Compatibility and rollout

No game rule, wire shape, protocol version, or server behavior change is planned. Network clients continue to send the existing deployment command, but send it only after explicit player finalization. The three clients may release independently; each release should describe which deployment workflow is available in that client. A client without this workflow continues to use its current deployment behavior.

## Privacy and security review

Unfinalized deployment drafts remain local to the active player. Local hot-seat UI must cover the board during handoff. Network mode sends only the finalized deployment through the existing protocol command; inspect outgoing messages to confirm previews, random seeds, smart candidate metadata, and intermediate draft edits are absent. Intelligence receives only the active player's existing placed deployment data and does not gain access to opponent ranks or drafts.

## Risks and open decisions

- A shared draft abstraction in `gotg-client` could reduce divergence, but should be justified by Phase 1 rather than introduced only for API symmetry.
- The interface needs a discoverable way to move and return a piece to the unplaced roster after the draft is complete, especially in terminal UI.
- Smart candidates preserve all currently placed pieces. Players who want another candidate for an accepted generated piece must first remove that piece or otherwise make it unplaced; confirm that this is the desired scope for the first version.
- Desktop is the first manual-review gate. Review findings may change the plan before web and TUI work begins.
- Network finalization sends a command and then waits; avoid wording that suggests the opponent has already finalized unless the server confirms it.

## Completion checks

- Verify each mode's draft and finalization transitions in all three clients.
- Confirm random and smart completion preserve existing draft pieces and fill only missing roster entries.
- Confirm no client auto-finalizes on reaching 21 pieces or accepting a smart candidate.
- Inspect network messages to verify only final deployment is sent.
- Complete the desktop manual review before Phase 2; then review web and TUI interactions at relevant viewport/terminal sizes.
- Run repository formatting, workspace Clippy, and workspace tests as required by [`AGENTS.md`](../AGENTS.md).

## Status updates

Phase 1 desktop implementation is committed; its manual UI review remains pending. Do not begin Phase 2 until that review is recorded. Update the architecture only if delivered work changes a durable system boundary or decision.
