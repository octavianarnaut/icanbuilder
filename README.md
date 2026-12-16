# Icon Builder

Rust core (`crates/icon-core`) + Tauri 2 shell (`src-tauri`), plain HTML UI (`ui`).

Run: `npm install` once, then `npm run dev`.
App: `npx tauri build --bundles app`, then copy `target/release/bundle/macos/Icon Builder.app` to ~/Applications.
Families are `.iconfamily` files (JSON); every change is saved to disk. Before the first Save as, work goes to `autosave.iconfamily` in ~/Library/Application Support/com.octavian.iconbuilder.
Test core: `cargo test -p icon-core`.

Browser harness (real core, no Tauri): `cargo run -p icon-core --example dev_server`, then open http://localhost:8790.
Every source plus the sample family on one page: `cargo run -p icon-core --example gallery > gap-examples.html`.

## Model

- **Recipe (node editor, bottom).** Input nodes pick a drawing (primitives and symbols).
  Subtract (base + cutter, with a gap) and Union combine two shapes. Each wire into an
  Output node is one canvas on the board. Change a node and every canvas using it updates.
- **Placement (board, top).** Nodes never move or size anything. Position and size are
  per-canvas tweaks, stored relative to the canvas and keyed by node, so they survive
  swapping a node's SVG and changing the canvas size.
- **Family settings (right panel).** Canvas size, stroke, corner radius, caps, joins, color.

All UI commands go through one entry point, `icon_core::api::App::call`, with undo history.
The project autosaves to the webview's local storage.
