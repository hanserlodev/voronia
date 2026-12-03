# Voronia — Architecture & code map

> Last updated: 2 December 2026. Companion documents: [`state.md`](state.md)
> (current functional status) and [`plans/master-plan.md`](plans/master-plan.md)
> (reference architecture and roadmap).

This document explains **how the code is organised today**: crates, modules,
data flow and invariants. It is the map you want before touching a file.

---

## 1. Crate graph

```
                    ┌───────────┐
                    │ vor-core  │  pure World Data Model
                    └─────┬─────┘
        ┌───────────┬─────┼─────────┬───────────┐
        │           │     │         │           │
   vor-import   vor-format │     vor-sim     vor-render
        │           │       │         │           │
        └───────────┴───────┴────┬────┴───────────┘
                                 │
                             vor-edit
                                 │
                             vor-app ──► vor-cli
```

| Crate | Depends on | Responsibility |
|---|---|---|
| `vor-core` | — | Data model only: `World`, `Grid`/`Pack` (SoA), entities, settings, coordinates, features, Voronoi geometry. No algorithms, no I/O. |
| `vor-import` | `vor-core` | Azgaar `.map` parser + **bit-exact geometry regeneration** (`place_points`, Delaunay, Voronoi, `reGraph`). Also exposes `geometry::build_grid` for native generation. |
| `vor-format` | `vor-core` | `.vorn` binary format (bincode v1 + versioned header) and save/load. |
| `vor-sim` | `vor-core` | All procedural generation: heightmap, features, climate, biomes, rivers, cultures, states, provinces, religions, burgs, names, routes, goods, markets/production/trade. |
| `vor-render` | `vor-core` | wgpu renderer, camera, layer meshes, text, overlays, trade animation. **Reads** the world, never mutates it. |
| `vor-edit` | `vor-core` | Direct edit commands (rename/recolor/population) and `EditBuffer`. App-level undo/redo lives in `vor-app`. |
| `vor-app` | all of the above | winit + egui application, orchestration, native-generation assembly, CLI entry point, PNG/SVG export. |
| `vor-cli` | `vor-app` | Thin binary that calls `vor_app::run_cli()`. |

Hard rules (also in `AGENTS.md`):

- `vor-core` never depends on another workspace crate.
- `vor-render` never depends on `vor-import` and never writes to the model.
- Only `vor-sim` / `vor-edit` mutate the model; `vor-app` orchestrates.
- No crate depends “upward” on `vor-app`.

---

## 2. The data model (`vor-core`)

| Module | Contents |
|---|---|
| `world.rs` | `World` root: `header`, `settings`, `coordinates`, `grid`, `pack`, catalogs (`biomes`, `cultures`, `states`, `burgs`, `religions`, `provinces`, `rivers`, `routes`, `zones`, `markers`, `namebases`, `goods`, `markets`, `deals`). |
| `grid.rs` / `cells.rs` | `Grid` (jittered points, border, Voronoi vertices) and `GridCells`/`PackCells` in **Structure-of-Arrays** (`Vec<u8>`, `Vec<u16>`, …). |
| `pack.rs` | `Pack` mesh after `reGraph`: points, adjacency, `grid_id` mapping, features. |
| `voronoi.rs` | `VoronoiVertices`: vertex positions (integer-truncated circumcenters), adjacent cells/vertices, per-cell ring + neighbours + border flags. |
| `feature.rs` | `Feature` (ocean/island/lake), land/lake groups, shoreline, lake height/outlet data. |
| `entities/*` | Typed entities: `Biome`, `Burg`, `Culture`, `State`, `Province`, `Religion`, `River`, `Route`, `Good`, `Market`, `Deal`, `Marker`, `Zone`, `NameBase`, `Measurer`, `Ice`, `Note`, `CoatOfArms`. |
| `settings.rs` / `coordinates.rs` | `.map` header/settings and geographic projection. |

Important: **geometry is not persisted**. `Grid`/`Pack` are rebuilt from the seed
(import) or generated (native); only attributes are serialized.

---

## 3. Import pipeline (`vor-import`)

```
raw::parse(bytes)                 → RawMap (47+ pipe/JSON slots)
  header/settings/coordinates     → MapHeader/Settings/MapCoordinates
  place_points(width,height,cells,seed)   [bit-exact jittered grid]
  Delaunay.from(all_points)               [bit-exact triangulation]
  calculate_voronoi(...)                  [bit-exact Voronoi]
  parse grid slots [7]-[11]               → GridCells
  re_graph(...)                           → Pack + f64 points
  parse pack slots [16]-[44]              → PackCells + catalogs
```

Key modules:

- `geometry/mod.rs` — `place_points`, `build_grid` (native grids).
- `geometry/delaunay.rs` — from-scratch Delaunator port.
- `geometry/voronoi.rs` — circumcenters, cell rings/neighbours/border.
- `regraph.rs` — `reGraph`: drops deep ocean, adds coastal midpoints, rebuilds Voronoi.
- `mapfile/*` — raw slot parsing, catalogs, header, cells.
- `prng/alea.rs`, `numbers/` — bit-exact PRNG and JS rounding.

Validation: `crates/vor-import/tests/` compares against the real `Sorvik` fixture
(10000 points, 7268 pack cells, all catalog counts).

---

## 4. Native generation pipeline (`vor-sim` + `vor-app`)

Entry point: `vor-app::worldgen::generate_world(NewMapRequest)`.

```
vor_import::geometry::build_grid(w, h, cells, seed)
        │
        ▼
vor_sim::worldgen::prepare_grid(grid, template, climate, seed)
   heightmap::HeightmapGenerator.from_template   (14 FMG templates)
   features::markup_grid                          (ocean/lake/island + water type)
   climate::calculate_temperatures
   climate::generate_precipitation
        │
        ▼
vor_import::regraph::re_graph(...)
        │
        ▼
vor_sim::worldgen::populate(pack, grid, seed, options, names)
   features::markup_pack (+ perimeters, shorelines)
   river::RiverGenerator.generate
   biomes::default_biomes / define_biomes
   goods::place_bonus_goods
   burgs::rank_cells
   cultures::generate_cultures + names
   burgs::generate_burgs
   states::generate_states
   religions::generate_religions
   provinces::generate_provinces
   assign_ports / specify_burgs
   markets::generate_economy (worker loop + deals)
   poles, rename states/provinces/religions/rivers, feature groups
        │
        ▼
vor_app::worldgen::add_routes  (Urquhart graph from Delaunay + vor-sim pathfinding)
        │
        ▼
World { header, settings, coordinates, grid, pack, catalogs }
```

### `vor-sim` module map

| Module | What it ports / does |
|---|---|
| `rng.rs` | `Alea` + FMG probability helpers (`rand`, `P`, `getNumberInRange`, `gauss`, `rn`). |
| `heightmap.rs` | `HeightmapGenerator`: 10 tools, 14 templates, exact RNG order/truncation. |
| `features.rs` | `markupGrid`, `markupPack`, `defineGroups`, perimeters, lake shorelines. |
| `climate.rs` | `calculateTemperatures`, `generatePrecipitation`. |
| `biomes.rs` | 13-biome catalog + moisture × temperature matrix. |
| `river/*` | Hydrology, depressions, lakes, flux, width, meander, confluences. |
| `cultures.rs` / `states.rs` / `provinces.rs` / `religions.rs` | FMG-style seeded expansion with FlatQueue costs. |
| `burgs.rs` | `rankCells`, capital/town placement, `specify` (population/group). |
| `namegen.rs` + `namebases_data.rs` | 43 Azgaar namebases + Markov chain + state suffixes. |
| `goods.rs` + `goods_data.rs` | 71-good catalog, distribution DSL evaluator, bonus placement. |
| `markets.rs` | Market centres/territories, prices, worker-loop production, burg↔market and global deals. |
| `routes.rs` | Dijkstra land/water costs, river navigation, route geometry, `cells.routes`. |
| `queue.rs` | `MinQueue<T>` binary heap for Dijkstra expansions. |
| `worldgen.rs` | Orchestration of the pack stage + names/poles/ports. |
| `lib.rs` | Module wiring + legacy unit tests. |

### Determinism model

- Geometry: `Alea(seed)` identical to Azgaar.
- Heightmap/climate/features: same `Alea` stream, same truncation points → same map.
- Human geography/economy: `Pcg64Mcg` seeded from a stable FNV-style hash of
  `(seed, stage)`; Voronia chooses reproducibility where FMG uses unseeded
  `Math.random`.

---

## 5. Rendering (`vor-render`)

`Renderer` owns the surface, pipelines and a list of layer buffers. The app adds
meshes and calls `draw_layer` / `draw_line_layer` following `LayerFlags::draw_sequence`.

### Fixed layer order (FMG `#viewbox` parity)

```
0  landmass (fractal landmass ∪ land cells, stamps stencil)
1  #terrs (heightmap bands)
2  #lakes
3  #biomes
4  #rivers (land-stencil masked)
5  #terrain (relief icons overlay)
6  #relig   7 #cults   8 #states   9 #provs   10 #zones
11 #borders(state) 12 #borders(province) 13 #borders(culture)
14 #temperature
15 #ice
16 #prec   17 #population   18 #icons (burgs)
```
Dynamic layers (registered after the fixed block): cells/grid/coordinates lines,
ocean bathymetry/pattern, goods cells/icons, market fill/border/centre, routes,
ice strokes, compass, markers, rulers, trade animation.

### Notable render modules

| Module | Role |
|---|---|
| `renderer.rs` | wgpu device/pipelines, layer buffers, `write_layer_vertices` for per-frame animation, MSAA (`VOR_MSAA`). |
| `layers.rs` | `LayerFlags`, fixed indices, draw sequence, presets. |
| `heightmap.rs` | Height colour ramps + filled isoline bands. |
| `isoline.rs` | Common `connectVertices` / `getIsolines` engine, halos, water gaps. |
| `coastline*.rs` | Bit-exact `simplify` → `clipPoly` → `fractalize` → Catmull-Rom. |
| `river.rs` | Meander + FMG bank construction (flux per cell) + Catmull-Rom banks. |
| `state_labels.rs` | Curved state labels (ray casting, tangents, zoom buckets). |
| `goods.rs` / `market.rs` / `trade.rs` | Economy layers. |
| `trade_animation.rs` | Batched deal paths, two-state Dijkstra, 30 animated wagon/ship markers. |
| `text.rs` | glyphon GPU text system. |

---

## 6. Editing & undo

- `vor-edit` applies direct mutations to `World` (rename/recolor/population/etc.).
- The app sets `dirty` when an edit happens. At the end of the frame it requests a
  **full GPU-state rebuild** (`App::reload_state`) preserving camera, layer flags
  and selected tab. This is intentional: it guarantees every mesh/label refreshes.
- **Undo/redo** is snapshot-based in `vor-app` (`Vec<World>`, 20 steps,
  `Ctrl+Z`/`Ctrl+Y`, Tools buttons). New map resets the history.
- `vor-edit::EditBuffer` holds the in-progress field values for the Info tab.

---

## 7. Formats & entry points

- **Input**: Azgaar `.map` (legacy pipe/JSON slots) and `.vorn`.
- **Native format**: `.vorn` (bincode v1, magic + `VORN_FORMAT_VERSION`, metadata with
  project version and cell counts).
- **Exports**: PNG (offscreen render), SVG (vector map incl. routes/markets),
  `.vorn`.
- **CLI** (`vor-cli` → `vor_app::run_cli`):
  - `vor <file.map|file.vorn>`
  - `vor --generate [--seed S] [--width N] [--height N] [--cells N] [--template NAME]`
  - `--export-vorn`, `--export-svg`
  - env: `RUST_LOG`, `VOR_MSAA=1`.

---

## 8. Testing strategy

- **Import parity**: real `Sorvik` `.map` fixture; handshake for points, pack cells,
  feature ids, catalog references.
- **Generators**: seeded determinism tests per module; all 14 heightmap templates
  generate renderable worlds; end-to-end world generation test checks cultures,
  states, burgs, routes, markets, landmass mesh and trade animation.
- **Render**: mesh smoke tests, GPU smoke test that self-skips without an adapter.
- **CI**: `fmt --check`, `clippy -D warnings` (+ `unwrap/expect/panic` denied in
  library code), `test --workspace --locked`, `cargo audit`, `cargo deny`, gitleaks.
