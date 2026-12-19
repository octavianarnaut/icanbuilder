# Icon Builder

Rust core (`crates/icon-core`) + Tauri 2 shell (`src-tauri`), plain HTML UI (`ui`).

Run: `npm install` once, then `npm run dev`.
App: `npx tauri build --bundles app`, then copy `target/release/bundle/macos/Icon Builder.app` to ~/Applications.
Families are `.iconfamily` files (JSON); every change is saved to disk. Before the first Save as, work goes to `autosave.iconfamily` in ~/Library/Application Support/com.octavian.iconbuilder.
Test core: `cargo test -p icon-core`.

Browser harness (real core, no Tauri): `cargo run -p icon-core --example dev_server`, then open http://localhost:8790.
Every source plus the sample family on one page: `cargo run -p icon-core --example gallery > gap-examples.html`.

## Model (canvas first)

- **Files.** Local `.iconfamily` files in the app's `files` folder (~/Library/Application Support/com.octavian.iconbuilder/files).
  Browse, create, rename, duplicate and delete them from the Files view (⌘O). Every change is saved.
- **Canvases.** A new file is an empty artboard. Press F and click to place a canvas (or + in the sidebar).
- **Drawing.** Toolbar: Move (V), Canvas (F), Rectangle (R), Line (L), Ellipse (O), Polygon (Y), Pen (P).
  Stroke, corner radius, caps, joins and color come from the family settings (right panel).
- **Nodes.** Every drawn shape is its own unconnected node in the node editor (bottom, active canvas only).
  Three operation nodes, each with its mode inside: **Boolean** (Subtract with a gap, or Union), **Cloner** (Linear, Grid, Radial, optional "Hide behind") and **Isometric** (Top, Left, Right). Select shapes and right-click → Boolean, Cloner or Isometric. **Group** (⌘G, ⇧⌘G to ungroup) bundles shapes so the nodes they feed treat them as one; click selects the group, double-click enters it, and the node editor folds its members away until you press Show.
  Modifiers: Cloner (row, grid, radial; optional "hide behind" occlusion) and Isometric (top / left / right face).
  Whatever doesn't feed another node is drawn on its canvas.
- **Assets.** Right-click a shape or a whole boolean → Save as asset. The Assets tab (left sidebar) lists them;
  drag one onto a canvas to place a copy.

All UI commands go through `icon_core::store::Workspace::call` (files) and `icon_core::api::App::call` (editing, with undo).
