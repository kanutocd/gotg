# GotG Software Architecture

**Implementation baseline: MVP 3, Phase 3 — Local match library and replay** (project-stage label, not a release version)

MVP 3 builds on the MVP 2 engine with versioned saved formations, player-specific completed-match history delivery, and a browser-local match library with replay. MVP 2 added canonical game actions and resignation, accepted-action recording and replay, validated private archives, view-based legal-move guidance, and reproducible deployment randomization. The original implementation also includes core rules and setup validation, the versioned privacy-preserving protocol, hot-seat/network TUI, authoritative room server, shared client layer, and native desktop and browser reference clients. These milestone labels record implementation scope; they do not promise equal feature maturity across clients or imply product completeness.

This document describes the current architecture of the Game of the Generals (Salpakan) project. It follows the twelve-section arc42 structure, adapted to the size and needs of this workspace. The TUI, desktop, and browser apps integrate local human-versus-intelligence play and an agent autoplay demo; those flows use `gotg-intelligence` and local core validation. Autoplay displays both armies' ranks through a local-only frame, while each policy and all human/network views remain player-redacted.

This baseline describes implemented code. Future feature sketches and plans should be marked **Proposed** and kept distinct from statements about current behavior. Update the baseline label when the project adopts a new implementation milestone.

For engineering workflow and mandatory implementation guardrails, see [`AGENTS.md`](../AGENTS.md). The product scope is summarized in [`PRODUCT.md`](../PRODUCT.md).

## 1. Introduction and Goals

GotG is a Rust implementation of the Filipino strategy board game Game of the Generals (Salpakan). Two people can play locally using hot-seat controls or remotely through the authoritative `gotg-server`. The TUI, native desktop, and browser applications are the current reference implementations of the client APIs.

The architecture is centered on the rules engine and the contracts around it. It has four primary goals:

1. **Correct play:** one shared rules engine validates setup, movement, challenges, turns, and game results.
2. **Hidden ranks:** clients know their own ranks and the locations of all pieces, but do not receive opponent ranks.
3. **Reusable engine:** expose clear domain APIs so applications can use the rules without adopting a particular UI or transport.
4. **Replaceable applications:** keep TUI, desktop, browser, and future clients at the edges of the system; share setup/session behavior where useful without making frontend choices part of the engine.

The reference applications are examples, not a promise of feature parity or equal maintenance. Their number may grow; individual applications may evolve substantially, remain small, become idle, or be replaced while the shared contracts continue to serve integrators. The browser app is a likely product and commercial-growth surface, but that does not make its UI framework or monetization model part of the core architecture.

The main stakeholders are players, contributors maintaining the workspace, and Rust or JavaScript integrators consuming published crates and the npm package.

## 2. Architecture Constraints

- The workspace is Rust 2021 and uses separate crates for domain rules, wire types, shared client behavior, server, frontends, and artwork.
- `gotg-core` is deterministic domain code. It has no transport or user-interface responsibilities and must not use ambient randomness or wall-clock time.
- The server is authoritative for network matches. A client-side legality check is interaction guidance; it cannot authorize a move.
- Full `BoardState` contains true piece identities. It must not be serialized to a player. Network clients receive `PlayerView` generated for their side.
- Network messages use a versioned JSON envelope defined in `gotg-protocol`.
- The exact classic roster, board coordinates, combat rules, and Flag grace behavior are domain invariants. Detailed implementation requirements are maintained in `AGENTS.md` and the `gotg-core` API documentation.
- Piece illustrations have a separate CC BY-SA 4.0 attribution requirement; the `gotg-assets` crate README and `assets/pieces/ATTRIBUTION.md` describe it. Code is MIT-licensed.

## 3. Context and Scope

### People and external systems

| Actor or system | Relationship to GotG |
| --- | --- |
| White and Black players | Deploy pieces and submit moves, draw actions, and other supported game commands. |
| Reference and third-party client applications | Render the board and collect player input using the published/shared crates and versioned protocol. In hot-seat play, they must mask the board during handoff. |
| `gotg-server` | Creates and joins rooms, records accepted actions through the core, and sends side-specific views. |
| Browser host JavaScript | Initializes the Wasm package, owns browser HTTP and WebSocket I/O, and stores validated player-specific completed histories for local listing and replay. |
| crates.io | Distributes the Rust crates and binaries. |
| npmjs.com | Distributes the generated `@kanutocd/gotg-web` JS/Wasm package. |
| GitHub Actions and GitHub Pages | Check the workspace, build documentation and browser demo, publish releases, and host the documentation/demo. |

### System boundary

The engine and server own game truth. Frontends own presentation and input. In network mode, the shared protocol carries player commands and redacted events between clients and server. Browser HTTP and WebSocket operations are performed by JavaScript and passed to the Rust/Wasm controller as serialized messages.

Out of scope for the current architecture are durable room storage, AI opponents in server-hosted matches, clocks, and additional game variants.

## 4. Solution Strategy

- **Core first:** model board state and classic rules in `gotg-core`; use it for authoritative transitions in hot-seat and server-hosted play. Keep it deterministic, UI-neutral, and transport-neutral.
- **Privacy at the boundary:** keep complete state in the hot-seat session or server, then use core-generated `PlayerView`s for player-facing rendering and messages.
- **Composable integration:** use `gotg-protocol` for versioned network contracts and `gotg-client` for optional UI-neutral setup/session behavior. Future applications can adopt only the layers they need.
- **Separate strategy policy:** keep player-side intelligence in `gotg-intelligence`, which proposes validated deployments and actions from player-visible inputs. The policy does not own rules, and callers still submit actions through the ordinary authoritative path.
- **Thin authoritative server:** keep network room lifecycle and transport in `gotg-server`; it applies commands through core and emits public challenge outcomes and a fresh view for each recipient.
- **Replaceable applications:** keep rendering and device-specific input in app-specific code. Current TUI, desktop, and browser crates are reference apps, not a permanent or exhaustive set. `gotg-web` supplies the current Wasm boundary; browser JavaScript owns browser networking.
- **Separate assets:** share artwork through `gotg-assets` where useful; the browser build copies those assets into its static web directory.

## 5. Building Block View

### Workspace-level building blocks

| Crate or component | Responsibility | Main dependencies |
| --- | --- | --- |
| `gotg-core` | Piece and board types, roster and deployment validation, combat, canonical action transitions including resignation, accepted-action recording and replay, validated private archives, view-based legal-move guidance, and player-view redaction. | Serde, `thiserror`; no I/O. |
| `gotg-intelligence` | Seeded, finite-budget policies at Practice, Standard, and Strong levels that propose reviewable deployment candidates and turn moves from player-safe inputs. It does not own rule validation or match state. | `gotg-core`, `rand`, `thiserror`. |
| `gotg-protocol` | Version 3 JSON client/server messages, including resignation and redacted completed-match histories, and protocol errors; re-exports domain view types. | `gotg-core`, Serde, `serde_json`. |
| `gotg-client` | Shared setup and session model, including editable validated deployment drafts, local and network resignation dispatch, validated retention of the assigned player's completed history, client configuration, native transport support, platform-random and RNG-injected deployment, and player-view interaction guidance. Local practice and autoplay orchestration. | `gotg-core`, `gotg-protocol`, `gotg-intelligence`. |
| `gotg-server` | Room creation/joining, reconnect credentials, WebSocket transport, authoritative command processing, and per-player event delivery, including a separate redacted history when a match ends. | `gotg-core`, `gotg-protocol`, Axum, Tokio. |
| `gotg-tui` | Terminal rendering, keyboard/mouse controls, and hot-seat, network, human-versus-intelligence, and local agent autoplay flows. | `gotg-client`, `gotg-core`, `gotg-protocol`, Ratatui, Crossterm. |
| `gotg-desktop` | Native egui interface and piece-art rendering for hot-seat, network, human-versus-intelligence, and local agent autoplay flows. | `gotg-client`, `gotg-core`, `gotg-protocol`, `gotg-assets`, eframe. |
| `gotg-web` | `wasm-bindgen` API exposing a Rust web controller to JavaScript. | `gotg-client`, `gotg-core`, `gotg-protocol`, `wasm-bindgen`. |
| Browser host (`crates/gotg-web/web`) | HTML/CSS/JavaScript UI, browser HTTP/WebSocket I/O, and static piece artwork. | Generated `gotg-web` Wasm bindings and browser APIs. |
| `gotg-assets` | Shared SVG piece artwork and favicon for Rust clients. | No runtime dependencies. |

`gotg-protocol` depends on `gotg-core`; `gotg-client` depends on both. `gotg-intelligence` depends on `gotg-core` and remains separate from the client and protocol crates. Frontends can use the shared client layer while importing protocol, core, or intelligence types where their application needs them. `gotg-server` depends on core and protocol and does not depend on client UI code.

### Client evolution model

`gotg-tui`, `gotg-desktop`, and `gotg-web` demonstrate ways to build clients. More clients may be added. There is no architectural requirement that every client expose the same feature set, interaction model, release cadence, or level of polish. A client may be a small sample, grow into a large application, or become inactive.

The reusable contracts are the primary integration surface:

- Use `gotg-core` for authoritative game types and transitions when the application owns or embeds game state.
- Use `gotg-protocol` to interoperate with `gotg-server`.
- Use `gotg-client` for shared setup/session behavior when it fits the application. An integrator may implement its own client state or transport around core and protocol instead.
- Use `gotg-intelligence` for player-safe seeded policies and local human-versus-agent or agent-versus-agent orchestration. Clients own preview/accept interaction and playback timing; proposed actions still pass through the ordinary core validation path.
- Use `gotg-assets` when the shared piece artwork and its license fit the application.

Keep changes in shared crates focused on behavior that is genuinely domain-level or UI-neutral. Do not expand a shared API solely to make reference clients look identical; frontend-specific capabilities belong in that application's crate. The workspace may continue compiling and testing all included reference apps, but their inclusion does not imply a promise of synchronized user-facing features.

Commercial features, presentation frameworks, and platform packaging belong in application or service layers. They must not introduce frontend, payment, or account-system dependencies into `gotg-core`. The current Rust/Wasm browser controller and JavaScript UI can be replaced or wrapped as the browser product evolves, provided the game and privacy contracts remain intact.

### Trust boundaries

1. The server and hot-seat `ClientSession` may hold full board state.
2. A local player's rendering receives only the current side's `PlayerView` through `ClientSession`.
3. A network server creates a separate `PlayerView` for White and Black. The opponent's pieces remain represented by hidden markers with opaque IDs.
4. `ChallengeResolved` reports the public outcome and removed IDs, not piece ranks. Subsequent views remain redacted.

The core API exposes `BoardState::pieces()` as arbiter-side data. Its callers must not forward those values directly to clients.

## 6. Runtime View

### Local hot-seat match

1. The frontend records each player's deployment using shared setup helpers.
2. `ClientSession::hot_seat` converts both deployments to core placements and calls `BoardState::setup` for full validation.
3. The session exposes the first player's redacted view.
4. A `ClientCommand` is translated to a core `GameAction` and applied through `BoardState::apply_action`; the session creates a view for the next active player. Resignation ends the match immediately without revealing the opponent's ranks.
5. The frontend masks the board during handoff, then renders only the next player's view.

### Deployment draft

`gotg-client::DeploymentDraft` provides UI-neutral placement, movement, removal, remaining-piece random fill, smart-candidate completion validation, and finalization operations. The TUI, desktop, and browser apps use it for hot-seat, network, and practice setup. The draft remains local and editable after random or smart completion, and explicit finalization validates it before handing off to the next hot-seat player, sending the network deployment command, or starting practice. Smart completion applies directly to the draft in all three apps, through `gotg_client::local_play`. Rerolls preserve manually placed pieces.

### Human-versus-intelligence and autoplay

The TUI, desktop, and browser apps build a local `PracticeMatch` through `gotg_client::local_play` with complete deployments validated by `GameRecorder`. A human receives their side's `PlayerView`; the agent receives only its side's view and public observations. Each side's action goes through the recorder.

Before the demo starts, `DemoSetup` lets each side change its deployment candidate; all three apps then preview and start the same selection. The autoplay flow uses `AutoplaySession`, which wraps `AutoplayMatch` with two independently seeded policies. Each policy receives only its side's `PlayerView` and public observations. `frame()` returns a rank-free `SpectatorFrame`; the local renderers call `demo_display_frame()` for a `DemoDisplayFrame` that includes both armies' ranks and piece positions. That display frame is local-only and must not enter protocol messages or policy inputs. The session stops at 500 steps; each client owns its play/pause/step timing and reports the limit with a presentation-limit message, not a game result.

### Roles and strategies

`gotg-intelligence` classifies pieces with `PieceRole` and builds automated deployments from a `DeploymentStrategy`. These are playing heuristics, so `gotg-core` does not know about them. Practice uses Linear Assault; Standard and Strong choose among the other seven strategies by seed and reroll ordinal. Manual placements are always kept.

The roles follow the [Wikipedia article](https://en.wikipedia.org/wiki/Game_of_the_Generals). Its piece counts and rank ranges disagree in places, so the named rank ranges are used: Killers are the five- and four-star Generals, Sweepers run from three-star General to Major, and Probers from Captain to Sergeant.

### Server-hosted match

1. A client creates a room through `POST /rooms`, or joins through `POST /rooms/{code}/join`; the server returns the assigned side and reconnect token.
2. The client connects to `/rooms/{code}/ws` with that token and submits a complete private deployment.
3. `RoomManager` validates each army. When both arrive, the server assigns piece IDs and creates a `GameRecorder`, which owns the live `BoardState` and versioned private action record. It sends a player-specific view to each connected player.
4. On each command, the server validates protocol version 3 and applies the authenticated player's action through `GameRecorder::apply_action`, which appends only actions accepted by the core. Either player can resign regardless of turn; the server rejects actions after the match ends.
5. If a challenge occurs, the server sends its result and removed opaque IDs, then sends each player a newly generated view. When an action ends the match, the server independently derives and sends each connected player a `PublicGameHistory` for that player. The event includes no private record or initial deployment, and disconnected recipients receive nothing.
6. Reconnect uses the room and token while the in-memory room still exists. Process restart loses current room state.

### Browser match

1. The page loads generated JavaScript and Wasm bindings and initializes `WebGame`.
2. JavaScript passes setup and gameplay input to the Rust/Wasm controller.
3. For network play, JavaScript performs browser fetch/WebSocket calls, sends JSON strings returned by the controller, and passes incoming server messages back to it.
4. The controller uses `gotg-client` and returns serialized, player-facing state for rendering.

## 7. Deployment View

| Deliverable | Build and runtime |
| --- | --- |
| TUI reference application | Rust executable `gotg-tui`, distributed as a workspace binary and published crate. Runs in a terminal using Crossterm/Ratatui. |
| Intelligence policy | Rust library crate `gotg-intelligence`, distributed as a workspace crate. Consumers provide a player view or own deployment choices and receive a deployment candidate or proposed action. |
| Desktop reference application | Rust executable `gotg-desktop`, distributed as a workspace binary and published crate. Runs as a native eframe application. |
| Server | Rust executable `gotg-server`, distributed as a workspace binary and published crate. Binds to `0.0.0.0:3000` by default; bind address, CORS origins, and verbose logging are configurable. |
| Browser reference application | `./crates/gotg-web/build.sh` builds the Wasm module, runs `wasm-bindgen`, and stages artwork and generated bindings under `crates/gotg-web/web`. The static app can be served by any static web host. |
| npm package | `@kanutocd/gotg-web` contains generated JS/Wasm bindings built from the `gotg-web` crate. |
| Documentation site | Zensical builds Markdown from `docs/` into `site/`; the workflow copies the browser demo into the Pages artifact before deployment. |

These rows describe current reference deliverables. Third-party applications may choose different deployment and packaging approaches while consuming the shared crates or protocol.

The server stores rooms in process memory. No database or durable restart recovery is currently part of the deployment. The server defaults to allowing all browser origins; deployments that need a restriction should set `GOTG_CORS_ORIGINS` or pass `--cors-origin`.

## 8. Cross-cutting Concepts

### Information hiding

Treat full board state, deployments, and reconnect tokens as private server/session data. Use `BoardState::to_player_view(viewer)` before creating player-facing messages. Tests in `gotg-protocol` compare serialized views for different hidden opponent deployments to check that ranks do not leak.

### Rule ownership and state transitions

`gotg-core` is the final authority for setup and game legality. Client destination checks exist to guide interaction and highlight moves, not to replace authoritative validation. `gotg-server` associates an authenticated connection with a player side before submitting a command.

### History and archives

`GameRecorder` applies an action and records it only when the core accepts it. `GameRecord` can replay the initial setup and accepted actions and produce a player-specific redacted history. `GameArchive` is a versioned JSON format that restores only after deployment validation and full action replay; it contains hidden deployments and must be treated as private data. Server rooms keep their recorder only in memory: there is no durable room recovery or history endpoint. The browser stores only the completed redacted history delivered to its player, validates stored records through the Wasm controller, and replays the recorded public views and events; this local library is subject to browser profile storage availability and is not cloud backup.

### Coordinates and identifiers

The board is 8 rows by 9 columns. Rows are numbered from White's home edge and columns from White's left. Piece IDs support stable UI tracking and removal events; opponent IDs in player views are opaque and do not encode rank.

### Protocol and configuration

`gotg-protocol` wraps JSON messages with a numeric protocol version. Current clients and server use version 3, which includes resignation and the player-specific completed-history event; version negotiation is not supported, so peers must use the same version. Shared client configuration accepts environment values and applicable command-line options; server bind address, CORS origins, and verbose logging use server-specific environment variables and options.

### Errors and observability

Core and protocol libraries return typed errors. The server maps rejected commands to player-facing error events and can emit opt-in verbose lifecycle/protocol-type logs. Verbose server logs are designed to omit tokens, deployments, and hidden ranks.

### Assets and licensing

Game logic and software code use MIT. Piece illustrations are separately licensed CC BY-SA 4.0 and require attribution. The browser build copies shared artwork into its static asset directory; generated Wasm and JS artifacts are built outputs.

## 9. Architecture Decisions

These are current architectural choices; this section summarizes rationale and is not a substitute for a detailed ADR when a decision needs a longer record.

| Decision | Rationale |
| --- | --- |
| Keep rules in a pure `gotg-core` crate. | Reuse and test the same deterministic rules in hot-seat sessions and server-authoritative games. |
| Send player-specific views instead of `BoardState`. | A single engine board can retain true ranks while each client sees only its own ranks. |
| Share a UI-neutral `gotg-client` crate. | Client applications can reuse setup/session behavior where it fits while keeping rendering and input separate. |
| Use a versioned protocol crate. | Keep transport payloads independent from individual frontends and make message compatibility explicit. |
| Use browser-owned networking for Wasm. | JavaScript uses browser fetch/WebSocket APIs and bridges JSON to the Rust/Wasm controller. |
| Keep live rooms in memory for the current server. | This keeps the first server implementation small; room state is lost on process restart. |
| Publish shared code and generated web bindings separately. | Rust consumers use crates.io; JavaScript consumers install the npm package. |

## 10. Quality Requirements

| Quality goal | Scenario and expected behavior |
| --- | --- |
| Confidentiality | Given two boards that differ only in hidden enemy ranks, a player's serialized `PlayerView` does not disclose those ranks. Challenge events reveal outcomes/removals, not identities. |
| Rule correctness | Given a submitted action, both hot-seat and server paths use the same core transition rules and return the same result for the same state and player. |
| Determinism | Given the same complete board and sequence of actions, core transitions produce the same state and results without wall-clock or ambient RNG input. |
| Client integration correctness | Every client that integrates with the core/server respects game validation and the player-view privacy boundary. Different clients may have different features and interaction models. |
| Protocol clarity | A message with an unsupported version is rejected rather than decoded as if it used the current schema. |
| Recoverability | A disconnected player may reconnect while the in-memory room exists; recovery after server process loss is currently unsupported. |
| Frontend independence | A new or substantially evolved client can integrate through the shared domain/protocol APIs without requiring core changes for rendering or commercial product features. |
| Build confidence | CI checks formatting, lint, Rust tests, rustdoc warnings, Wasm compilation, browser JavaScript syntax and tests, and browser demo generation; documentation and release workflows build their respective deliverables. |

## 11. Risks and Technical Debt

- **In-memory rooms:** restarts lose games, room credentials, and deployments. Durable recovery requires a separate storage and credential design.
- **Protocol coordination:** protocol changes affect server and all clients. Version bumps and coordinated releases are required when old clients cannot safely interpret new messages.
- **CORS default:** the current wildcard default is convenient for development; deployed servers should configure the allowed origins appropriate to their hosting setup.
- **Test-only internal states:** some core unit tests construct partial board states directly. A future public scenario/analysis API would need validation so invalid states cannot become live matches.
- **Room durability:** action records and portable archives exist, but room codes, reconnect credentials, and live multiplayer sessions are not persisted or restored after server restart.
- **Generated browser artifacts:** Wasm bindings and copied artwork must be built before serving the browser client. CI artifacts are used to pass the demo between CI and documentation deployment.
- **Web product evolution:** the current browser UI is JavaScript around a Rust/Wasm controller and is not yet a PWA. A responsive SPA/PWA is a plausible product direction. React, Vite, and Tailwind are potential application-layer choices, not current dependencies or architecture decisions; evaluate them against product needs while preserving the core boundary.
- **Mixed asset licensing:** artwork distribution must retain CC BY-SA attribution independently of the MIT code license.

## 12. Glossary

| Term | Meaning |
| --- | --- |
| **Adjutant / arbiter** | The referee role that privately resolves challenges; in network play, `gotg-server` performs this role. |
| **Challenge** | A move onto an opposing piece's square, immediately resolved using both hidden ranks. |
| **Deployment** | In game-setup contexts, arrangement of a player's roster on their home-zone squares. Elsewhere, use the surrounding context to distinguish software or infrastructure deployment. |
| **Flag grace** | The opponent's final turn to challenge a Flag that reached the far back rank while an enemy piece was adjacent. |
| **Game record** | Private initial deployments plus the sequence of actions accepted by the rules engine; replay derives results rather than trusting stored outcomes. |
| **Game archive** | Versioned JSON envelope for storing and validating a private game record. It contains hidden ranks and is not a player-facing history format. |
| **Hot-seat** | Local two-player play on one device, with a private handoff between players. |
| **Player view** | A board snapshot addressed to one player, with that player's ranks visible and all opposing ranks masked. |
| **Roster** | The exact multiset of 21 pieces each player deploys. |
| **Room code** | Short identifier used to join a server-hosted match. |
