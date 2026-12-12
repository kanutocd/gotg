# gotg-desktop

`gotg-desktop` is the native egui client for Game of the Generals. It supports
local hot-seat matches and network rooms hosted by `gotg-server`.

Published crate: [gotg-desktop on crates.io](https://crates.io/crates/gotg-desktop).

## Run from the workspace

```sh
cargo run -p gotg-desktop
```

Choose the first player, deploy both armies privately, then select and move
pieces on the board. Drag and drop is supported, with legal destinations
highlighted while dragging.

Use **Offer draw** to propose a draw. **Resign** asks for confirmation before
ending the match.

The setup screen accepts a server URL and room code. At launch, the client also
reads `GOTG_SERVER`, `GOTG_ROOM_CODE`, `GOTG_FIRST_PLAYER`, and `GOTG_MODE`.
Command-line options are provided by the shared client configuration.

When installed from crates.io, run the `gotg-desktop` executable. Piece artwork
is supplied by `gotg-assets` and is licensed under CC BY-SA 4.0; its attribution
file is included with that crate.

```sh
cargo install gotg-desktop
gotg-desktop
```
