//! Orchestrating loader — combines `raw` + `header` + `cells` + `catalogs` + the
//! geometry regeneration (`place_points` + `calculate_voronoi` + `re_graph`)
//! to produce a complete `vor_core::World`.
//!
//! Bit-exactness guarantees:
//! 1. Grid geometry: `place_points(seed, graphWidth, graphHeight, cellsDesired)` must
//!    reproduce bit-exactly the `[6].points` slot of the `.map` (handshake test in
//!    `tests/sorvik_handshake.rs`).
//! 2. Grid Voronoi: `calculate_voronoi(allPoints, pointsN)` must reproduce
//!    bit-exactly the `cells.v/c/b` + `vertices.p/v/c` that Azgaar computes.
//! 3. Pack: `re_graph(...)` must reproduce bit-exactly the `pack.points` count
//!    (Sorvik expects 7268 pack cells after `re_graph`).
//! 4. Attributes: the `.map` slots `[7]`-`[11]` (grid) and `[16]`-`[27]` (pack)
//!    are applied 1-to-1 over the regenerated mesh, with the same id mapping
//!    (`pack.cells.g[packId] → gridId`) that Azgaar originally generated. If the
//!    caller's mesh diverges from the header seed's, these attributes land in the
//!    wrong cells — a silent bug. Here we guarantee it via handshakes in tests.

use thiserror::Error;
use vor_core::cells::GridCells;
use vor_core::world::World;
use vor_core::Grid;

use crate::geometry::delaunay::from_pairs;
use crate::geometry::{
    place_points,
    voronoi::{calculate_voronoi, Voronoi},
};
use crate::mapfile::cells::parse_grid_cells;
use crate::mapfile::raw::RawMap;
use crate::regraph::re_graph;

#[derive(Debug, Error)]
pub enum LoadError {
    #[error(transparent)]
    Raw(#[from] crate::mapfile::raw::RawError),
    #[error(transparent)]
    Header(#[from] crate::mapfile::header::HeaderError),
    #[error(transparent)]
    Cells(#[from] crate::mapfile::cells::CellError),
    #[error(transparent)]
    Catalog(#[from] crate::mapfile::catalogs::CatalogError),
    #[error("inconsistent geometry: {0}")]
    Geometry(String),
}

/// Result of loading a `.map`: the populated `World` + the pack `new_points` in
/// f64 (before the f32 cast to storage — see `regraph::re_graph` docstring).
pub struct LoadResult {
    pub world: World,
    pub pack_new_points_f64: Vec<[f64; 2]>,
}

/// Main loader API.
///
/// Usage:
/// ```ignore
/// let bytes = std::fs::read("Sorvik.map")?;
/// let raw = vor_import::mapfile::raw::parse(&bytes)?;
/// let loaded = vor_import::mapfile::Loader::load(&raw)?;
/// let world = loaded.world;
/// // `loaded.pack_new_points_f64` if you want to validate pack bit-exactness.
/// ```
pub struct Loader;

impl Loader {
    /// Loads a `RawMap` (post `raw::parse`) into a complete `World`.
    pub fn load(raw: &RawMap) -> Result<LoadResult, LoadError> {
        // --- Header ---
        let slot0 = raw.must(0);
        let header = crate::mapfile::header::parse_header(slot0)?;
        let settings = crate::mapfile::header::parse_settings(raw.must(1))?;
        let coordinates = crate::mapfile::header::parse_coordinates(raw.get(2))?;

        // --- Grid general (slot [6] JSON) ---
        let grid_general = crate::mapfile::cells::parse_grid_general(raw.get(6))?;

        // --- Grid points & Voronoi ---
        // Prefer bit-exact regenerated `place_points` (Azgaar 1.138.0+), but
        // if the .map came from an older Azgaar version (e.g. 1.108.x) or a
        // transformed submap whose slot [6] points diverge from `place_points`,
        // fall back to the exact `points`/`boundary`/`spacing` stored in slot [6].
        let placed = place_points(
            header.graph_width as f64,
            header.graph_height as f64,
            grid_general.cells_desired(),
            &header.seed,
        );

        let build_from_grid = |pts: &[[f64; 2]], bnd: &[[f64; 2]], spacing: f64| {
            let n = pts.len();
            let all_points: Vec<[f64; 2]> = pts.iter().chain(bnd.iter()).cloned().collect();
            let delaunay = from_pairs(&all_points);
            let voronoi = calculate_voronoi(&delaunay, &all_points, n as u32);
            (voronoi, spacing)
        };

        // --- Slots [7]-[11] → grid.cells (attributes) ---
        let grid_cells: GridCells =
            parse_grid_cells(raw.get(7), raw.get(8), raw.get(9), raw.get(10), raw.get(11));
        let n_cells = grid_cells.height.len();

        let mut used_slot6_fallback = false;
        let (mut grid_pts, mut grid_bnd, mut grid_spacing, mut voronoi) =
            if placed.points.len() == n_cells {
                let (v, sp) = build_from_grid(&placed.points, &placed.boundary, placed.spacing);
                (placed.points.clone(), placed.boundary.clone(), sp, v)
            } else if grid_general.points.len() == n_cells && !grid_general.boundary.is_empty() {
                used_slot6_fallback = true;
                let pts: Vec<[f64; 2]> = grid_general
                    .points
                    .iter()
                    .map(|p| [p[0] as f64, p[1] as f64])
                    .collect();
                let bnd: Vec<[f64; 2]> = grid_general
                    .boundary
                    .iter()
                    .map(|p| [p[0] as f64, p[1] as f64])
                    .collect();
                let sp = grid_general.spacing as f64;
                let (v, sp) = build_from_grid(&pts, &bnd, sp);
                (pts, bnd, sp, v)
            } else {
                return Err(LoadError::Geometry(format!(
                    "grid.cells h length={} != place_points {} / slot[6].points {}",
                    n_cells,
                    placed.points.len(),
                    grid_general.points.len()
                )));
            };

        // --- reGraph → Pack ---
        let features_kind: Vec<vor_core::feature::FeatureType> =
            crate::mapfile::cells::parse_grid_features_kind(raw.get(6))?;

        let (mut pack, mut new_points_f64) = re_graph(
            &grid_pts,
            &grid_bnd,
            &voronoi,
            &grid_cells.height,
            &grid_cells.water_type,
            &grid_cells.feature_id,
            &features_kind,
            grid_spacing,
        );

        // --- PackCells attributes (slots [16]-[27], [36], [40], [44]) ---
        let mut pack_cells = crate::mapfile::cells::parse_pack_cells(
            raw.get(16),
            raw.get(17),
            raw.get(18),
            raw.get(19),
            raw.get(20),
            raw.get(21),
            raw.get(22),
            raw.get(24),
            raw.get(25),
            raw.get(26),
            raw.get(27),
            raw.get(36),
            raw.get(40),
            raw.get(44),
        );

        // If `place_points` produced a slightly different pack cell count than
        // the serialized attributes (e.g. legacy Azgaar 1.108.x), retry `re_graph`
        // using the exact `points`/`boundary`/`spacing` stored in slot [6].
        let expected_from_file = pack_cells.biome.len();
        if expected_from_file > 0
            && pack.points.len() != expected_from_file
            && grid_general.points.len() == n_cells
            && !grid_general.boundary.is_empty()
        {
            let pts: Vec<[f64; 2]> = grid_general
                .points
                .iter()
                .map(|p| [p[0] as f64, p[1] as f64])
                .collect();
            let bnd: Vec<[f64; 2]> = grid_general
                .boundary
                .iter()
                .map(|p| [p[0] as f64, p[1] as f64])
                .collect();
            let sp = grid_general.spacing as f64;
            let (v2, sp2) = build_from_grid(&pts, &bnd, sp);
            let (pack2, new_pts2) = re_graph(
                &pts,
                &bnd,
                &v2,
                &grid_cells.height,
                &grid_cells.water_type,
                &grid_cells.feature_id,
                &features_kind,
                sp2,
            );
            if pack2.points.len() == expected_from_file {
                used_slot6_fallback = true;
                grid_pts = pts;
                grid_bnd = bnd;
                grid_spacing = sp2;
                voronoi = v2;
                pack = pack2;
                new_points_f64 = new_pts2;
            }
        }
        // The expected length is pack.points.len() (per `re_graph`).
        let expected = pack.points.len();
        // Tracks mismatches; we emit a single aggregated error if lengths differ.
        let mut mismatches = Vec::new();
        macro_rules! chk {
            ($field:ident) => {
                if pack_cells.$field.len() != 0 && pack_cells.$field.len() != expected {
                    mismatches.push(format!(
                        "{}: {} (expected {})",
                        stringify!($field),
                        pack_cells.$field.len(),
                        expected
                    ));
                }
            };
        }
        chk!(biome);
        chk!(burg);
        chk!(confluence);
        chk!(culture);
        chk!(flux);
        chk!(population);
        chk!(river);
        chk!(score);
        chk!(state);
        chk!(religion);
        chk!(province);
        chk!(good);
        chk!(market);
        if !mismatches.is_empty() {
            return Err(LoadError::Geometry(format!(
                "pack.cells attributes length mismatch vs re_graph pack points count ({}): {}",
                expected,
                mismatches.join("; ")
            )));
        }

        // Update `pack.cells` with the parsed attributes plus the `grid_id` and
        // `height` and `area_px` that `re_graph` already populated in its internal PackCells.
        // NOTE: `pack.cells` was initialized by `re_graph` with grid_id/height/area_px
        // already populated. We replace only the attributes parsed from the .map.
        pack.cells.biome = std::mem::take(&mut pack_cells.biome);
        pack.cells.burg = std::mem::take(&mut pack_cells.burg);
        pack.cells.confluence = std::mem::take(&mut pack_cells.confluence);
        pack.cells.culture = std::mem::take(&mut pack_cells.culture);
        pack.cells.flux = std::mem::take(&mut pack_cells.flux);
        pack.cells.population = std::mem::take(&mut pack_cells.population);
        pack.cells.river = std::mem::take(&mut pack_cells.river);
        pack.cells.score = std::mem::take(&mut pack_cells.score);
        pack.cells.state = std::mem::take(&mut pack_cells.state);
        pack.cells.religion = std::mem::take(&mut pack_cells.religion);
        pack.cells.province = std::mem::take(&mut pack_cells.province);
        pack.cells.good = std::mem::take(&mut pack_cells.good);
        pack.cells.market = std::mem::take(&mut pack_cells.market);
        pack.cells.routes = std::mem::take(&mut pack_cells.routes);

        // Populate feature_id for pack cells from grid cells via grid_id mapping
        pack.cells.feature_id = pack
            .cells
            .grid_id
            .iter()
            .map(|&gid| {
                let idx = gid as usize;
                grid_cells.feature_id.get(idx).copied().unwrap_or(0)
            })
            .collect();

        // Populate water_type (cells.t) for pack cells from the grid via grid_id
        // mapping — used by the state/culture expansion cost functions.
        pack.cells.water_type = pack
            .cells
            .grid_id
            .iter()
            .map(|&gid| {
                let idx = gid as usize;
                grid_cells.water_type.get(idx).copied().unwrap_or(0)
            })
            .collect();

        // --- Grid model — the Voronoi topology is not persisted in vor-core::Grid
        // (derivable), only serialized attributes. We keep points/boundary/cells/vertices.
        let grid = Grid {
            cells_desired: grid_general.cells_desired(),
            spacing: grid_spacing as f32,
            cells_x: placed.cells_x,
            cells_y: placed.cells_y,
            width: header.graph_width as f32,
            height: header.graph_height as f32,
            points: grid_pts
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32])
                .collect(),
            boundary: grid_bnd
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32])
                .collect(),
            cells: grid_cells,
            vertices: voronoi_to_vor_core(&voronoi),
            features: crate::mapfile::cells::parse_grid_features(raw.get(6))?,
        };

        // --- Catalogs (slots [3]/[4]/[12]-[15]/[29]-[46]) ---
        let biomes = crate::mapfile::catalogs::parse_biomes(raw.must(3))?;
        let notes = crate::mapfile::catalogs::parse_notes(raw.get(4))?;
        let features = crate::mapfile::catalogs::parse_features(raw.get(12))?;
        let cultures = crate::mapfile::catalogs::parse_cultures(raw.get(13))?;
        let states = crate::mapfile::catalogs::parse_states(raw.get(14))?;
        let burgs = crate::mapfile::catalogs::parse_burgs(raw.get(15))?;
        let religions = crate::mapfile::catalogs::parse_religions(raw.get(29))?;
        let provinces = crate::mapfile::catalogs::parse_provinces(raw.get(30))?;
        let mut rivers = crate::mapfile::catalogs::parse_rivers(raw.get(32))?;
        let markers = crate::mapfile::catalogs::parse_markers(raw.get(35))?;
        let routes = crate::mapfile::catalogs::parse_routes(raw.get(37))?;
        let zones = crate::mapfile::catalogs::parse_zones(raw.get(38))?;
        let ice = crate::mapfile::catalogs::parse_ice(raw.get(39))?;
        let measurers = crate::mapfile::catalogs::parse_measurers(raw.get(46))?;
        let namebases = crate::mapfile::catalogs::parse_namebases(raw.get(31))?;

        // Opaques: fonts [34], custom_good_icons [45]
        let fonts = parse_json_opaque(raw.get(34));
        let goods = parse_goods(raw.get(41));
        let markets = parse_markets(raw.get(42));
        let deals = parse_deals(raw.get(43));
        let custom_good_icons = parse_string_opaque(raw.get(45));

        // --- Trace each river's path (cell_path from source to mouth) ---
        // Only rivers with an empty `cell_path` are reconstructed. Azgaa serializes its
        // `cells` in slot [32] verbatim, INCLUDING the final water cell where the river
        // pours out (its `river_id` is 0, so it cannot be rediscovered by tracing);
        // tracing would drop that cell and the river would stop short of the sea.
        trace_river_paths(
            &mut rivers,
            &pack.cells.river,
            &pack.cells.adjacency,
            &pack.cells.height,
        );

        // --- features go into the pack ---
        pack.features = features;
        if used_slot6_fallback
            || has_corrupt_perimeters(&pack.features, &pack.vertices, grid_spacing as f32)
        {
            retrace_feature_perimeters(&mut pack);
        }

        let world = World {
            header,
            settings,
            coordinates,
            grid,
            pack,
            biomes,
            notes,
            cultures,
            states,
            burgs,
            religions,
            provinces,
            rivers,
            markers,
            routes,
            zones,
            ice,
            namebases,
            measurers,
            fonts,
            custom_good_icons,
            goods,
            markets,
            deals,
        };

        Ok(LoadResult {
            world,
            pack_new_points_f64: new_points_f64,
        })
    }
}

/// Traces each river's `cell_path` following the downhill flow.
///
/// For each river with id > 0, it starts at `source_cell` and walks adjacent
/// cells with the same `river_id` and decreasing height until reaching `mouth_cell`.
fn trace_river_paths(
    rivers: &mut [vor_core::entities::river::River],
    pack_river: &[u16],
    adjacency: &[Vec<u32>],
    height: &[u8],
) {
    for river in rivers.iter_mut() {
        if river.id == 0 {
            continue;
        }
        // A `.map` serializes each river's full `cells` path in slot [32], including the
        // water cell at the mouth. Trust that ground truth when present.
        if !river.cell_path.is_empty() {
            continue;
        }
        let rid = river.id;
        let source = river.source_cell as usize;
        let mouth = river.mouth_cell as usize;
        let mut path = Vec::new();
        let mut current = source;
        // Safety valve: max iterations = all pack cells.
        let max_steps = pack_river.len();
        for _ in 0..max_steps {
            path.push(current as u32);
            if current == mouth {
                break;
            }
            let current_h = height.get(current).copied().unwrap_or(0);
            // Finds the neighbor with the lowest height that also has this river_id
            let next = adjacency.get(current).and_then(|neighbors| {
                neighbors
                    .iter()
                    .filter(|&&n| {
                        let n = n as usize;
                        n < pack_river.len()
                            && pack_river[n] == rid
                            && height.get(n).copied().unwrap_or(0) < current_h
                    })
                    .min_by_key(|&&n| height.get(n as usize).copied().unwrap_or(0))
                    .copied()
            });
            match next {
                Some(n) => current = n as usize,
                None => break, // dead end, the path is not completed
            }
        }
        river.cell_path = path;
    }
}

fn parse_json_opaque(slot: Option<&str>) -> serde_json::Value {
    match slot {
        Some(s) if !s.is_empty() => serde_json::from_str(s).unwrap_or(serde_json::Value::Null),
        _ => serde_json::Value::Null,
    }
}

/// Parses slot `[41]` → `Vec<Good>` (typed economy catalog).
fn parse_goods(slot: Option<&str>) -> Vec<vor_core::entities::good::Good> {
    match slot {
        Some(s) if !s.is_empty() => serde_json::from_str(s).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Parses slot `[42]` → `Vec<Market>` (typed economy catalog).
fn parse_markets(slot: Option<&str>) -> Vec<vor_core::entities::market::Market> {
    match slot {
        Some(s) if !s.is_empty() => serde_json::from_str(s).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Parses slot `[43]` → `Vec<Deal>` (typed economy catalog).
fn parse_deals(slot: Option<&str>) -> Vec<vor_core::entities::deal::Deal> {
    match slot {
        Some(s) if !s.is_empty() => serde_json::from_str(s).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn parse_string_opaque(slot: Option<&str>) -> serde_json::Value {
    match slot {
        Some(s) if !s.is_empty() => serde_json::Value::String(s.to_string()),
        _ => serde_json::Value::Null,
    }
}

/// Converts `vor_import::geometry::voronoi::Voronoi` → `vor_core::VoronoiVertices`
/// (dumps `vertices.p/v/c` + `cells.v` as `cell_rings` so the renderer does not
/// recompute meshes).
fn voronoi_to_vor_core(v: &Voronoi) -> vor_core::voronoi::VoronoiVertices {
    vor_core::voronoi::VoronoiVertices {
        positions: v
            .vertices
            .p
            .iter()
            .map(|p| [p[0] as f32, p[1] as f32])
            .collect(),
        adjacent_cells: v
            .vertices
            .c
            .iter()
            .map(|c| [c[0] as i32, c[1] as i32, c[2] as i32])
            .collect(),
        adjacent_vertices: v
            .vertices
            .v
            .iter()
            .map(|v| [v[0] as i32, v[1] as i32, v[2] as i32])
            .collect(),
        cell_rings: v.cells.v.clone(),
        cell_neighbors: v.cells.c.clone(),
        cell_border: v.cells.b.clone(),
    }
}

impl crate::mapfile::cells::GridGeneral {
    fn cells_desired(&self) -> u32 {
        if self.cellsDesired == 0 {
            self.cellsX * self.cellsY
        } else {
            self.cellsDesired
        }
    }
}

/// Returns `true` if any feature's serialized `perimeter_vertices` references an
/// out-of-bounds vertex or contains an implausibly long jump edge (which happens
/// when a legacy `.map`'s Voronoi vertex numbering differs from the regenerated
/// Delaunay triangulation).
fn has_corrupt_perimeters(
    features: &[vor_core::feature::Feature],
    vertices: &vor_core::voronoi::VoronoiVertices,
    spacing: f32,
) -> bool {
    let n_verts = vertices.positions.len();
    let max_edge = (spacing * 12.0).max(120.0);
    let max_edge_sq = max_edge * max_edge;

    for feat in features {
        let ring = &feat.perimeter_vertices;
        if ring.len() < 3 {
            continue;
        }
        for i in 0..ring.len() {
            let a_idx = ring[i] as usize;
            let b_idx = ring[(i + 1) % ring.len()] as usize;
            if a_idx >= n_verts || b_idx >= n_verts {
                return true;
            }
            let a = vertices.positions[a_idx];
            let b = vertices.positions[b_idx];
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            if dx * dx + dy * dy > max_edge_sq {
                return true;
            }
        }
    }
    false
}

/// Retraces `perimeter_vertices` for every non-ocean feature directly from the
/// regenerated `pack` Voronoi topology, preserving feature metadata (id, kind,
/// name, lake_group, land_group, etc.) from slot `[12]`.
fn retrace_feature_perimeters(pack: &mut vor_core::pack::Pack) {
    use vor_core::feature::FeatureType;

    let n = pack.points.len();
    if n == 0 || pack.features.len() <= 1 {
        return;
    }

    // Flood-fill pack cells from each feature's `first_cell` so `pack_fids`
    // matches `pack.features` indices 1:1.
    let mut pack_fids = vec![0u16; n];
    let mut stack = Vec::new();
    for (idx, feat) in pack.features.iter().enumerate().skip(1) {
        let fc = feat.first_cell as usize;
        if fc >= n || pack_fids[fc] != 0 {
            continue;
        }
        let expected_land = feat.is_land;
        let cell_is_land = pack.cells.height.get(fc).copied().unwrap_or(0) >= 20;
        if cell_is_land != expected_land {
            continue;
        }
        let fid = idx as u16;
        pack_fids[fc] = fid;
        stack.clear();
        stack.push(fc);
        while let Some(cell) = stack.pop() {
            if let Some(neighbors) = pack.cells.adjacency.get(cell) {
                for &raw in neighbors {
                    let nb = raw as usize;
                    if nb < n
                        && pack_fids[nb] == 0
                        && (pack.cells.height.get(nb).copied().unwrap_or(0) >= 20) == expected_land
                    {
                        pack_fids[nb] = fid;
                        stack.push(nb);
                    }
                }
            }
        }
    }

    // Trace each non-ocean feature's outer perimeter from its topmost boundary cell
    // (the extremal cell is guaranteed to lie on the outer boundary, never on an
    // interior lake hole).
    for idx in 1..pack.features.len() {
        let kind = pack.features[idx].kind;
        if kind == FeatureType::Ocean {
            continue;
        }
        let fid = idx as u16;

        let mut start_cell: Option<usize> = None;
        let mut best_cell_key = (f32::INFINITY, f32::INFINITY);
        for (c, &cfid) in pack_fids.iter().enumerate() {
            if cfid != fid {
                continue;
            }
            let is_border = pack.vertices.cell_border.get(c).copied().unwrap_or(0) != 0
                || pack.cells.adjacency.get(c).is_some_and(|ns| {
                    ns.iter()
                        .any(|&nb| pack_fids.get(nb as usize).copied() != Some(fid))
                });
            if !is_border {
                continue;
            }
            let p = pack.points[c];
            let key = (p[1], p[0]);
            if key < best_cell_key {
                best_cell_key = key;
                start_cell = Some(c);
            }
        }

        let Some(start_cell) = start_cell else {
            pack.features[idx].perimeter_vertices.clear();
            continue;
        };

        let starting_vertex = pack.vertices.cell_rings.get(start_cell).and_then(|ring| {
            ring.iter()
                .copied()
                .filter(|&v| {
                    pack.vertices
                        .adjacent_cells
                        .get(v as usize)
                        .is_some_and(|cells| {
                            cells
                                .iter()
                                .any(|&c| c < 0 || pack_fids.get(c as usize).copied() != Some(fid))
                        })
                })
                .min_by(|&a, &b| {
                    let pa = pack
                        .vertices
                        .positions
                        .get(a as usize)
                        .copied()
                        .unwrap_or([f32::INFINITY, f32::INFINITY]);
                    let pb = pack
                        .vertices
                        .positions
                        .get(b as usize)
                        .copied()
                        .unwrap_or([f32::INFINITY, f32::INFINITY]);
                    (pa[1], pa[0])
                        .partial_cmp(&(pb[1], pb[0]))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        let Some(starting_vertex) = starting_vertex else {
            pack.features[idx].perimeter_vertices.clear();
            continue;
        };

        let chain = connect_feature_vertices(&pack.vertices, starting_vertex, |c| {
            pack_fids.get(c).copied() == Some(fid)
        });
        if chain.len() < 3 {
            pack.features[idx].perimeter_vertices.clear();
            continue;
        }

        let signed_area = polygon_area_signed(&chain, &pack.vertices);
        pack.features[idx].perimeter_vertices = if kind == FeatureType::Lake && signed_area > 0.0 {
            chain.into_iter().rev().collect()
        } else {
            chain
        };
    }

    for (dst, &src) in pack.cells.feature_id.iter_mut().zip(pack_fids.iter()) {
        if src != 0 {
            *dst = src;
        }
    }
}

/// Walks the Voronoi dual boundary around cells matching `same_type` until
/// returning to `starting_vertex`.
fn connect_feature_vertices(
    vertices: &vor_core::voronoi::VoronoiVertices,
    starting_vertex: u32,
    same_type: impl Fn(usize) -> bool,
) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut current = starting_vertex;
    let max_steps = vertices.positions.len().saturating_mul(4).max(64);

    while chain.len() < max_steps {
        let previous = chain.last().copied().unwrap_or(u32::MAX);
        chain.push(current);

        let cells = vertices
            .adjacent_cells
            .get(current as usize)
            .copied()
            .unwrap_or([-1, -1, -1]);
        let neighbors = vertices
            .adjacent_vertices
            .get(current as usize)
            .copied()
            .unwrap_or([-1, -1, -1]);
        let c = [
            cells[0] >= 0 && same_type(cells[0] as usize),
            cells[1] >= 0 && same_type(cells[1] as usize),
            cells[2] >= 0 && same_type(cells[2] as usize),
        ];

        let next = if neighbors[0] >= 0 && neighbors[0] as u32 != previous && c[0] != c[1] {
            neighbors[0] as u32
        } else if neighbors[1] >= 0 && neighbors[1] as u32 != previous && c[1] != c[2] {
            neighbors[1] as u32
        } else if neighbors[2] >= 0 && neighbors[2] as u32 != previous && c[2] != c[0] {
            neighbors[2] as u32
        } else {
            break;
        };

        if next == starting_vertex {
            break;
        }
        current = next;
    }

    chain
}

fn polygon_area_signed(chain: &[u32], vertices: &vor_core::voronoi::VoronoiVertices) -> f64 {
    let n = chain.len();
    if n < 3 {
        return 0.0;
    }
    let point = |v: u32| {
        vertices
            .positions
            .get(v as usize)
            .copied()
            .map(|p| [p[0] as f64, p[1] as f64])
            .unwrap_or([0.0, 0.0])
    };
    let mut area = 0.0;
    let mut b = point(chain[n - 1]);
    for &v in chain {
        let a = b;
        b = point(v);
        area += a[1] * b[0] - a[0] * b[1];
    }
    area / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_perimeter_detects_oob_and_long_jump() {
        let vertices = vor_core::voronoi::VoronoiVertices {
            positions: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [500.0, 500.0]],
            ..Default::default()
        };

        let mut ok_feat = vor_core::feature::Feature::placeholder();
        ok_feat.perimeter_vertices = vec![0, 1, 2];
        assert!(!has_corrupt_perimeters(&[ok_feat], &vertices, 10.0));

        let mut oob_feat = vor_core::feature::Feature::placeholder();
        oob_feat.perimeter_vertices = vec![0, 1, 99];
        assert!(has_corrupt_perimeters(&[oob_feat], &vertices, 10.0));

        let mut jump_feat = vor_core::feature::Feature::placeholder();
        jump_feat.perimeter_vertices = vec![0, 1, 3];
        assert!(has_corrupt_perimeters(&[jump_feat], &vertices, 10.0));
    }

    #[test]
    fn legacy_brample_map_has_clean_perimeters_when_present() {
        let path = std::path::Path::new("/home/hans/Documentos/Brample 2025-12-27-00-52.map");
        if !path.exists() {
            return;
        }
        let bytes = std::fs::read(path).expect("read legacy map");
        let raw = crate::mapfile::raw::parse(&bytes).expect("parse raw");
        let loaded = Loader::load(&raw).expect("load legacy map");
        let world = loaded.world;

        assert_eq!(world.pack.points.len(), 5721);
        assert!(
            !has_corrupt_perimeters(
                &world.pack.features,
                &world.pack.vertices,
                world.grid.spacing
            ),
            "retraced perimeters must have zero OOB or jump edges"
        );
        let non_ocean = world
            .pack
            .features
            .iter()
            .skip(1)
            .filter(|f| f.kind != vor_core::feature::FeatureType::Ocean)
            .count();
        let with_perim = world
            .pack
            .features
            .iter()
            .skip(1)
            .filter(|f| {
                f.kind != vor_core::feature::FeatureType::Ocean && f.perimeter_vertices.len() >= 3
            })
            .count();
        assert_eq!(
            with_perim, non_ocean,
            "all non-ocean features should have valid retraced perimeters"
        );
    }
}
