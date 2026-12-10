# AGENTS.md — Game of the Generals (Salpakan) in Rust

## 1. Project Overview
Implement a deterministic, zero-trust multiplayer-ready engine and playable interface for the Filipino strategy board game **Game of the Generals** (*Salpakan*).
- **Core Goal:** Separate pure game rules (`gotg-core`) from networking/arbiter state (`gotg-server`) and client rendering (`gotg-tui` or `gotg-web`), guaranteeing zero information leakage (fog-of-war) to clients.
- **Language & Edition:** Rust 2021+ (stable).

---

## 2. Repository Architecture
Organize the workspace into strict, single-responsibility crates:

```text
gotg/
├── Cargo.toml                  # Workspace manifest
├── AGENTS.md                   # This engineering harness
└── crates/
    ├── gotg-core/              # Pure domain types, board math, challenge arbiter, state machine (no I/O)
    ├── gotg-protocol/          # Serde JSON/MessagePack wire types (ClientCommand, PlayerView, ServerEvent)
    ├── gotg-server/            # Authoritative room manager, WebSocket/Axum transport, fog-of-war filtering
    └── gotg-tui/               # Local hot-seat & network TUI client (ratatui + crossterm)
```

---

## 3. Domain Rules & Invariants (`gotg-core`)
Every rule below MUST be enforced strictly in `gotg-core` and covered by unit tests:

### 3.1 Board & Coordinates
- **Dimensions:** `8 rows × 9 columns` (`0..8` rows, `0..9` cols).
- **Coordinate convention:** Internal rows are zero-based from White's home edge: row `0` is White's home back rank and row `7` is Black's home back rank. Files are zero-based left-to-right from White's perspective. Keep this convention consistent in rules, UI, serialization, and tests.
- **Home Zones:**
  - `Player::White` (Bottom): Rows `0..=2` (27 squares total; 21 occupied, 6 empty).
  - `Player::Black` (Top): Rows `5..=7` (27 squares total; 21 occupied, 6 empty).
  - Neutral Buffer: Rows `3..=4` (empty at match start).
- Each player chooses their own arrangement in their 3 home rows; there is no prescribed starting layout. The six vacant squares may be in any positions in that zone. Validate only zone membership, unique square occupancy, and the exact roster unless a separate variant explicitly adds setup constraints.

### 3.2 Piece Roster (21 Pieces Per Side)
Each player MUST deploy an exact multiset of 21 pieces during setup:
1. `General5Star` (1)
2. `General4Star` (1)
3. `General3Star` (1)
4. `General2Star` (1)
5. `General1Star` (1)
6. `Colonel` (1)
7. `LtColonel` (1)
8. `Major` (1)
9. `Captain` (1)
10. `FirstLieutenant` (1)
11. `SecondLieutenant` (1)
12. `Sergeant` (1)
13. `Private` (6)
14. `Spy` (2)
15. `Flag` (1)

### 3.3 Challenge / Combat Resolution Matrix
When a piece moves onto an orthogonally adjacent square occupied by an enemy piece, this is a challenge and resolves immediately. In an arbiter-mediated match, the arbiter privately inspects both ranks and removes the loser without showing either player the ranks; players learn only the result and any piece removals. The engine may retain full ranks internally, but public events and player views must not reveal them:
- **Officer Hierarchy:** `General5Star > General4Star > General3Star > General2Star > General1Star > Colonel > LtColonel > Major > Captain > FirstLieutenant > SecondLieutenant > Sergeant > Private`. Higher rank eliminates lower rank.
- **Equal Ranks:** Any piece challenging an identical rank results in `BothEliminated` (**exception:** `Flag` vs `Flag` — the attacking Flag wins).
- **Spies:**
  - `Spy` defeats all officers (`General5Star` down to `Sergeant`) and `Flag`.
  - `Private` defeats `Spy` (both attacking and defending).
  - `Spy` vs `Spy` -> `BothEliminated`.
- **Flag:**
  - A Flag loses to any opposing piece that challenges it, including an opposing Flag. A Flag that initiates a challenge against the opposing Flag wins that challenge and the game.
- Model the challenge result independently from the game-ending result where useful: capturing the enemy Flag ends the game for the attacker; losing one's own Flag ends it for that player. Do not expose the captured piece's identity in client-facing challenge events.

### 3.4 Movement & Turn Lifecycle
- **State Machine:** `Setup -> InProgress(TurnState) -> Finished(GameOverReason)`.
- There are two players; they choose who takes the first turn, then alternate. A turn moves at most one piece. A player may offer a draw at any time; the game ends as a draw only if the opponent accepts. Represent draw offer/acceptance explicitly if supported by the engine/protocol; an offer alone does not end the game.
- **Movement:** Exactly 1 square orthogonally (`Up`, `Down`, `Left`, `Right`). Diagonal moves and staying in place are illegal. Friendly pieces block movement.
- **Flag Back-Rank Victory Rule:**
  - If a player's `Flag` reaches the opponent's back rank (`Row 7` for White, `Row 0` for Black) by challenging an enemy piece, its owner wins immediately if the Flag survives the challenge.
  - If it reaches an empty square on that rank and there is no opposing piece orthogonally adjacent that can challenge it, its owner wins immediately.
  - If at least one opposing piece is orthogonally adjacent, mark the Flag as awaiting challenge. The opponent gets one turn to challenge it; if the opponent does not successfully eliminate it by the end of that turn, its owner wins (`FlagReachedEnd`). An adjacent piece may move away; adjacency creates the final-turn opportunity but does not force a challenge.
  - The victory check must account for the position after the move and challenge resolution, including whether the Flag was eliminated. Do not reveal that a piece is the Flag through ordinary move validation or hidden-information views.

### 3.5 Arbiter, visibility, and variants
- Classic play uses a neutral human arbiter/referee (also called an adjutant) to inspect both pieces during challenges. The digital server is authoritative and performs this role; hot-seat UI must mask hidden ranks while pieces are passed between players.
- The arbiter announces only the challenge outcome and removes the eliminated piece(s). A challenge result may indirectly provide information through play, but never send the hidden rank/name of the opponent's piece as event metadata.
- Keep optional rules (draw agreement, alternate rule sets, electronic-game behavior) explicit and separate from the core classic rules. Do not silently add turn limits, forced challenges, or fixed deployment layouts.

---

## 4. Security & Fog-of-War Invariant
- `gotg-core` holds the complete `BoardState` (true `Piece` variants).
- **Never serialize `BoardState` directly to clients.**
- Always transform `BoardState` via `BoardState::to_player_view(viewer: Player) -> PlayerView`, where enemy pieces are mapped to `MaskedPiece::Hidden { id: PieceId }` (preserving an opaque ID for UI animations/tracking without leaking rank).

---

## 5. Coding Standards & Constraints
- **Zero `unwrap()` / `expect()` in library code:** Use `thiserror` (`GameError` enum) in `gotg-core` and `gotg-protocol`. `anyhow` is permitted in binaries (`gotg-server`, `gotg-tui`).
- **Determinism:** Do not call `rand::thread_rng()` or `SystemTime::now()` inside `gotg-core`. Pass seeds or timestamps explicitly if needed.
- **Formatting & Lints:** All commits must pass `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`.

---

## 6. Verification & Agent Workflow
Before declaring any milestone complete, run the following command suite and ensure 0 errors and 0 warnings:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Implementation Order (Milestones)
1. **Milestone 1 (`gotg-core`):** Implement types, setup validation with arbitrary valid home-zone layouts, first-player selection, orthogonal movement, full combat matrix, agreed-draw handling, and Flag back-rank victory logic (including immediate victory when no enemy can challenge). Write exhaustive unit tests for every combat pair and edge case.
2. **Milestone 2 (`gotg-protocol`):** Define versioned JSON messages and `to_player_view` redaction tests proving enemy ranks cannot be inferred from serialized payloads.
3. **Milestone 3 (`gotg-tui`):** Build a playable local 2-player hot-seat TUI with pass-the-screen masking between turns so rules can be playtested immediately.
4. **Milestone 4 (`gotg-server`):** Add `axum` WebSocket multiplayer rooms, matchmaking codes, and reconnection tokens.

## 7. Approved Follow-up UI Milestones
These milestones are approved for implementation after Milestone 4.

5. **UI-neutral client layer:** Extract client-side interaction state from terminal rendering so multiple frontends can use the same setup, move, challenge-result, turn, and draw flows. Consume `PlayerView` and protocol messages; do not give clients direct access to `BoardState` or duplicate game rules in a UI crate.
6. **Full terminal UI (`gotg-tui`):** Build the hot-seat and, where practical, network terminal interface with Ratatui and Crossterm. Support private deployments, first-player choice, board navigation, moves, draw offers, challenge outcomes, and pass-the-device masking. Keep rank visibility scoped to the active local player.
7. **Desktop or browser frontend:** Choose the target before implementation. Use `egui` for a native desktop application, or a browser frontend built with WebAssembly and `wasm-bindgen`. Both options must use the shared client/protocol layer and preserve the same fog-of-war rules. Keep framework-specific code outside `gotg-core` and `gotg-protocol`.
