# Voronia — Current state

> Last updated: 28 December 2026 · version `0.5.0`
>
> This is the **functional** status (what works, what is partial, what is
> missing). For the code map see [`architecture.md`](architecture.md); for the
> roadmap see [`plans/master-plan.md`](plans/master-plan.md).

## TL;DR

Voronia **imports real Azgaar maps, generates complete worlds from a seed, and
provides full interactive cartographic editing** natively in Rust + wgpu:

- geography: heightmap (10 procedural tools + 14 templates + live `reGraph`), features, climate configurator, precipitation, biomes, submap transform;
- hydrology: depressions, lakes, rivers with FMG width/meander parity + point-by-point river creator;
- human geography: cultures, states (including merge), provinces, route-aware religions, burgs (full MFCG flags), 43 Markov namebases;
- economy: 71 goods, market territories, production, deals, Compare Prices, Production Chains, and clickable animated trade shipments;
- infrastructure: roads, trails, sea routes, `cells.routes` + point-by-point route creator & live Ruler;
- rendering: FMG layer parity, smooth burg icons/anchors/haloed labels, outward-only water gaps, incremental GPU `DirtyFlags` updates for brush painting;
- desktop UX: no-argument startup with Start Sheet, collapsible inspector drawer, top command bar, and native OS file dialogs (`rfd`).

Still deferred to **Part B (v1.0.0)**: coats of arms / emblems, interactive military & diplomacy simulation, full JSON export back to Azgaar, and desktop packaging.

---

## 1. Feature matrix

| Area | Status | Notes |
|---|---|---|
| `.map` import (Azgaar) | ✅ | Bit-exact geometry regeneration validated against the `Sorvik` fixture. |
| `.vorn` save/load | ✅ | bincode v1 + versioned header; CLI opens `.vorn` directly. |
| Native heightmap | ✅ | 10 tools + 14 FMG templates, seeded with `Alea`. |
| Features (ocean/lake/island) | ✅ | `markupGrid`/`markupPack`, perimeters, shorelines, lake heights. |
| Climate | ✅ | Temperature (latitude/tropics/altitude) + precipitation (winds, bands, orography). |
| Biomes | ✅ | 13-biome catalog + moisture × temperature matrix + wetlands. |
| Rivers | ✅ | Native hydrology (`DrainResult` flow order, lake outlets, tributaries) + FMG `offset` width parity + point-by-point `+River` creator. |
| Cultures | ✅ | Seeded expansion, types, names from 43 namebases, canvas paint brush & overview editor. |
| States | ✅ | Capital-based expansion, colours, neighbours, names/forms, sales tax, merge states, canvas border brush. |
| Provinces | ✅ | State-restricted expansion, names, poles, canvas paint brush & overview editor. |
| Religions | ✅ | Folk + organized/cult/heresy, route-aware expansion cost (`cells.routes`), canvas paint brush. |
| Burgs | ✅ | Ranking, capitals/towns, population, groups, ports, MFCG flags, clean circle/anchor icons & centered haloed labels. |
| Routes | ✅ | Capital roads, burg trails, sea routes; Urquhart graph + Dijkstra; `cells.routes`; point-by-point `+Route` creator. |
| Goods | ✅ | 71 goods from `GOODS_DATA`, distribution DSL, bonus placement, zoom-gated `#goodsBurgs` plates. |
| Production | 🟡 | Worker loop, demand targets/coverage, recipes, buys/sells, treasury/product, Production & Chains overviews. Recursive sub-plans simplified. |
| Markets | ✅ | Centres, territory expansion, stock/prices, Compare Market Prices overview. |
| Deals | ✅ | Burg↔market + global market↔market, distance/transport profit, Deals overview. |
| Trade animation | ✅ | Batched route paths, 30 concurrent markers, Catmull-Rom, wagon/ship shapes, right-click Trade Shipment Details. |
| Render layers | ✅ | FMG layer order/parity, incremental GPU `DirtyFlags` updates for brushes, outward-only water gaps, rounded border joins. |
| Labels | ✅ | Curved state labels; centered haloed burg labels; discrete pole of inaccessibility. |
| Editing & Overviews | ✅ | 25+ floating overviews/editors, World Configurator, Elevation Profile, Temperature Graph, Submap/Transform. |
| Undo/redo | ✅ | Snapshot-based, 20 steps, `Ctrl+Z`/`Ctrl+Y` + Top Bar buttons (works for both incremental and structural edits). |
| Terrain brush & `reGraph` | ✅ | Raise/Lower/Smooth/Flatten brushes, 10 FMG procedural stamps, 14 templates, real `reGraph` (*Keep Countries* / *Regenerate All*). |
| Manual border & region brushes | ✅ | Live radius cursor brushes for State, Culture, Religion, Province, Biome, and Zone layers. |
| River / Route / Ruler creators | ✅ | Interactive point-by-point canvas creators with live polyline preview and distance in km. |
| Native OS file dialogs & Start Sheet | ✅ | `rfd` (`xdg-portal`) for Open/Save As/Export; zero-arg startup opens Start Sheet over showcase world. |
| Coats of arms / emblems | ❌ | Part B (deferred). |
| Military / diplomacy | ❌ | Part B (deferred; read-only Diplomacy overview available). |
| Full JSON export | ❌ | Part B (deferred; `.vorn` + PNG/SVG export available). |

Legend: ✅ done · 🟡 functional but with known simplifications · ❌ missing.

---

## 2. How to run it

```sh
# Viewer with a real Azgaar map
cargo run -p vor-cli -- crates/vor-import/tests/reference/Sorvik-2026-07-24-23-39.map

# Generate a new world natively and open it (debug)
cargo run -p vor-cli -- --generate --seed 42 --cells 10000

# Recommended for interactive performance
cargo run --release -p vor-cli -- --generate --seed 42
VOR_MSAA=1 cargo run --release -p vor-cli -- --generate --seed 42

# Choose a heightmap template
cargo run -p vor-cli -- --generate --seed 7 --template Archipelago

# Headless exports
cargo run -p vor-cli -- --generate --seed 42 --export-vorn
cargo run -p vor-cli -- --generate --seed 42 --export-svg

# Open a saved world
cargo run -p vor-cli -- generated-42.vorn
```

GUI: the **New** button opens the native generation dialog (seed, width, height,
cells, template). **Layers** toggles every layer; **Tools** has undo/redo and the
editing placeholders; right-click the map to inspect/select an entity.

---

## 3. Verification status

| Check | Command | Status |
|---|---|---|
| Formatting | `cargo fmt --all -- --check` | ✅ |
| Lints | `cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic` | ✅ |
| Tests | `cargo test --workspace --locked` | ✅ all passing |
| Templates | all 14 generate valid worlds with routes/markets | ✅ |
| Import parity | `Sorvik` handshake / cross-consistency | ✅ |
| CI | fmt + audit + deny + gitleaks + clippy + test (with Cargo cache) | ✅ green on `main` |

Representative output at 10 000 cells:

```text
10 culturas, 15 estados, 760 burgs, 157 provincias,
89 ríos, 16 religiones, 71 goods, 18 mercados,
7 392 deals (5 969 burg↔mercado), 1 161 rutas
```

---

## 4. Known issues / rough edges

1. **River visuals**: formulas and bank construction now match FMG, but visual
   tuning against real maps continues (mouth clipping, meander shape, width scale).
2. **Production parity**: recursive `planGoodAction` sub-plans and
   `minWorkersByGood` are simplified; per-state tax exists but demand fulfilment
   records are not persisted like FMG (`dealId`/`recipe` entries).
3. **Market count** depends on burg density/spacing; some maps get few markets.
4. **Trade animation** uses oriented quads/triangles, not FMG's wagon/ship sprites;
   no click-for-detail.
5. **Labels**: pole of inaccessibility is discrete (cell BFS), not Mapbox polylabel.
6. **No COA/emblems** and **no military/diplomacy**.
7. **Editing** refreshes by recreating the GPU state (heavy) instead of updating
   only affected layers; advanced editors are missing.
8. **No full JSON export** back to Azgaar.

---

## 5. Recommended next order

1. **Phase 6 editors** — terrain brush, manual borders, river editor, entity
   editors with all fields, in-place mesh updates.
2. **River visual parity** — compare against real Azgaar maps at several zoom
   levels; tune meander/width/mouth.
3. **Production fine parity** — recursive sub-plans, `minWorkersByGood`, demand
   records.
4. **COA/emblems** — Armoria-style generator + render.
5. **Military/diplomacy** — regiments, campaigns, wars, treaties.
6. **Full JSON export** and packaging (Phase 9).
