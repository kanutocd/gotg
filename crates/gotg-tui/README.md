# gotg-tui

`gotg-tui` is the Ratatui terminal client for Game of the Generals. It supports
local two-player hot-seat play and network rooms hosted by `gotg-server`.

Published crate: [gotg-tui on crates.io](https://crates.io/crates/gotg-tui).

## Run from the workspace

```sh
cargo run -p gotg-tui
```

Choose who moves first, then deploy each army privately. Use the arrow keys and
Enter to navigate; mouse click, drag and drop, and wheel navigation are also
supported. The interface masks the board during player handoffs.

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
