# AGENTS.md — Game of the Generals (Salpakan) in Rust

For current crate boundaries, runtime flows, and cross-cutting architectural decisions, consult [`project-docs/architecture.md`](project-docs/architecture.md). This file contains the implementation and verification guardrails that apply when changing the system.

## 1. Project Overview
Implement a deterministic, zero-trust multiplayer-ready engine and reference clients for the Filipino strategy board game **Game of the Generals** (*Salpakan*).
- **Core Goal:** Keep pure game rules in `gotg-core`, networking/arbiter state in `gotg-server`, and rendering in client applications such as `gotg-tui`, `gotg-desktop`, and `gotg-web`. Preserve the fog-of-war boundary for every current and future client.
- **Language & Edition:** Rust 2021+ (stable).

---

## 2. Repository Architecture
The workspace uses strict, single-responsibility crates. This tree reflects the current Rust crates; future client applications may add more crates without changing the core boundaries:

```text
gotg/
├── Cargo.toml                  # Workspace manifest
├── AGENTS.md
├── project-docs/architecture.md
└── crates/
    ├── gotg-core/              # Pure game rules, domain types, and player-view redaction
    ├── gotg-protocol/          # Versioned JSON messages and player-facing wire types
    ├── gotg-client/            # Shared setup, session, and client interaction behavior
    ├── gotg-server/            # Authoritative rooms and WebSocket transport
    ├── gotg-assets/            # Shared piece artwork and favicon
    ├── gotg-tui/               # Terminal reference client
    ├── gotg-desktop/           # Native desktop reference client
    └── gotg-web/               # Rust/Wasm controller and browser reference client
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
- The hot-seat `ClientSession` may own a complete `BoardState` internally so it can apply authoritative local rules. Keep that state encapsulated: rendering code reads only the active player's `PlayerView`. Network clients receive only their server-generated `PlayerView`.

---

## 5. Coding Standards & Constraints
- **Zero `unwrap()` / `expect()` in library code:** Use `thiserror` (`GameError` enum) in `gotg-core` and `gotg-protocol`. `anyhow` is permitted in binaries (`gotg-server`, `gotg-tui`).
- **Determinism:** Do not call `rand::thread_rng()` or `SystemTime::now()` inside `gotg-core`. Pass seeds or timestamps explicitly if needed.
- **Formatting & Lints:** All commits must pass `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`.

---

## 6. Verification & Agent Workflow
Before declaring any milestone complete, run the following command suite and ensure 0 errors and 0 warnings:

```bash
./scripts/check.sh
```

The script needs Node.js and the `wasm32-unknown-unknown` Rust target. CI runs
the same script.

### Cross-crate implementation guidance

- Implement game rules and authoritative state transitions in `gotg-core`; keep transport and rendering frameworks out of that crate.
- Use `gotg-protocol` for versioned client/server messages. It currently defines JSON wire types; do not assume support for other encodings unless they are implemented and documented.
- Use `gotg-client` for shared setup/session behavior where it fits. A new client may consume `gotg-core` and `gotg-protocol` directly and implement its own presentation or client state.
- Treat `gotg-tui`, `gotg-desktop`, and `gotg-web` as reference implementations, not as a fixed client set or a feature-parity requirement. New clients may be added, and each may evolve or become inactive independently.
- Preserve the privacy boundary in every client: server/network-facing views are player-specific, and hot-seat rendering sees only the current player's `PlayerView` even though the encapsulated local session owns the full board.
- Keep frontend-specific features and dependencies in the relevant application crate. Add behavior to shared crates only when it is genuinely domain-level or UI-neutral.

### Implementation plan documents

- Create feature implementation plans in `project-docs/` from [`implementation-plan-template.md`](project-docs/implementation-plan-template.md).
- Label plans with a clear status and target milestone. A proposed plan is not evidence that a feature exists or a release commitment.
- Describe the current codebase baseline separately from proposed behavior, and reference [`architecture.md`](project-docs/architecture.md) for reusable system boundaries and constraints instead of copying them into every plan.
- Keep architecture documentation focused on current, implemented system structure; do not add links from it to individual, changeable feature plans.
- After implementation, verify behavior before marking a proposal implemented. Update the architecture only when the delivered work changes durable boundaries or decisions.
