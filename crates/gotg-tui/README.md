# gotg-tui

`gotg-tui` is the Ratatui terminal client for Game of the Generals. It supports
local two-player hot-seat play and network rooms hosted by `gotg-server`.

Published crate: [gotg-tui on crates.io](https://crates.io/crates/gotg-tui).

## Run from the workspace

```sh
cargo run -p gotg-tui
```

Choose who moves first, then deploy each army privately. Use the arrow keys and
Enter to navigate; mouse clicks place, select, and move pieces. During a match,
drag and drop and wheel navigation are also supported. Deployment edits stay
in a draft until you press `f` to finalize a
complete army. Select a placed piece and move it to an empty home square with
Enter; `d` removes a selected piece after confirmation. `r` applies or rerolls
Random completion, and `p`/`n` apply Smart completions directly to the draft.
Press `x` to discard the entire draft after confirmation. The interface masks
the board during player handoffs.

## Local intelligence

From the first-player screen, press `i` to practice against intelligence or
`a` to watch two agents play. Practice lets you choose your side, policy level
(`Practice`, `Standard`, or `Strong`), candidate budget, and first player.
During deployment, Smart and Random completion preserve manually placed and
adjusted pieces while filling the rest of the roster. Applying either option
does not start the match; use `f` when the draft is complete and ready.
Board labels prefix ranks with `W:` or `B:` and use white or cyan text to make
ownership easy to distinguish. Hidden opponent ranks remain `??` in practice
and ordinary matches.

In the two-agent demo, `p` starts or pauses playback, `s` advances one turn
while paused, and `x` returns to setup. Both armies' ranks are visible only in
this local demo. Playback stops at a presentation limit without declaring a
game result.

During a match, press `r` and confirm with `y` to resign. Press `d` to offer a
draw; accept or decline a pending offer with `y` or `n`.

## Network play

Start `gotg-server`, then press `n` to create a room or `j` to join. Set
`GOTG_ROOM_CODE` to prefill the room code. `--mode create|join|interactive`
or `GOTG_MODE` selects a startup flow. `--server URL`, `--room CODE`, and
`--first-player white|black` override `GOTG_SERVER`, `GOTG_ROOM_CODE`, and
`GOTG_FIRST_PLAYER` respectively.

When installed from crates.io, run the `gotg-tui` executable. See the project
README for server setup and the generated [API docs](https://docs.rs/gotg-tui).

```sh
cargo install gotg-tui
gotg-tui
```
