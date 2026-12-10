# gotg-web

`gotg-web` provides the Rust/Wasm game controller used by the GotG browser
client. Its `WebGame` type is exported to JavaScript with `wasm-bindgen` and
supports local hot-seat play plus server-hosted sessions.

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

For the repository's complete static demo, use `./crates/gotg-web/build.sh` from
the workspace root. In network mode the host JavaScript code owns WebSocket I/O:
send strings returned by `take_outgoing` and deliver server events through
`receive_server`. The server remains authoritative.

See the generated [API documentation](https://docs.rs/gotg-web).
