# gotg-assets

`gotg-assets` packages the shared GotG piece artwork and favicon so clients can
include those assets in their own published builds without relying on files
outside a crate archive.

Published crate: [gotg-assets on crates.io](https://crates.io/crates/gotg-assets).

## Add the dependency

```toml
[dependencies]
gotg-assets = "0.3"
```

Use `piece_svg` to retrieve the embedded bytes for a piece artwork filename:

```rust
let svg = gotg_assets::piece_svg("GotG-001W.svg").expect("known piece asset");
```

`board_piece_svg` accepts the same filenames and returns simplified art for
small board squares, with labels drawn as paths:

```rust
let svg = gotg_assets::board_piece_svg("GotG-001W.svg").expect("known piece asset");
```

Unknown filenames return `None`. The favicon is available as
`assets/favicon.ico` in the packaged crate. Piece illustrations are licensed
under CC BY-SA 4.0; review the included [artwork attribution and license](assets/pieces/ATTRIBUTION.md)
and the [board art changes](assets/board/ATTRIBUTION.md) before redistributing or modifying them. The application code is MIT licensed.

See the generated [API documentation](https://docs.rs/gotg-assets).
