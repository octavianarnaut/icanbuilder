# Icon Builder

Rust core (`crates/icon-core`) + Tauri 2 shell (`src-tauri`), plain HTML UI (`ui`).
All geometry is in 24×24 icon units; the 500px canvas just scales it.

Run: `npm install` once, then `npm run dev`.
Test core: `cargo test -p icon-core`.

Browser harness (real core, no Tauri): `cargo run -p icon-core --example dev_server`, then open http://localhost:8790.
Gap examples page: `cargo run -p icon-core --example gallery > gap-examples.html`.
