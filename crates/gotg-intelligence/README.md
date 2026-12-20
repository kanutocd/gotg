# gotg-intelligence

Player-safe, reproducible strategy policies for Game of the Generals.

This crate proposes deployments and game actions. It does not implement game
rules or decide whether an action is authoritative. Callers should apply
proposed actions through `gotg-core` or the appropriate session/server path.
Policies receive only their side's `PlayerView` and public observations; they
must not be given a complete `BoardState` or private archive.

The initial `PracticePolicy` is a small heuristic with a finite candidate
budget. Its deployment and move choices are reproducible from an explicit
seed. Its heuristics are not canonical strategy advice or a guarantee of
strength.
