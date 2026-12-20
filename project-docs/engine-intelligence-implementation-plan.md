# GotG Engine Intelligence Implementation Plan

> **IN PROGRESS — PHASE 1 COMPLETE; TARGET: TBD (post-v0.2.0 candidate)**
>
> This plan describes proposed work. It is not evidence that an intelligence agent exists or a release commitment. Agent policies remain outside `gotg-core`.

## Goal

Add a reusable `gotg-intelligence` crate that supplies player-side policies for two uses: a person playing against an agent, and two agents playing an autoplay demo. Agents must play through the ordinary game rules and receive only information available to the player they represent.

The initial policies should be reproducible and have configurable, bounded decision work. Intelligence also supports smart deployment: generate a strategically shaped formation for the player's own side, let them review it, and allow another candidate before they accept. Difficulty labels are provisional and should describe relative policy behavior, not promise a rating or fixed win rate.

## Current codebase baseline

- `gotg-core` owns setup validation, `PlayerView` redaction, legal-move guidance, and authoritative action validation. `BoardState::to_player_view` gives a player their own ranks and masks opposing ranks. `GameRecorder` applies accepted actions and records them.
- `gotg-client` provides deployment helpers, hot-seat and network `ClientSession` behavior, and command dispatch. It does not contain an opponent policy or a local agent match runner.
- `gotg-intelligence` now provides a seeded, finite-budget Practice policy. It generates validated deployment previews from player-owned manual placements and proposes a legal move from `PlayerView` plus a public-observation input. No reference client currently integrates the crate.
- `gotg-protocol` provides versioned multiplayer messages. The agent feature does not require a protocol change for local play.
- `gotg-tui`, `gotg-desktop`, and `gotg-web` are independent presentation clients. No client currently integrates an intelligence policy.
- Existing crate and privacy boundaries are documented in [the architecture](architecture.md). This baseline was checked against the current workspace source when preparing this proposal.

## Scope

### In scope

- A new UI-neutral `gotg-intelligence` crate that proposes a valid deployment and game action using a side-specific observation.
- Smart deployment candidates at selectable levels, with a preview/accept/reroll flow. When completing a partial manual deployment, preserve manual placements and replace only generated placements on reroll.
- A seeded, deterministic baseline policy and a bounded policy configuration suitable for different skill levels.
- Focused unit tests proving the policy only uses its supplied observation and returns actions accepted by the core in representative positions.
- A small local match orchestration API, if needed, for advancing agent-vs-agent demos through `gotg-core` and exposing player-safe views and public results.
- Incremental client integration for human-versus-agent and watchable agent-versus-agent play, beginning with one selected reference client.

### Out of scope

- Changes to canonical game rules, challenge resolution, or `gotg-core` policy behavior.
- Server-hosted AI opponents, network protocol changes, accounts, matchmaking, or remote agent execution.
- A belief-state search or strength guarantee in the first policy delivery.
- Full-rank spectator views during ordinary demos, or agent explanations based on private beliefs.
- Guided onboarding content or a canonical rules-reference system. The crate may be reused by future lessons, but reviewed explanations and lesson presentation belong outside the agent policy.
- Requiring every reference client to support the feature.

## Feature-specific constraints and decisions

- An agent receives a `PlayerView` for its side and an explicitly supplied sequence or summary of public observations. It must never receive `BoardState`, an archive, the opponent's deployment, or server-private recorder data.
- Deployment generation is a separate policy operation from turn decisions. It uses only the player's own roster, home-zone squares, and any manual placements they want preserved; no opponent information is available or needed.
- A generated deployment is a preview until the player accepts it. Rerolling must not erase manual placements, and accepting must still lead through the existing setup validation path.
- Agent output is a proposal. The caller submits it through the normal `GameRecorder`/session/server action path; core validation remains authoritative.
- All randomness is driven by an explicit seed or RNG supplied by the caller. Policies must not use ambient randomness or wall-clock time.
- Each choice has a documented finite budget (for example, candidate evaluations or search depth). A caller must be able to cancel or stop between decisions without leaving a match in a partially applied state.
- Generated deployments must pass existing setup validation. Named sample formations may be used for reproducible demos, but must not bypass validation.
- Difficulty names and behavior are provisional until playtesting. A higher tier may use more computation or richer public-history reasoning, but cannot gain privileged information.
- The first implementation should use core's legal-move guidance as a candidate generator where that API fits; it must still submit the selected action to the normal authority.

## Proposed design

`gotg-intelligence` owns policy and optional local agent-vs-agent orchestration. The move policy consumes a compact decision input containing the agent's `PlayerView`, its side, and public information made available since the prior decision. The deployment policy consumes the player's roster, home zone, and any manual placements to preserve. It returns a candidate formation with enough provenance for the caller to distinguish generated pieces from manual placements until acceptance. A policy instance may keep private memory derived solely from its allowed inputs; the caller controls its lifetime and resets it between matches.

The rules provide no canonical winning move, formation, or difficulty scale. `gotg-intelligence` is the source of truth for its own documented policy, which should be treated as a heuristic and calibrated through tests and play, not as a game rule. The first move policy should be a small heuristic with a reproducible seed and bounded candidate scoring. It should start from core-provided legal destinations and prefer legal progress and selected public-safe objectives, while allowing deliberately imperfect choices for the Practice tier. The deployment policy should similarly produce valid but varied candidates, initially using documented goals such as protecting the Flag, avoiding needless clumping, and leaving useful routes. These goals are hypotheses to validate, not canonical advice. The UI presents a candidate for review; it does not finish setup until the player accepts. A reroll replaces generated placements while retaining manual placements. Standard and Strong can be added in later phases after fixtures and playtesting establish useful distinctions. Avoid an opaque numeric “strength” promise.

Published advice located for this proposal is mixed in authority and empirical support. An [Ideal electronic-game manual](https://www.houseofgames.ca/Rules/Generals%20rules.pdf#page=2) gives high-level warnings about Flag placement and protecting against Spies; a [community strategy article](https://philggo.wixsite.com/home/strategy) describes flank deployment, probing, information tracking, and reserves. Neither establishes a canonical optimal policy or comparative win rates. Treat these as hypotheses for the initial heuristic set, check every recommendation against this project's classic rules, and document which hypotheses survive scripted scenarios and playtests. Exclude advice that depends on verbal table talk from automated policy unless translated into observable, in-game behavior.

The optional demo runner owns two policy instances and a `GameRecorder`, requests a decision from the active side, applies the proposal through the recorder, and returns a player-safe frame containing the public transition and redacted views. It must not return the recorder or complete board. Playback timing, pause, and step controls remain with the consuming UI unless more than one client needs a shared UI-neutral controller.

| Crate or component | Proposed change |
| --- | --- |
| `gotg-intelligence` (new) | Define observation and policy APIs, seeded policy configuration, smart deployment candidate generation, baseline move policy, and tests. Add local two-agent orchestration only if the policy and recorder APIs need a shared reusable runner. Depend on `gotg-core`; do not depend on a UI, server, or protocol crate. |
| `gotg-core` | No policy changes. Reuse the existing player view, setup validation, recorder, and game action APIs. Add a narrow public API only if implementation reveals a concrete missing domain contract. |
| `gotg-client` | No initial policy ownership. A client may compose the intelligence crate with its existing local session behavior if that is sufficient. |
| One selected reference client | Add human-vs-agent and/or autoplay presentation after the crate API is stable. The initial client is an implementation decision to settle before the integration phase. |
| Other clients and `gotg-protocol` | No required change. Future clients may independently adopt the crate; network play remains unchanged. |

## Implementation phases

### Phase 1: Observation contract, smart deployment, and seeded baseline policy — Complete

- **Changes:** Added `gotg-intelligence` to the workspace. Defined separate inputs and policy operations for deployment generation and turn-action selection. Implemented deterministic, explicitly seeded Practice policies with finite decision budgets. A deployment request preserves manual placements and returns a candidate; a new ordinal creates a reroll that replaces generated placements only. The baseline move policy accepts public history but currently chooses using only the supplied view.
- **Dependencies:** None. Confirm the required public observation fields against existing core types before adding new APIs.
- **Acceptance criteria:** Given the same seed and same input, each policy returns the same candidate/proposal. The move policy cannot access full board state through its API. Returned deployments pass core setup validation; rerolls preserve manual placements and change only generated placements. Returned turn actions are legal for the provided view in tested scenarios. Policies do not mutate game state or decide game results.
- **Verification:** Added unit tests for seed reproducibility, finite budgets, setup validity for both players, manual placement preservation across rerolls, core acceptance of a proposed move, and masked-rank invariance. `cargo fmt --all -- --check`, workspace Clippy, and `cargo test --workspace -j 1` passed. The first parallel workspace test attempt hit a rustc SIGSEGV compiling `wgpu-types`; the single-job rerun passed. A direct `wasm32-unknown-unknown` check initially found missing `getrandom/js` target configuration; after adding the target-specific feature, `cargo check -p gotg-intelligence --target wasm32-unknown-unknown`, crate tests, formatting, and crate Clippy passed.

### Phase 2: Human-versus-agent and local autoplay flow

- **Changes:** Integrate the policy with one chosen reference client for a local human-versus-agent match. In setup, let the player select smartness, preview a candidate, accept it, or request another candidate. Add agent-versus-agent autoplay using two independently seeded policies and player-specific views. Surface public transition results and redacted spectator information; add start, pause, resume, and step controls if these fit the chosen client. Route every proposal through the ordinary core/session action path.
- **Dependencies:** Phase 1. Choose the first client and decide whether autoplay orchestration can remain in that client or has a concrete second consumer that justifies a UI-neutral runner in `gotg-intelligence`.
- **Acceptance criteria:** A human can complete a local match against the agent. During setup, a human can inspect, accept, and reroll a smart deployment without losing manual placements. Two agents can advance a reproducible demo to a normal game result or an explicit bounded stop condition. Neither policy nor the live spectator presentation sees opposing ranks. Rejected actions are handled as policy/integration errors and are not silently applied. Existing network and hot-seat flows continue to use their existing paths.
- **Verification:** Focused integration tests for complete agent-driven matches, view privacy, reproducible autoplay, stop/pause/step behavior where implemented, and ordinary result handling. Manually review the selected client flow at the supported target(s), then run workspace checks.

### Phase 3: Calibrated intelligence tiers

- **Changes:** Add Standard and Strong move and deployment tiers as independently testable policy configurations or implementations. Improve use of public challenge history for moves and formation structure for deployments while keeping compute bounded. Add fixtures and a playtest procedure to compare tiers without claiming fixed skill ratings.
- **Dependencies:** Phases 1 and 2; representative playtests and an agreed decision budget for supported clients.
- **Acceptance criteria:** Each move and deployment tier has documented, observable policy differences and a finite work limit. Every tier receives the same class of allowed information. For fixed seeds and inputs, behavior remains reproducible. Tier selection changes policy only and does not alter rules or legality.
- **Verification:** Unit tests for each tier's budget and information constraints, reproducibility tests, scripted-position policy checks, and playtests across multiple seeds. Report observed outcomes as calibration evidence, not a guaranteed rating.

## Compatibility and rollout

Adding a Rust workspace crate does not change the JSON protocol or existing match records. Clients that do not depend on `gotg-intelligence` continue to operate as before. Publish and release the new crate only after its API and target support are verified. Client-specific feature availability may differ; no coordinated protocol release is needed unless a later network-agent feature is proposed separately.

## Privacy and security review

The full board and private archives remain in the authoritative session/recorder. Policy calls take only one player's `PlayerView` plus public observations. Agent-versus-agent orchestration must create separate inputs for each policy and a spectator output that contains public positions/results while keeping ranks masked. A full-rank post-match analysis view, if desired, must be a distinct later feature with explicit local-only semantics.

Tests should construct states that differ only in hidden opponent ranks but yield the same player view, then verify the policy has no differing input from which to infer those ranks. Review serialized or UI-facing demo frames to ensure they contain no full `BoardState`, opponent `Piece` values, private archive, or agent-private memory.

## Risks and open decisions

- Which reference client should host the first integration? The browser may be a likely product surface, while desktop may make a faster local prototype; choose based on the intended near-term user flow.
- Should the first policy receive only the latest view or a typed stream of public events? The Strong tier likely needs history, but a compact sufficient representation should be preferred over protocol messages or private records.
- Should generated candidates preserve every manual placement after edits, or should the UI offer an explicit “replace entire formation” option as well? The proposed default is to preserve manual placements on reroll.
- What should the deployment tiers optimize for: Flag safety, mobility, rank coverage, or varied combinations? Playtesting should refine these heuristics without promising game strength.
- Which heuristic goals should define each tier, and which representative scenarios and human playtests should be used to assess them? There is no rules-defined canonical answer; document the chosen policy and its evidence.
- What setup behavior should agent demos use: seeded generated formations, reviewed sample formations, or a policy-selected deployment? All choices must remain validated and reproducible.
- Should agent-vs-agent autoplay use an existing `PublicGameHistory` after completion or expose an in-session frame stream? The live privacy boundary must be preserved either way.
- How should a bounded demo stop if neither side reaches a terminal result? Do not add a turn limit to core rules; an app-level demo stop must be labeled as a presentation limit, and should not misrepresent it as a game result.
- A compact heuristic may be weak or repetitive. Use playtests to guide tiers before investing in search or richer belief tracking.
- Browser/Wasm target support and dependency size should be checked before committing to browser integration; keep policy logic free of native-only dependencies.

## Completion checks

- Verify player-view-only policy inputs and masked-rank invariance.
- Verify deterministic seeded behavior and finite decision budgets for every shipped tier.
- Verify all proposed deployments/actions use core validation and transition paths.
- Verify smart deployment previews require player acceptance, and rerolls preserve manual placements while remaining reproducible under a fixed seed.
- Verify agent-vs-agent output and live UI do not disclose hidden ranks.
- Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` before marking the plan implemented.
- If a browser client is selected, verify the Wasm build and browser integration separately.

## Status updates

Phase 1 is implemented and verified. Phases 2 and 3 remain proposed; the overall feature is not complete. Update this status as later phases begin and finish. Update [the architecture](architecture.md) when delivered work changes a durable system boundary or decision.

## Related documents

- [Engine Intelligence sketch](engine-intelligence-sketch.md) contains the broader product exploration and open questions.
- [Software Architecture](architecture.md) describes current implemented crate and privacy boundaries.
- [Engine Feature Recommendations](engine-feature-recommendations.md#nice-later-outside-the-engine) records the original deferred solo-practice recommendation.
