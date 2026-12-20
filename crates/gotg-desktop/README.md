# gotg-desktop

`gotg-desktop` is the native egui client for Game of the Generals. It supports
local hot-seat matches, local practice against the Practice intelligence, a
two-agent spectator demo, and network rooms hosted by `gotg-server`.

Published crate: [gotg-desktop on crates.io](https://crates.io/crates/gotg-desktop).

## Run from the workspace

```sh
cargo run -p gotg-desktop
```

Choose the first player, deploy both armies privately, then select and move
pieces on the board. Drag and drop is supported, with legal destinations
highlighted while dragging.

Choose **Play against Practice intelligence** to deploy for either side. You
can manually place pieces, preview a smart deployment, accept it, or request
another candidate. Quick, Balanced, and Thorough change the finite candidate
search budget; they are not skill ratings. The agent's formation is generated
privately. **Watch two agents play** opens a rank-masked spectator view with
step, play, pause, and stop controls. Autoplay stops at a 500-step presentation
limit without declaring a game result.

In hot-seat or network play, use **Offer draw** to propose a draw. **Resign**
asks for confirmation before ending the match. Draw offers are not part of the
current Practice policy.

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
