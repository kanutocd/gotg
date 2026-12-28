# Engine Intelligence Calibration Procedure

## Purpose

Compare the current `Practice`, `Standard`, and `Strong` heuristics on repeatable
inputs. The results are calibration evidence for the current implementation;
they are not an Elo estimate, a claim of canonical strategy, or a promise about
human win rates.

## Seeded self-play sweep

Run the built-in matchup sweep from the repository root:

```sh
cargo run -p gotg-intelligence --example calibrate -- 20
```

The argument is the number of seeds per White/Black policy pairing. For each
pair, the runner uses generated deployments, runs one game with each side
moving first, and reports wins, draws, games stopped at the 500-step
presentation limit, and policy errors. Every policy has the same default
candidate budget. The seed mapping and matchup order are fixed, so identical
source and arguments produce identical output.

Use at least 20 seeds per side order for a first check, then increase the
sample before making policy changes. Preserve the command, revision, and raw
CSV output with any reported comparison. Interpret a matchup together with
step-limited games and policy errors; do not silently count either as a draw.

## Human playtest procedure

The purpose is to notice choices and deployment behavior that an outcome count
does not explain. This is descriptive feedback, not a strength ranking.

### Run a fixed-revision client batch

1. Record the source revision with `git rev-parse HEAD`. Do not change policy
   code during this batch.
2. Launch the desktop client with `cargo run -p gotg-desktop`.
3. Keep the same candidate budget for every game. Use Balanced (32) to match
   the seeded sweep above.
4. For each tier (Practice, Standard, Strong), play once as White and once as
   Black: six games total.
5. Across those six games, use both kinds of human deployment:
   - accept a smart deployment candidate;
   - arrange the human formation manually.
   Record which kind you used in each game. If you want a balanced comparison,
   run both deployment kinds for every tier and side (12 games total).
6. In the first batch, set the human to move first in all six games. For an
   optional second batch, set the agent to move first in all six games. Record
   the chosen order.
7. During each match, note any repeated or clearly poor choice you observe.
   After the match, record the result, number of turns, challenge count, and
   the observation. Include a concrete move or position in the note when
   possible.
8. Finish the batch before changing a heuristic. If you do change one
   documented behavior, record the new revision, rerun the seeded sweep, and
   repeat the same client batch.

Use one row per match with these fields:

```text
revision,tier,human_side,budget,seed,first_player,human_deployment,result,turns,challenges,observations
```

### Seed limitation in the current clients

The desktop and browser practice screens do not expose a seed setting. Repeating
a game in either client does not create a new seed. Record the client seed as
`fixed/not selectable`; varying your manually authored formation can explore
different positions, but it is not a distinct-seed test. The current policy
match seed is fixed in client code, and smart deployment preview uses its own
fixed seed.

The 100-seed command-line sweep above supplies seed variation for automated
self-play, not human-versus-agent matches. A human comparison across distinct
seeds requires a seed-selectable practice harness or client control. Until
that exists, the client batch above is a fixed-seed behavior review and should
be reported as such.

## Current policy hypotheses

- `Practice` favors forward progress and a simple Flag/Private deployment
  pattern.
- `Standard` adds Flag protection, adjacent Spy coverage, officer row coverage,
  and rank-aware movement.
- `Strong` weights formation coverage more heavily, spreads senior officers
  across files, and uses the acting player's public challenge outcomes to
  adjust challenge appetite.

These are transparent policy differences chosen for testing. The game rules do
not specify an optimal move or formation, and no result from this procedure
should be presented as evidence of one.

## Initial seeded run

On 2026-12-21, the command below completed successfully with 20 seeds and the
default budget (40 games per tier pairing, swapping the first player):

```text
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,22,18,0,0,0
Practice,Standard,17,23,0,0,0
Practice,Strong,15,25,0,0,0
Standard,Practice,30,10,0,0,0
Standard,Standard,24,16,0,0,0
Standard,Strong,23,16,0,1,0
Strong,Practice,30,8,0,2,0
Strong,Standard,13,26,0,1,0
Strong,Strong,16,24,0,0,0
```

This is a first mechanical check only. The mixed results and step-limited
games do not establish an ordering between tiers; human playtests and more
seeds are still needed before tuning or describing relative strength.

## 100-seed follow-up run

On 2026-12-21, the sweep was repeated with 100 seeds per ordered policy
pairing, using the default budget of 32. The source revision was
`4c96092d9aba279d1ec8f3b45527e543d7825b07`. This produces 200 games per
ordered pairing (100 for each first-player choice), or 1,800 games total.

Command:

```sh
cargo run -p gotg-intelligence --example calibrate -- 100
```

Raw output:

```text
seeds per side order: 100; candidate budget: 32
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,105,93,0,2,0
Practice,Standard,76,124,0,0,0
Practice,Strong,59,141,0,0,0
Standard,Practice,118,82,0,0,0
Standard,Standard,104,96,0,0,0
Standard,Strong,84,114,0,2,0
Strong,Practice,139,57,0,4,0
Strong,Standard,93,104,0,3,0
Strong,Strong,93,105,0,2,0
```

There were no policy errors or draws. Thirteen games reached the presentation
step limit. The mixed ordered-pair outcomes and the self-play color splits do
not establish a reliable tier ordering. Treat this as a larger mechanical
repeatability and completion check, not as evidence of human performance or
strategy quality.

The human playtest procedure above has not been performed. It requires human
observations about repeated or clearly poor choices; automated self-play
cannot supply those observations.

## 100-seed run after the Flag-advance change

On 2026-12-27 the same command was run after all tiers began penalizing a
forward Flag move and taking an immediately winning one. The change was applied
on top of revision `8482c8e`. These results supersede the earlier tables as the
baseline for later changes.

```text
seeds per side order: 100; candidate budget: 32
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,110,90,0,0,0
Practice,Standard,85,115,0,0,0
Practice,Strong,75,123,0,2,0
Standard,Practice,124,76,0,0,0
Standard,Standard,104,96,0,0,0
Standard,Strong,85,113,0,2,0
Strong,Practice,126,72,0,2,0
Strong,Standard,93,104,0,3,0
Strong,Strong,95,104,0,1,0
```

There were no policy errors or draws. Ten games reached the presentation step
limit. This is still not evidence of human performance or strategy quality.

## 100-seed run with roles, strategies, and defensive switching

The same command was run on top of revision `efedf7c` after deployment moved to
strategy formations and Standard and Strong gained a defensive switch. These
results are the baseline for later changes.

```text
seeds per side order: 100; candidate budget: 32
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,105,94,0,1,0
Practice,Standard,84,116,0,0,0
Practice,Strong,80,120,0,0,0
Standard,Practice,115,85,0,0,0
Standard,Standard,103,95,0,2,0
Standard,Strong,86,112,0,2,0
Strong,Practice,126,70,0,4,0
Strong,Standard,110,90,0,0,0
Strong,Strong,98,100,0,2,0
```

The changes did not show a clear gain in strength: differences from the previous
run go both ways. A trial that also turned defensive without being outnumbered
left up to 14 of 200 games unfinished per pairing, so it was narrowed. Each tier
uses a fixed seed here, so this run does not compare the strategies themselves.

## 100-seed run with formation cover constraints

The same command was run on top of revision `20a906f` after formations were
constrained to keep flank cover and forward Spies and Privates. These results
are the baseline for later changes.

```text
seeds per side order: 100; candidate budget: 32
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,114,86,0,0,0
Practice,Standard,80,120,0,0,0
Practice,Strong,79,121,0,0,0
Standard,Practice,121,78,0,1,0
Standard,Standard,108,92,0,0,0
Standard,Strong,83,117,0,0,0
Strong,Practice,143,57,0,0,0
Strong,Standard,118,80,0,2,0
Strong,Strong,93,104,0,3,0
```

## 100-seed run with challenge memory and tactics

The same command was run on top of revision `d7f4032` after Standard and
Strong gained challenge memory, probing, Spy hunting, and bluffing. These
results are the baseline for later changes.

```text
seeds per side order: 100; candidate budget: 32
white,black,white_wins,black_wins,draws,step_limited,policy_errors
Practice,Practice,114,86,0,0,0
Practice,Standard,86,114,0,0,0
Practice,Strong,61,139,0,0,0
Standard,Practice,132,67,0,1,0
Standard,Standard,99,93,0,8,0
Standard,Strong,69,119,0,12,0
Strong,Practice,146,54,0,0,0
Strong,Standard,112,83,0,5,0
Strong,Strong,88,100,0,12,0
```

Against the unchanged Practice tier, Strong won 285 of 400 games, up from 264.
Standard won 246, against 241 before. Up to 12 of 200 games per pairing reached
the step limit, up from 3. The policies do not react to bluffs, so this run
cannot measure whether bluffing works.
