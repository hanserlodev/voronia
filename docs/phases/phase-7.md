# Phase 7 — Native procedural generation engine

> Creation date: Dec 2, 2026
> Closing date: (in progress)
> Status: in progress — geography, climate, biomes, cultures, states, burgs, religions and provinces generate natively; routes/economy pending.

## 1. Reference

- Azgaar FMG `v1.138.0`, commit `51d8e3e` (local checkout), source of `src/generators/*` and `public/main.js`.
- Fixture for import parity unchanged: `crates/vor-import/tests/reference/Sorvik-2026-07-24-23-39.map`.

## 2. What was built in this session

The app could previously only **import** already-generated Azgaar maps. This session
adds a native generation pipeline, wired into:

- **GUI**: `New Map` modal (seed, width, height, cells, template) → generates and
  rebuilds the viewer state in place.
- **CLI**: `vor --generate [--seed S] [--width N] [--height N] [--cells N]
  [--template NAME] [--export-vorn|--export-svg]`.
- **`.vorn` loading**: `vor <file>.vorn` now opens directly (previously `.map` only).

## 3. Pipeline (mirrors FMG `generate()` order)

```text
place_points (bit-exact, vor-import)
  → Delaunay + Voronoi (bit-exact)
  → HeightmapGenerator.fromTemplate          [vor-sim::heightmap]
  → Features.markupGrid                     [vor-sim::features]
  → calculateTemperatures                   [vor-sim::climate]
  → generatePrecipitation                   [vor-sim::climate]
  → reGraph                                  [vor-import]
  → Features.markupPack (+ perimeters)      [vor-sim::features]
  → Rivers.generate                          [vor-sim::river]
  → Biomes.define                            [vor-sim::biomes]
  → rankCells                                [vor-sim::burgs]
  → Cultures.generate/expand                 [vor-sim::cultures]
  → Burgs.generate                           [vor-sim::burgs]
  → States.generate                          [vor-sim::states]
  → Religions.generate                       [vor-sim::religions]
  → Provinces.generate                       [vor-sim::provinces]
  → Burgs.specify + names + feature groups   [vor-sim::worldgen]
```

## 4. Modules

### `vor-sim`

| Module | Ported from | Notes |
|---|---|---|
| `rng.rs` | `alea@1.0.1`, `probabilityUtils.ts`, `numberUtils.ts` | `Alea`, `rand`, `P`, `getNumberInRange`, `getPointInRange`, `findGridCell`, `rn`, `gauss` (d3 polar method). |
| `heightmap.rs` | `heightmap-generator.ts`, `heightmap-templates.ts` | All 10 tools + 14 templates; same PRNG order and `Uint8Array` truncation. |
| `features.rs` | `features.ts` | `markupGrid`, `markupPack`, `defineGroups`, perimeter `connectVertices`, lake shorelines/heights. |
| `climate.rs` | `main.js:945-1150` | Temperature latitude/tropics/altitude model; precipitation winds + latitude bands + orographic lift. |
| `biomes.rs` | `biomes.ts` | Default 13-biome catalog, habitability/cost, moisture × temperature matrix, wetlands. |
| `namegen.rs` + `namebases_data.rs` | `names-generator.ts` | 43 namebases, pseudo-syllable Markov chain, short/state suffix rules. |
| `burgs.rs` | `rankCells` + `burgs-generator.ts` | Cell suitability/population, capitals and towns with deterministic spacing, `specify` population/group. |
| `worldgen.rs` | orchestration | `prepare_grid` (grid stage) + `populate` (pack stage) + names/poles/namebase catalog. |

### `vor-import`

- `geometry::build_grid(width, height, cells, seed)` — public helper that runs
  `place_points` → Delaunay → Voronoi and returns a `Grid` + `Voronoi`, sharing the
  same bit-exact primitives as the `.map` loader.

### `vor-app`

- `worldgen.rs` — assembles a complete `World` (header/settings/coordinates/grid/pack
  + catalogs), validates it, and builds the fractal landmass mesh.
- `New Map` modal and in-place viewer rebuild (`App::start_new_map`).
- SVG export no longer fills deep-ocean pack cells (avoids degenerate slivers) and
  only draws state borders between land cells.

## 4b. Routes and economy (same session, second block)

### Routes
- `vor-sim::routes` — port of `routes-generator.ts`: Dijkstra (`MinQueue`) with
  FMG's `getLandPathCost`/`getWaterPathCost`, river-edge restrictions,
  navigability (`flux >= 100`), sea temperature gate and the sharp-angle
  relaxation from `getPoints`.
- The Urquhart connection graph (Delaunay minus each triangle's longest edge) is
  computed in `vor-app::worldgen` because `vor-sim` cannot depend on
  `vor-import`'s triangulator. Capitals → roads, all burgs → trails, ports →
  sea routes. `cells.routes` is filled with the bidirectional adjacency map.

### Goods and economy
- `vor-sim::goods` — 71-good catalog extracted verbatim from FMG `GOODS_DATA`
  (`goods_data.rs`), a recursive-descent evaluator for the distribution DSL
  (`biome`, `elevation`, `habitability`, `shore`, `type`, `river`, `random`,
  `nth`, `min/maxHeight`, `min/maxTemp`, `minHabitability`) and
  `Goods.generate` bonus placement with the same resource caps.
- `vor-sim::markets` — market centers (population/capital/port score + spacing),
  territory expansion with FMG costs (water/island/state), rural production
  (biome output × population × multipliers), price initialization
  (demand/supply ratio, ingredient cost), a **worker-loop production planner**
  (demand targets, demand coverage, recipe selection by projected gain, market
  buys/sells, burg treasury/product) and trade deals (burg↔market + global
  market↔market surplus/deficit with distance/transport profit).
- `Burg.production`, `Market.goods` (stock/price) and `World.deals` are populated
  with the same shapes the renderers consume.

### Trade animation
- `vor-render::trade_animation` — port of `trade-animation.ts`: deal batches
  (market → market), two-state Dijkstra over `cells.routes` (water 1 / land 5 /
  switch 20), per-batch route paths and 30 concurrent markers moving along the
  stored route geometry. Frame-based: the layer is allocated once and its vertex
  buffer is rewritten each frame (`Renderer::write_layer_vertices`).

### Wiring
- `worldgen::populate` now: biomes → goods placement → ranking → cultures →
  burgs → states → ports → burg populations → markets/production/trade →
  religions/provinces.
- `generate_world` adds routes after the `World` is assembled.
- CLI log reports goods/markets/deals and route counts.

## 5. Determinism

Every generator receives an explicit seed. `vor-sim::heightmap`, `climate` and
`features` reproduce Azgaar's `Math.random = Alea(seed)` stream, so the same
seed + template should reproduce the heightmap. The human-geography generators use
`Pcg64Mcg` seeded from a stable hash of `(seed, stage)` because FMG itself uses
unseeded `Math.random` there; Voronia prioritizes reproducible worlds (project
convention).

## 6. Tests added

| File | Test | Validates |
|---|---|---|
| `vor-sim/src/rng.rs` | 4 | Alea determinism, JS rounding, range parsing, grid-cell lookup. |
| `vor-sim/src/heightmap.rs` | 3 | Template determinism, seed sensitivity, mask behavior. |
| `vor-sim/src/features.rs` | 1 | Land/water feature splitting. |
| `vor-sim/src/climate.rs` | 2 | Equator warmer than poles; precipitation determinism. |
| `vor-sim/src/biomes.rs` | 2 | Default catalog size/thresholds. |
| `vor-sim/src/namegen.rs` | 2 | All 43 chains build; names deterministic/capitalized. |
| `vor-sim/src/burgs.rs` | 1 | Median helper. |
| `vor-sim/src/worldgen.rs` | 2 | Option randomization; namebase catalog. |
| `vor-app/src/worldgen.rs` | 1 | End-to-end: coherent world, deterministic, renderable landmass mesh (burgs on land, named, perimeters present). |

Workspace totals after the session: all tests green (29 `vor-sim` lib tests plus the existing `vor-app` integration suites and the new end-to-end `worldgen` test).

## 6b. River rendering fix (post-session)

- `getOffset` used `(flux/500)^0.7`; FMG uses `flux^0.7 / 500`. The same bug was
  in `getSourceWidth`. Fixed in `vor-sim::river::width` and the render copy.
- The renderer smoothed the centreline and then built banks, while FMG builds
  banks from the meandered points (with the real per-cell flux, cumulative max)
  and *then* applies Catmull-Rom to each bank. Fixed by passing
  `pack.cells.flux` into `build_river_mesh` and restructuring the geometry.
- Native rivers now get generated names (culture namebase) and real lengths.

## 6c. Editing foundation

- Edits now trigger a **full GPU-state rebuild** (`App::reload_state`) preserving
  camera, layer flags and selected tab, so rename/color edits are actually
  visible instead of only flipping a dirty flag.
- **Undo/redo** via snapshots (`Ctrl+Z` / `Ctrl+Y`, 20 steps) and buttons in the
  Tools tab. New map resets history.
- `VOR_MSAA=1` disables 4× MSAA for weak GPUs; use `--release` for interactive
  performance (debug is ~3× slower).

## 7. Critical findings

- **Label poles.** States/provinces now use a discrete pole of inaccessibility
  (multi-source BFS from the territory border) instead of a centroid, keeping
  labels inside the polygon.
- **`pack.features` must be 1-based.** Azgaar stores `pack.features = [0, ...features]`
  and every consumer indexes it with `cells.feature_id`. The first native version
  pushed features without the placeholder, which shifted every feature by one and
  produced empty perimeters (invisible coastlines, no lakes, state labels without
  poles). Fixed in `markup_grid`/`markup_pack`.
- **`Uint8` truncation matters.** The heightmap tools write into `Uint8Array`s in
  Azgaar; the Rust port truncates at the same points (`as u8` after `lim`), otherwise
  ridges/pits diverge from the JS.
- **Desert/glacier worlds need a population fallback.** `rankCells` can leave a map
  with zero habitable cells (e.g. an all-glacier Taklamakan). Voronia clamps positive
  scores to at least 1 and, as a last resort, gives every land cell score 1 so the
  world still receives cultures/states/burgs.

## 8. Known gaps / next steps

1. **Trade animation polish**: Catmull-Rom smoothing and wagon/ship shapes are
   in; click-for-detail and route-based meandering remain.
2. **Production planner parity**: the worker loop, demand focus/coverage and
   treasury are ported; FMG's recursive multi-level `planGoodAction` sub-plans,
   `minWorkersByGood` bounds and per-state sales-tax tables are simplified.
3. **Route geometry polish**: river-course meandering for sea routes, route names,
   merging and FMG's exact stroke/dash styles.
4. **COA / burg emblems**, military/diplomacy.
5. **Heightmap editing** (brush) and resample, still Phase 6 advanced editing.
6. **Production fine parity**: recursive `planGoodAction` sub-plans and `minWorkersByGood` bounds.
