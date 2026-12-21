# gotg-web

`gotg-web` provides the Rust/Wasm game controller used by the GotG browser
client. Its `WebGame` type is exported to JavaScript with `wasm-bindgen` and
supports local hot-seat play, local practice against intelligence, and
server-hosted sessions.

Published Rust crate: [gotg-web on crates.io](https://crates.io/crates/gotg-web).
Published JavaScript/Wasm package:
[`@kanutocd/gotg-web` on npm](https://www.npmjs.com/package/@kanutocd/gotg-web).

## Build the WebAssembly module

Install the `wasm32-unknown-unknown` Rust target and `wasm-bindgen-cli` matching
the version used by the crate, then run:

```sh
cargo build -p gotg-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir pkg \
  target/wasm32-unknown-unknown/release/gotg_web.wasm
```

The generated JavaScript module initializes the Wasm binary and exposes
`WebGame`:

```js
import init, { WebGame } from "./pkg/gotg_web.js";

await init();
const game = new WebGame();
game.start("white");
const state = JSON.parse(game.state_json());
```

The repository browser demo also offers **Practice against intelligence**.
Choose a side and first player. During any deployment setup, Random and Smart
can fill unplaced pieces and reroll automation-generated placements while
preserving manual and manually moved pieces. Smart level and budget changes,
plus Previous/Next, apply a candidate directly to the editable draft; there is
no separate Accept step. Players can move or remove deployed pieces, then
finalize or discard the draft. In practice mode, the selected Smart tier and
budget also configure the in-game agent. The local agent receives only its own
player view; browser match state exposes only the human's redacted view.

For the repository's complete static demo, use `./crates/gotg-web/build.sh` from
the workspace root. It also refreshes the generated files in `npm/pkg`, which
are ignored by Git and included in the npm package. In network mode the host
JavaScript code owns WebSocket I/O:
send strings returned by `take_outgoing` and deliver server events through
`receive_server`. The server remains authoritative.

The repository browser demo also offers **Watch two agents play**. Choose a
separate policy level for White and Black, a finite decision budget, and which
side moves first. Both armies' ranks are shown in this local demo; the agents
still receive only their own player view and public observations. Use Play,
Pause, Step, and Stop to control the demo. It stops after 500 turns as a
presentation limit, without declaring a game result.

`WebGame::resign` submits a resignation through the local session or network
protocol. The embedding UI is responsible for asking the player to confirm
before calling it; the repository demo shows this confirmation flow.

## Publish the JavaScript package

The generated bindings and `.wasm` file are published together as
[`@kanutocd/gotg-web`](https://www.npmjs.com/package/@kanutocd/gotg-web). Keep
its `npm/package.json` version aligned with the Cargo workspace version before
creating a `v<version>` tag. The `npm-release.yml` workflow builds the package
and publishes it to npm using GitHub Actions Trusted Publishing.

For the first npm release, publish the built package once with npm CLI
authentication, then configure its Trusted Publisher on npmjs.com with GitHub
owner `kanutocd`, repository `gotg`, and workflow filename `npm-release.yml`.
Subsequent tagged releases use OIDC and need no long-lived npm token.

See the generated [API documentation](https://docs.rs/gotg-web).
