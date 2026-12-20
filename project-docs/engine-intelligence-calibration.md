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

1. Freeze a revision and use the same candidate budget for all tiers.
2. Play each tier from both sides across several distinct seeds. Include both
   accepted generated deployments and manually authored formations.
3. Record tier, side, seed, result, number of turns, challenge count, and
   whether the player noticed a repeated or clearly poor choice.
4. Do not change several heuristic weights between comparison batches. Change
   one documented behavior, rerun the seeded sweep, and repeat the human set.
5. Keep the observations descriptive. A small sample cannot establish a
   stable strength rating.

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
