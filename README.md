# Voronia

[![CI](https://github.com/hanserlodev/voronia/actions/workflows/ci.yml/badge.svg)](https://github.com/hanserlodev/voronia/actions/workflows/ci.yml)

*A native, GPU-accelerated engine for generating and editing fantasy worlds — written in Rust, rendered with wgpu.*

Voronia is a from-scratch reimplementation of the procedural pipeline behind [Azgaar's Fantasy Map Generator](https://github.com/Azgaar/fantasy-map-generator), built as a native desktop application instead of a web app. It imports existing `.map` files produced by Azgaar, regenerates the underlying geometry bit-for-bit so that every per-cell attribute lands on the exact right cell, and renders them at high framerates — on its way to reproducing and extending the full procedural pipeline natively.

## Status

Development version: **0.5.0**. See [`CHANGELOG.md`](CHANGELOG.md). The master plan — roadmap, data model, architectural decisions — lives in [`docs/plans/master-plan.md`](docs/plans/master-plan.md).

**Completed milestones** (roadmap §22):

- **Phases 0–5**: Azgaar source research, bit-exact grid/Voronoi/`reGraph` regeneration (`Sorvik` 1.138.0 fixture), winit + wgpu viewer, full FMG layer rendering, `.vorn` binary format + autosave, PNG/SVG export.
- **Phase 6 — Interactive editing & FMG tools**:
  - **25+ floating overviews & editors** organized in `Tools`: States (with merge), Provinces, Cultures, Religions, Burgs (full MFCG flags), Diplomacy, Rivers, Biomes, Lakes, Routes, Goods, Markets, Production, Trade Deals, Compare Prices, Production Chains, Trade Shipment Details (right-click animated markers), Heightmap Editor (10 procedural stamps + 14 templates + real `reGraph` in *Keep Countries* / *Regenerate All* modes), Markers, Notes, Zones, Namesbases (live Markov generator), Charts, Minimap, Elevation Profile, Temperature Graph, World Configurator (latitude/winds/precipitation + live climate/biome recalculation), and Submap/Transform.
  - **Multi-layer canvas brushes & creators** (`Shift + Click`): Raise/Lower/Smooth/Flatten terrain, State/Culture/Religion/Province/Biome/Zone paint brushes with live radius ring, point-by-point `+River`, `+Route`, and `Ruler` with live polyline preview.
  - **Incremental GPU layer updates (`DirtyFlags`)**: canvas brush strokes update only affected GPU buffers in place without tearing down the renderer, with 20-step snapshot undo/redo (`Ctrl+Z`/`Ctrl+Y`).
  - **Workbench UI & native OS dialogs**: collapsible inspector drawer, top command bar, no-argument startup with a two-column Start Sheet, and native file pickers (`rfd` / `xdg-portal`) for Open, Save As, and Export.
- **Phase 7 — Native procedural generation**: `vor --generate` (or the GUI **New** / Start Sheet) builds complete deterministic worlds from a seed — heightmap (14 templates), features, climate, biomes, hydrology, cultures, states, provinces, religions, burgs, 43 namebases, routes (Urquhart + Dijkstra), 71 goods, markets, production, and animated trade deals.

See [`docs/state.md`](docs/state.md) for the complete feature matrix and known gaps, and [`docs/architecture.md`](docs/architecture.md) for the code map.

**Next up (Part B / v1.0.0)**: Coats of Arms / Emblems generator, interactive Military & Diplomacy simulation, Full JSON export compatible with Azgaar, and desktop packaging (AppImage/Flatpak).

## Why

- **Native performance**: GPU-accelerated pan/zoom designed for maps of hundreds of thousands of cells (target: 100k cells at 60 FPS).
- **Bit-exact `.map` import**: regenerate Azgaar's grid + Voronoi topology deterministically from the seed embedded in a `.map` file, so all per-cell attributes line up with the correct geometry. No silent data loss.
- **Editing**: entity inspector, rename/recolor, layer toggles, undo/redo today — with terrain brushes, manual borders and the river editor on the roadmap (Phase 6).
- **Beyond Azgaar**: no practical cell-count ceiling, optional spherical projection, batch/headless generation via CLI, and native procedural generation instead of a web app.

## Building & running

Requires a Rust toolchain (stable). The workspace builds with a single command:

```sh
cargo build --workspace
```

Run the desktop app directly (opens the Start Sheet over a generated showcase world — no `.map` required):

```sh
cargo run --release -p vor-cli
```

Or open an existing Azgaar `.map` / Voronia `.vorn` file directly:

```sh
cargo run --release -p vor-cli -- crates/vor-import/tests/reference/Sorvik-2026-07-24-23-39.map
```

Generate a brand-new world natively (no `.map` needed) and open it:

```sh
cargo run -p vor-cli -- --generate --seed 42 --cells 10000
# headless exports:
cargo run -p vor-cli -- --generate --seed 42 --export-vorn
cargo run -p vor-cli -- --generate --seed 42 --export-svg
```

`.vorn` files can also be opened directly (`vor generated-42.vorn`). In the GUI, the
**New** button opens the native generation dialog (seed, size, cells, heightmap
template).

For smooth pan/zoom build in release mode (debug is ~3× slower); on weak GPUs set
`VOR_MSAA=1` to disable 4× MSAA:

```sh
cargo run --release -p vor-cli -- --generate --seed 42
VOR_MSAA=1 cargo run --release -p vor-cli -- --generate --seed 42
```

Run the test suite (includes the bit-exact handshake tests against the real Azgaar map):

```sh
cargo test --workspace
```

## Architecture

```
crates/
├── vor-core/     World Data Model (pure data, no logic, no render)
├── vor-import/   Azgaar .map parser + bit-exact geometry regeneration
├── vor-format/   .vorn native serialization
├── vor-sim/      Procedural simulation engine (hydrology + states/provinces/cultures/religions)
├── vor-render/   wgpu pipeline, layers, camera (never mutates world data)
├── vor-edit/     Edit commands (the only other mutator of world data)
├── vor-app/      Desktop application: winit + egui + orchestration
└── vor-cli/      Headless tools + the `vor` binary
```

Hard rule: `vor-render` never depends on `vor-import`, and nothing depends upward from `vor-app`.

## Tech stack

Rust · wgpu · winit · egui · glam · lyon · glyphon · rfd (`xdg-portal`) · rand + rand_pcg · serde · bincode · flate2 · image · tracing · anyhow/thiserror. The Delaunay/Voronoi geometry is a bit-exact port of `delaunator@5.1.0` and Azgaar's `Voronoi` class, not the upstream crates (bit-exactness requires an exact replica — see `docs/phases/phase-0-research.md`).

## Compatibility with Azgaar

Voronia imports the **legacy `.map` format** (the in-app binary text format, slot-by-slot) generated by Azgaar and reconstructs the exact geometry so that imported attributes (biome, culture, state, burg, ...) land on the right cells. The Full JSON export (`export-json.ts`) is **deferred** to a later phase. The reference Azgaar checkout used during Phase 0 was:

- Repo: https://github.com/Azgaar/fantasy-map-generator
- Commit: `51d8e3e487a28995aac2304af57ad1ac4fbe3789` (2026-07-21, version 1.138.0)

No line of Azgaar's source code is copied; only algorithms and data invariants are reproduced. The test fixture `Sorvik-2026-07-24-23-39.map` (Azgaar 1.138.0) lives in `crates/vor-import/tests/reference/` under the same MIT license.

## Credits and inspirations

Voronia would not exist without these prior works. All credit for the procedural generation concepts belongs to them; Voronia only ports and reorganizes the ideas into a native engine.

- **Azgaar (Max Haniyeu)** — *Fantasy Map Generator*, the direct inspiration and reference implementation for this project. https://github.com/Azgaar/fantasy-map-generator
- **Martin O'Leary** — *Generating fantasy maps*: https://mewo2.com/notes/terrain
- **Amit Patel** — *Polygonal Map Generation for Games*: http://www-cs-students.stanford.edu/~amitp/game-programming/polygon-map-generation
- **Scott Turner** — *Here Dragons Abound*: https://heredragonsabound.blogspot.com

## License

MIT — see [`LICENSE`](LICENSE).
