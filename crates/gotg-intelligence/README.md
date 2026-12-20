# gotg-intelligence

Player-safe, reproducible strategy policies for Game of the Generals.

This crate proposes deployments and game actions. It does not implement game
rules or decide whether an action is authoritative. Callers should apply
proposed actions through `gotg-core` or the appropriate session/server path.
Policies receive only their side's `PlayerView` and public observations; they
must not be given a complete `BoardState` or private archive.

`PracticePolicy` offers three explicit presets through
`PracticePolicy::with_level`: `Practice`, `Standard`, and `Strong`. Every
preset uses the same `CandidateBudget` cap and the same permitted information:
the player's `PlayerView`, that player's own deployment input, and public
challenge observations. The budget caps generated candidates and Strong scans
at most that many recent observations. The policies are reproducible from an
explicit seed.

- `Practice` favors back-row/corner Flag placement and a nearby Private; moves
  favor forward progress and give a small challenge bonus.
- `Standard` adds adjacent Spy protection, officer row coverage, modest
  rank-aware movement, and discourages routine forward Flag moves.
- `Strong` increases formation coverage, spreads senior officers across files,
  and adjusts challenge appetite from the player's public challenge outcomes.

These profiles are transparent heuristics for calibration, not canonical
strategy advice or a guarantee of strength. They only propose actions and
placements; core validation and transitions remain authoritative.

For local agent-versus-agent play, `AutoplayMatch::frame()` remains a
rank-masked spectator frame. The desktop demo uses `demo_display_frame()` to
show both armies' piece artwork and ranks. Keep this full-rank frame in the
local display path; neither policy receives it, and it must not be sent to a
network client.
