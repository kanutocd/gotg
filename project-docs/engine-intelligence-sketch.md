# GotG Engine Intelligence, Demo Play, and Learning — Sketch

> **SKETCH — PROPOSED — NO TARGET MILESTONE SET**
>
> This is an evolving product and architecture sketch, not an implementation plan or a statement of current behavior. Update it as the design is explored. It follows the boundary noted in [Engine Feature Recommendations](engine-feature-recommendations.md#nice-later-outside-the-engine): intelligence policy stays outside `gotg-core`.

## Intent

Explore a player-facing feature called **Engine Intelligence**: a person can play a match against a built-in opponent, and two built-in opponents can play each other as an autoplay demo. This reframes the recommendation “Solo practice against an AI” as a reusable agent capability that can serve both play and demonstration.

The engine continues to apply the rules and own game truth. An intelligence agent proposes actions as a player; it does not modify the rules or bypass normal action validation.

## Modes

### Play vs Intelligence

One person chooses White or Black and the intelligence agent controls the other side. The human and agent use the same match and action path, so challenges, turns, resignation, and game results remain governed by `gotg-core`.

### Watch a Demo

Two agents play a match automatically. A viewer can watch at a chosen pace and, as a possible extension, pause or step through actions. This mode can showcase the game without a second person or a network opponent.

An agent-versus-agent demo should use the same hidden-rank rules as a human match. Each agent receives only its own player view and public observations. A spectator view may show piece positions and public outcomes, while opponent ranks remain masked until the game makes that information public. Revealing both armies during play would be a separate, clearly labeled analysis mode with its own privacy expectations.

## Intelligence levels

Difficulty should change the agent's policy and bounded computation, not the game rules or the information it can access. Possible initial labels:

| Level    | Move policy                                                                                                             | Deployment policy |
|----------|-------------------------------------------------------------------------------------------------------------------------|-------------------|
| Practice | Chooses legal moves using a few simple goals and sometimes makes weak choices. It should be approachable for learning. | Produces a valid formation with simple, easy-to-understand placement goals and variety. |
| Standard | Values useful movement and takes challenges when public information suggests a reasonable chance of success.           | Uses a more deliberate formation, balancing important ranks, protection, and routes for movement. |
| Strong   | Maintains beliefs about hidden ranks from public play and spends more computation comparing candidate actions.         | Spends a larger bounded budget comparing formations and their positional structure. |

These names and descriptions are provisional. Calibrate strength through playtesting rather than promising a specific rating. Deployment “smartness” should describe how deliberately the formation is constructed, not promise a win rate; formations should retain variation. Bound computation for both deployment and moves so the UI remains responsive. Where randomness is used, accept an explicit seed so a demo can be reproduced.

There is no canonical smart move, winning formation, or official difficulty scale to import: the rules define legal play, not the best strategy. `gotg-intelligence` should own an explicit, versioned policy whose initial goals are documented and reviewable. Move choices can start from core-provided legal destinations and score them using only the agent's own view and public play history. Deployment choices can start from transparent positional heuristics for the agent's own pieces. Tune and compare the tiers through repeatable scenarios and human playtests; describe what each tier tends to do, and avoid presenting a heuristic as an authoritative rule or guaranteed winning strategy.

### What published strategy advice suggests

The strategy material found so far is advice and reported player practice, not controlled evidence that a formation wins more often. The 1980 Ideal electronic game manual recommends understanding the Spy/Private relationship, warns that tightly surrounding the Flag with strong pieces can leave a weak route for an opposing Flag, and says not to assume a stationary back-row cluster contains the Flag ([manual, “Strategy Tips”](https://www.houseofgames.ca/Rules/Generals%20rules.pdf#page=2)). A strategy page on a Game of the Generals history site describes competing Flag placements, spreading major pieces across flanks, keeping mobility, probing enemy flanks, tracking revealed information, and retaining Privates against surviving Spies ([strategy article](https://philggo.wixsite.com/home/strategy)). These ideas point to tradeoffs, not one best formation; the latter page's authoritativeness and claims are not independently verified.

Candidate policy goals to test from this advice:

- Avoid treating Flag safety as “surround it with the strongest pieces”; balance concealment, protection, and escape/mobility.
- Keep enough Privates available to answer suspected or confirmed Spies, while avoiding an obvious, immobile Flag bunker.
- Preserve routes and space for valuable pieces to move; distribute capability enough to respond on more than one flank, while allowing deliberate concentration as a chosen style.
- Probe with lower-cost or uncertain pieces, update beliefs from challenge outcomes and observed movement, and avoid spending a valuable piece without a reason.
- Treat bluffing and decoys as options, not assumptions. Software cannot use table talk, and movement-based deception should be evaluated against opponents rather than assumed effective.

Do not copy every published tip literally. Some online guides describe variants or add rules not present in this project's classic rules, and formation pages often present illustrative examples without evidence of comparative win rates. Only retain advice compatible with this project's rules; label the rest as variant-specific or unverified.

## Smart deployment and rerolls

Alongside the existing randomize action, explore an intelligence-generated deployment. A player can choose a smartness level, preview a complete formation, then accept it or request another candidate. The player remains in control: generating a candidate does not submit or lock the deployment.

When the player has already placed some pieces manually, a generated candidate should preserve those placements and fill the remaining roster and home squares. Requesting another candidate replaces only the previously generated placements, not the player's manual placements. The UI therefore needs to distinguish manual placements from the current generated candidate until the player accepts or edits it. Once edited, the edited pieces become manual for subsequent candidates.

The first useful behavior may be heuristic rather than search-heavy: place the Flag defensibly, avoid obvious clustering or blockages, and leave useful routes, while respecting deployment validation. These are proposed heuristics, not canonical rules or proven best practices. Candidate scoring should use only the player's own pieces and board zone; no opponent setup exists to inspect. Keep this policy in `gotg-intelligence`, not in `gotg-core`. The current `gotg-client::randomize_deployment_with_rng` remains a simple reproducible random fill helper and can continue serving players who want unscored randomization.

## Proposed system boundary

The agent is a separate policy component that consumes player-facing information and returns a proposed action. The app or match runner submits that action through the normal session or server path. The rules core remains authoritative and rejects invalid actions as it does for human input.

```mermaid
flowchart LR
    H[Human input] --> R[Match runner]
    A[Agent policy] --> R
    R --> C[gotg-core rules]
    C --> V[Side-specific PlayerView]
    V --> A
    V --> U[Human UI]
```

Possible workspace boundary: a future `gotg-intelligence` crate depends on public core types and implements policy. It must receive a `PlayerView` plus public observations, never a complete `BoardState`, private archive, or the opponent's true ranks. Frontends such as `gotg-web` and `gotg-desktop` can use the crate independently. A UI-neutral match runner could coordinate two agents, but its location should be decided only if more than one client needs that behavior.

The agent may need a private memory of its own public observations, such as challenge results and previously inferred rank constraints. That memory belongs to the agent policy and must be derived from events available to that player. It must not be seeded from the server's full recorder.

## Relationship to onboarding and rules reference

`gotg-intelligence` can be reused as the opponent in solo practice and in interactive lessons where a learner plays against an agent. It could also provide repeatable demo players at selected difficulty levels. A lesson may ask the agent to follow a scripted policy for a specific exercise, provided the resulting moves still go through the normal rules path.

The intelligence crate should not own the canonical rank hierarchy, challenge matrix, or rules explanations. Those facts should agree with `gotg-core`; onboarding order, diagrams, examples, and presentation belong to the client. If multiple clients need a shared in-app rules reference, a future UI-neutral content or guide component could map authoritative core concepts to reviewed explanations. Add such a component only when shared content is needed.

The features can compose without merging responsibilities: a guide explains a rule or starts a lesson, the lesson configures an agent or scripted opponent, and `gotg-core` validates play. Agent-generated explanations may describe a public-safe decision, but they should not replace reviewed rules content or expose hidden ranks.

## Possible first delivery sequence

1. **Agent contract and legal baseline:** define a small interface for generating a valid deployment and choosing a turn action from the agent's player-specific observation. Add a seeded baseline policy that can complete a legal match and produce reviewable deployment candidates.
2. **Play and autoplay integration:** let a human play against one agent; add agent-versus-agent playback with controls for start, pause, and step if the shared runner supports them cleanly. Let the player preview, accept, or reroll an intelligence-generated deployment while preserving manual placements.
3. **Difficulty tiers:** add independently testable move and deployment policies or budgets for Practice, Standard, and Strong. Keep all tiers subject to the same observation and action constraints.

This sequence is only a starting point. It does not assign a milestone or require every reference client to adopt the feature.

## Design constraints to preserve

- Keep decision-making out of `gotg-core`; its rules remain deterministic and policy-neutral.
- Pass only the active agent's `PlayerView` and public observations. Do not expose complete server or hot-seat state to the agent.
- Submit proposed moves through the ordinary rules path. The agent is not an authority for legality or match results.
- Keep compute bounded and configurable. Use explicit seeds for reproducible randomized decisions.
- Give each agent only its own redacted `PlayerView`. In local agent-versus-agent demo display, show both armies' ranks so viewers can follow the pieces; keep the full-rank display frame local and out of network/protocol paths.
- Keep deployment policy explicit. Agent-generated formations must still satisfy normal setup validation. Preview and reroll must not silently overwrite a player's manual placements or submit a formation without confirmation.

## Open questions

- Should agent decisions use only the current `PlayerView`, or a structured stream of public events as well?
- Should the first policy be a simple heuristic, a belief-state search, or a deliberately weak baseline followed by stronger tiers?
- Which client should host the first human-versus-agent and autoplay modes?
- Should two agents use fixed, named policies, configurable difficulty levels, or both?
- How should a demo handle deployment: fixed sample formations, reproducible generated formations, or agent-selected formations? Should a player's smart reroll preserve all prior manual edits, as proposed here?
- What should the viewer see about the agents' choices? Any explanations must not expose hidden ranks or private beliefs.
- Should a completed demo use the existing public-history replay format, or remain an in-session autoplay view?
- Should local autoplay also support an optional rank-masked view, or is the full-rank local display sufficient for teaching and review?

## Related documents

- [Engine Feature Recommendations](engine-feature-recommendations.md#nice-later-outside-the-engine) records the original deferred solo-play recommendation.
- [Software Architecture](architecture.md) describes current crate and privacy boundaries.
- [MVP 3 implementation plan](engine-feature-implementation-plan-mvp3.md) is complete and unrelated to this proposed feature.
