# Voronia — Current state

> Last updated: 27 December 2026 · version `0.5.0`
>
> This is the **functional** status (what works, what is partial, what is
> missing). For the code map see [`architecture.md`](architecture.md); for the
> roadmap see [`plans/master-plan.md`](plans/master-plan.md).

## TL;DR

Voronia now **imports real Azgaar maps and generates complete worlds from a
seed**, natively in Rust + wgpu:

- geography: heightmap (14 templates), features, climate, precipitation, biomes;
- hydrology: depressions, lakes, rivers with flux/width/meander;
- human geography: cultures, states, provinces, religions, burgs, names, poles;
- economy: 71 goods, market territories, worker-loop production, prices, deals;
- infrastructure: roads, trails, sea routes, `cells.routes`;
- rendering: FMG layer parity (landmass, water/climate, biosphere, human
  geography, borders, overlay) + animated trade markers;
- editing foundation: attribute edits, full mesh refresh, snapshot undo/redo.

It is **not** a feature-complete Azgaar clone yet: advanced editors (terrain
brush, manual borders, river editor), coats of arms and military/diplomacy are
still missing.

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
| Rivers | ✅ / 🟡 | Native hydrology complete; render formula/order fixed; river *visual* parity still being tuned. |
| Cultures | ✅ | Seeded expansion, types, names from 43 namebases. |
| States | ✅ | Capital-based expansion, colours, neighbours, names/forms/full names, sales tax. |
| Provinces | ✅ | State-restricted expansion, names, poles. |
| Religions | ✅ | Folk + organized/cult/heresy, culture/state/global expansion, names. |
| Burgs | ✅ | Ranking, capitals/towns, population, groups, ports, production. |
| Routes | ✅ | Capital roads, burg trails, sea routes; Urquhart graph + Dijkstra; `cells.routes`. |
| Goods | ✅ | 71 goods from `GOODS_DATA`, distribution DSL, bonus placement. |
| Production | 🟡 | Worker loop, demand targets/coverage, recipes, buys/sells, treasury/product. Recursive sub-plans and `minWorkersByGood` simplified. |
| Markets | ✅ | Centres, territory expansion, stock/prices. |
| Deals | ✅ | Burg↔market + global market↔market, distance/transport profit. |
| Trade animation | ✅ / 🟡 | Batched route paths, 30 concurrent markers, Catmull-Rom, wagon/ship shapes. Click-for-detail pending. |
| Render layers | ✅ | FMG layer order/parity for landmass, water/climate, biosphere, human geography, borders, overlay. |
| Labels | ✅ | State labels curved; burg/country labels; discrete pole of inaccessibility. |
| Editing: rename/recolor | ✅ | Info tab; triggers full GPU-state rebuild. |
| Undo/redo | ✅ | Snapshot-based, 20 steps, `Ctrl+Z`/`Ctrl+Y` + Tools buttons. |
| Terrain brush | ❌ | Phase 6. Requires grid/pack regeneration + mesh rebuild. |
| Manual border editing | ❌ | Phase 6. |
| River editor | ❌ | Phase 6. |
| Coats of arms / emblems | ❌ | Armoria-style subsystem not started. |
| Military / diplomacy | ❌ | Models kept opaque; no generation/render. |
| Full JSON export | ❌ | Import only; `.vorn` + PNG/SVG export available. |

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
| Tests | `cargo test --workspace --locked` | ✅ 193 passed, 0 failed |
| Templates | all 14 generate valid worlds with routes/markets | ✅ |
| Import parity | `Sorvik` handshake / cross-consistency | ✅ |
| CI | fmt + clippy + test + audit + deny + gitleaks | configured |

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
