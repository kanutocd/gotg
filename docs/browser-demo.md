---
title: Browser demo
description: Play local hot-seat Game of the Generals in a browser.
---

# Browser demo

The browser client can be hosted as a static site. Its **Local hot-seat** mode
runs entirely in the browser and does not need a game server.
The reusable Rust/Wasm API is on
[crates.io](https://crates.io/crates/gotg-web), and the generated JavaScript
bindings and Wasm package are on
[npm](https://www.npmjs.com/package/@kanutocd/gotg-web).

When this documentation site is published with the demo files, open the
[Game of the Generals demo](demo/web "Opens in another tab"){:target="_blank" rel="noopener"}. For local use, build and serve the client
from the repository:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
crates/gotg-web/build.sh
python3 -m http.server 8000 --directory crates/gotg-web/web
```

Then open <http://127.0.0.1:8000> and choose **Local hot-seat**. Deploy by
clicking empty squares in your home rows; use **Randomize remaining pieces** to
fill the rest of your army automatically. During play, select and click a
destination, or drag a visible piece to a highlighted adjacent square.

The browser covers the board during player handoffs. Keep the device private
until the next player selects **Ready**.

## Hosting on GitHub Pages

The client uses relative asset paths, so it can be served from a GitHub Pages
project site. Build the WebAssembly package, copy the browser client into the
site's published files, and deploy the result through GitHub Actions. Place the
client files under `site/demo/` to make it available at `/demo/web`.

GitHub Pages hosts static files only. Its demo supports local hot-seat play;
creating and joining online rooms still requires a separately hosted
`gotg-server` with browser CORS configured for the Pages origin. See
[Online play and operations](operations.md).

Piece illustrations are by Mliu92 under CC BY-SA 4.0. Read the project's
[artwork attribution and license](https://github.com/kanutocd/gotg/blob/main/crates/gotg-assets/assets/pieces/ATTRIBUTION.md).
