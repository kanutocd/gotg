# @kanutocd/gotg-web

WebAssembly client library for Game of the Generals (GotG). The package
contains the generated JavaScript bindings and WebAssembly module.

Package home: [@kanutocd/gotg-web on npm](https://www.npmjs.com/package/@kanutocd/gotg-web).
Rust API crate: [gotg-web on crates.io](https://crates.io/crates/gotg-web).

```js
import init, { WebGame } from "@kanutocd/gotg-web";

await init();
const game = new WebGame();
game.start("white");
const state = JSON.parse(game.state_json());
```

`WebGame` supports local hot-seat play and client-side interaction with a
server-hosted session. It does not open a network connection; the consuming
application handles WebSocket transport. In network mode, the server remains
authoritative and the client receives redacted player views.
The consuming UI should confirm the player's intent before calling
`WebGame::resign`.

## Browser demo integration

The repository's browser demo shows how the generated WebAssembly package is
consumed:

- [`web/index.html`](https://github.com/kanutocd/gotg/blob/main/crates/gotg-web/web/index.html)
  loads the browser UI as an ES module.
- [`web/ui.js`](https://github.com/kanutocd/gotg/blob/main/crates/gotg-web/web/ui.js)
  imports `init` and `WebGame` from `./pkg/gotg_web.js`, awaits `init()`, then
  creates the controller. The generated JavaScript glue loads
  `gotg_web_bg.wasm` from alongside itself.
- The UI reads controller state with `state_json()` and calls methods such as
  `start`, `deploy`, `move_piece`, and `resign` to handle interaction. For
  network play, `ui.js` owns the HTTP and WebSocket connection, forwards events through
  `receive_server()`, and sends messages returned by `take_outgoing()`.
- [`build.sh`](https://github.com/kanutocd/gotg/blob/main/crates/gotg-web/build.sh)
  builds the Wasm module and generates the demo's `web/pkg` bindings and binary.

See the [gotg-web Rust crate](https://docs.rs/gotg-web) for the API and the
[project documentation](https://kanutocd.github.io/gotg/) for gameplay details.
