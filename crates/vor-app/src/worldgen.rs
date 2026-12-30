//! Native map generation for the app: builds a complete `World` from a seed.
//!
//! Orchestration lives here (not in `vor-sim`) because it needs `vor-import`'s
//! bit-exact geometry (`place_points` + Delaunay/Voronoi + `reGraph`). `vor-sim`
//! contributes the generators.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use vor_core::entities::burg::Burg;
use vor_core::entities::namebase::NameBase;
use vor_core::entities::route::RouteGroup;
use vor_core::feature::FeatureType;
use vor_core::{MapCoordinates, MapHeader, Settings, World};

use vor_sim::namegen::NameGenerator;
use vor_sim::routes::RouteEdge;
use vor_sim::worldgen::{prepare_grid, WorldgenOptions};

/// Parameters requested from the "New Map" dialog / CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMapRequest {
    pub seed: String,
    pub width: u32,
    pub height: u32,
    pub cells: u32,
    /// Template key (`continents`, `archipelago`, ...). `None` randomizes.
    pub template: Option<String>,
}

impl Default for NewMapRequest {
    fn default() -> Self {
        Self {
            seed: String::new(),
            width: 1000,
            height: 1000,
            cells: 10000,
            template: None,
        }
    }
}

impl NewMapRequest {
    fn resolved_seed(&self) -> String {
        if self.seed.trim().is_empty() {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("{}", now % 1_000_000_000)
        } else {
            self.seed.trim().to_string()
        }
    }
}

/// Generates a `World` from `request`.
pub fn generate_world(request: &NewMapRequest) -> Result<World> {
    let seed = request.resolved_seed();
    let width = request.width.max(200);
    let height = request.height.max(200);
    let cells = request.cells.clamp(1000, 100_000);

    let built = vor_import::geometry::build_grid(width, height, cells, &seed);
    let mut grid = built.grid;

    let mut options = WorldgenOptions::randomized(&seed, cells);
    if let Some(template) = &request.template {
        if let Some(found) = vor_sim::heightmap::HeightmapTemplate::ALL.iter().find(|t| {
            t.name().eq_ignore_ascii_case(template)
                || format!("{:?}", t).eq_ignore_ascii_case(template)
        }) {
            options.template = *found;
        }
    }

    prepare_grid(&mut grid, options.template, &options.climate, &seed);

    // `reGraph` consumes the grid feature kinds (lakes vs inner oceans).
    // `grid.features` is already 1-based with a placeholder at index 0.
    let feature_kinds: Vec<FeatureType> = grid.features.iter().map(|f| f.kind).collect();

    let points: Vec<[f64; 2]> = grid
        .points
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let boundary: Vec<[f64; 2]> = grid
        .boundary
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();

    let (mut pack, _new_points) = vor_import::regraph::re_graph(
        &points,
        &boundary,
        &built.voronoi,
        &grid.cells.height,
        &grid.cells.water_type,
        &grid.cells.feature_id,
        &feature_kinds,
        grid.spacing as f64,
    );

    let mut names = NameGenerator::new();
    let catalogs = vor_sim::worldgen::populate(&mut pack, &grid, &seed, &options, &mut names);
    let namebases: Vec<NameBase> = vor_sim::worldgen::namebase_catalog();

    let header = MapHeader {
        version: env!("CARGO_PKG_VERSION").to_string(),
        license: "File can be loaded in azgaar.github.io/Fantasy-Map-Generator".to_string(),
        date: today_iso(),
        seed: seed.clone(),
        graph_width: width,
        graph_height: height,
        map_id: now_millis(),
    };

    let settings = Settings {
        distance_unit: "km".to_string(),
        distance_scale: 1.0,
        area_unit: "square".to_string(),
        height_unit: "m".to_string(),
        height_exponent: 2,
        temperature_unit: "°C".to_string(),
        population_rate: 1000.0,
        urbanization: 1.0,
        map_name: "Generated World".to_string(),
        ..Settings::default()
    };

    // Keep degree aspect ratio 1:1 with canvas dimensions so graticule cells are squares.
    let w = grid.width.max(1.0);
    let h = grid.height.max(1.0);
    let lon_t = (180.0_f32 * (w / h)).min(360.0);
    let lat_t = lon_t * (h / w);
    let coordinates = MapCoordinates {
        lat_t,
        lat_n: lat_t * 0.5,
        lat_s: -lat_t * 0.5,
        lon_l: -lon_t * 0.5,
        lon_r: lon_t * 0.5,
        extras: Default::default(),
    };

    let mut world = World {
        header,
        settings,
        coordinates,
        grid,
        pack,
        biomes: catalogs.biomes,
        cultures: catalogs.cultures,
        states: catalogs.states,
        burgs: catalogs.burgs,
        religions: catalogs.religions,
        provinces: catalogs.provinces,
        rivers: catalogs.rivers,
        goods: catalogs.goods,
        markets: catalogs.markets,
        deals: catalogs.deals,
        namebases,
        ..World::default()
    };
    add_routes(&mut world);
    let world_seed = world.header.seed.clone();
    vor_sim::emblems::generate_world_emblems(&mut world, &world_seed);
    vor_sim::diplomacy::generate_diplomacy(&mut world, &world_seed);
    vor_sim::military::generate_military(&mut world, &world_seed);
    Ok(world)
}

/// Builds the fractal landmass mesh for a freshly generated world.
pub fn landmass_mesh(world: &World) -> vor_render::heightmap::HeightmapMesh {
    vor_render::coastline::build_fractal_landmass_mesh(
        &world.pack.vertices,
        &world.pack.features,
        world.grid.width,
        world.grid.height,
        |_feat| [1.0, 1.0, 1.0, 1.0],
        &vor_render::coastline::FractalSettings {
            seed: seed_number(&world.header.seed),
            ..Default::default()
        },
    )
}

/// `Routes.generate()` — builds the Urquhart connection graph per feature and
/// delegates the pathfinding/geometry to `vor-sim`.
fn add_routes(world: &mut World) {
    let mut by_feature: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let mut capitals: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let mut ports: BTreeMap<u32, Vec<usize>> = BTreeMap::new();

    for (index, burg) in world.burgs.iter().enumerate() {
        if burg.id == 0 || burg.removed {
            continue;
        }
        by_feature.entry(burg.feature).or_default().push(index);
        if burg.is_capital {
            capitals.entry(burg.feature).or_default().push(index);
        }
        if let Some(port) = burg.port_feature {
            ports.entry(port).or_default().push(index);
        }
    }

    let mut edges: Vec<RouteEdge> = Vec::new();
    for (feature, indices) in &capitals {
        push_urquhart_edges(
            &world.burgs,
            indices,
            RouteGroup::Roads,
            *feature,
            &mut edges,
        );
    }
    for (feature, indices) in &by_feature {
        push_urquhart_edges(
            &world.burgs,
            indices,
            RouteGroup::Trails,
            *feature,
            &mut edges,
        );
    }
    for (feature, indices) in &ports {
        push_urquhart_edges(
            &world.burgs,
            indices,
            RouteGroup::Searoutes,
            *feature,
            &mut edges,
        );
    }

    let routes = vor_sim::routes::generate_routes(
        &mut world.pack,
        &world.grid,
        &world.biomes,
        &world.rivers,
        &edges,
    );
    tracing::info!("routes: {} ({} edges)", routes.len(), edges.len());
    world.routes = routes;
}

fn push_urquhart_edges(
    burgs: &[Burg],
    indices: &[usize],
    group: RouteGroup,
    feature: u32,
    edges: &mut Vec<RouteEdge>,
) {
    if indices.len() < 2 {
        return;
    }
    let points: Vec<[f64; 2]> = indices
        .iter()
        .map(|&i| [burgs[i].position[0] as f64, burgs[i].position[1] as f64])
        .collect();
    for (a, b) in urquhart_edges(&points) {
        let from = burgs[indices[a]].cell;
        let to = burgs[indices[b]].cell;
        if from != to {
            edges.push(RouteEdge {
                from,
                to,
                group,
                feature,
            });
        }
    }
}

/// Urquhart graph: Delaunay minus the longest edge of every triangle.
fn urquhart_edges(points: &[[f64; 2]]) -> Vec<(usize, usize)> {
    use vor_import::geometry::delaunay::{from_pairs, EMPTY};

    if points.len() < 2 {
        return Vec::new();
    }
    if points.len() == 2 {
        return vec![(0, 1)];
    }
    let triangulation = from_pairs(points);
    let triangles = &triangulation.triangles;
    let halfedges = &triangulation.halfedges;
    let n = triangles.len();
    if n < 3 {
        return Vec::new();
    }
    let score = |a: u32, b: u32| -> f64 {
        let p0 = points[a as usize];
        let p1 = points[b as usize];
        (p0[0] - p1[0]).powi(2) + (p0[1] - p1[1]).powi(2)
    };

    let mut removed = vec![false; n];
    for e in (0..n).step_by(3) {
        let p0 = triangles[e];
        let p1 = triangles[e + 1];
        let p2 = triangles[e + 2];
        let p01 = score(p0, p1);
        let p12 = score(p1, p2);
        let p20 = score(p2, p0);
        let twin = |index: usize| -> usize {
            let h = halfedges[index];
            if h == EMPTY {
                index
            } else {
                h
            }
        };
        let index = if p20 > p01 && p20 > p12 {
            (e + 2).max(twin(e + 2))
        } else if p12 > p01 && p12 > p20 {
            (e + 1).max(twin(e + 1))
        } else {
            e.max(twin(e))
        };
        if let Some(slot) = removed.get_mut(index) {
            *slot = true;
        }
    }

    let mut edges = Vec::new();
    for e in 0..n {
        if halfedges[e] != EMPTY && e > halfedges[e] && !removed[e] {
            let t0 = triangles[e];
            let next = if e % 3 == 2 { e - 2 } else { e + 1 };
            let t1 = triangles[next];
            edges.push((t0 as usize, t1 as usize));
        }
    }
    edges
}

/// Numeric seed for consumers that require `u64` (e.g. coastline fractal).
/// Azgaar seeds are numeric strings; non-numeric input is hashed deterministically.
pub fn seed_number(seed: &str) -> u64 {
    seed.parse::<u64>().unwrap_or_else(|_| {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in seed.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    })
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `YYYY-M-D` (Azgaar's date format, no zero padding).
fn today_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year}-{month}-{day}")
}

/// Howard Hinnant's `civil_from_days` (days since 1970-01-01 → Y/M/D).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Validates that native generation produces a coherent world.
pub fn validate_world(world: &World) -> Result<()> {
    anyhow::ensure!(
        world.grid.points.len() == world.grid.cells.height.len(),
        "grid height length mismatch"
    );
    anyhow::ensure!(
        world.pack.points.len() == world.pack.cells.biome.len(),
        "pack biome length mismatch"
    );
    anyhow::ensure!(
        world.cultures.len() > 1,
        "native generation produced no cultures"
    );
    anyhow::ensure!(
        world.states.len() > 1,
        "native generation produced no states"
    );
    anyhow::ensure!(world.burgs.len() > 1, "native generation produced no burgs");
    anyhow::ensure!(
        world.burgs.iter().any(|b| b.is_capital),
        "native generation produced no capital"
    );
    anyhow::ensure!(world.goods.len() > 1, "native generation produced no goods");
    anyhow::ensure!(
        world.markets.iter().any(|m| !m.removed),
        "native generation produced no markets"
    );
    anyhow::ensure!(
        !world.routes.is_empty(),
        "native generation produced no routes"
    );
    anyhow::ensure!(
        world.pack.cells.routes.iter().any(|r| !r.to.is_empty()),
        "route adjacency map is empty"
    );
    anyhow::ensure!(
        world.pack.cells.biome.iter().any(|&b| b != 0),
        "no land biome was assigned"
    );
    anyhow::ensure!(
        world.pack.cells.state.iter().any(|&s| s != 0),
        "no state cells were assigned"
    );
    anyhow::ensure!(
        world.pack.cells.culture.iter().any(|&c| c != 0),
        "no culture cells were assigned"
    );
    anyhow::ensure!(
        world
            .pack
            .features
            .iter()
            .any(|f| f.is_land && f.perimeter_vertices.len() >= 3),
        "no land feature with a renderable perimeter"
    );
    for burg in world.burgs.iter().skip(1) {
        if burg.removed {
            continue;
        }
        let cell = burg.cell as usize;
        anyhow::ensure!(
            world.pack.cells.height.get(cell).copied().unwrap_or(0) >= 20,
            "burg {} placed in water",
            burg.id
        );
        anyhow::ensure!(!burg.name.is_empty(), "burg {} has no name", burg.id);
    }
    Ok(())
}

/// Applies an FMG `HeightmapGenerator` procedural tool (`Hill`, `Pit`, `Range`,
/// `Trough`, `Strait`, `Mask`, `Invert`) onto `world.grid.cells.height` and
/// rebuilds the pack coastlines (`reGraph`).
#[allow(clippy::too_many_arguments)]
pub fn apply_heightmap_stamp(
    world: &mut World,
    tool: &str,
    a2: &str,
    a3: &str,
    a4: &str,
    a5: &str,
    salt: u32,
    regenerate_all: bool,
) {
    vor_edit::sync_pack_to_grid_heights(world);
    let points: Vec<[f64; 2]> = world
        .grid
        .points
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let seed = format!("{}-hm-{salt}", world.header.seed);
    let mut gen = vor_sim::heightmap::HeightmapGenerator::new(
        &points,
        &world.grid.vertices.cell_neighbors,
        world.grid.cells_x,
        world.grid.cells_y,
        world.grid.spacing as f64,
        world.grid.width as f64,
        world.grid.height as f64,
        world.grid.points.len() as u32,
        &seed,
    )
    .with_heights(world.grid.cells.height.clone());
    gen.add_step(tool, a2, a3, a4, a5);
    world.grid.cells.height = gen.into_heights();
    rebuild_from_grid_heights(world, regenerate_all);
}

/// Replaces `world.grid.cells.height` with one of the 14 FMG heightmap templates
/// and rebuilds coastlines (`reGraph`).
pub fn apply_heightmap_template(
    world: &mut World,
    template: vor_sim::heightmap::HeightmapTemplate,
    salt: u32,
    regenerate_all: bool,
) {
    let points: Vec<[f64; 2]> = world
        .grid
        .points
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let seed = format!("{}-tpl-{salt}", world.header.seed);
    let gen = vor_sim::heightmap::HeightmapGenerator::new(
        &points,
        &world.grid.vertices.cell_neighbors,
        world.grid.cells_x,
        world.grid.cells_y,
        world.grid.spacing as f64,
        world.grid.width as f64,
        world.grid.height as f64,
        world.grid.points.len() as u32,
        &seed,
    );
    world.grid.cells.height = gen.from_template(template);
    rebuild_from_grid_heights(world, regenerate_all);
}

/// Re-runs `markup_grid` → climate → `re_graph` → `markup_pack` → hydrology → biomes
/// from the current `world.grid.cells.height`, updating coastlines and islands.
///
/// - `regenerate_all == true` (FMG Erase mode): regenerates full human geography, routes & economy.
/// - `regenerate_all == false` (FMG Keep mode): preserves states/cultures/religions/provinces/burgs
///   by projecting them onto the new land pack cells via `grid_id`.
pub fn rebuild_from_grid_heights(world: &mut World, regenerate_all: bool) {
    // Snapshot old grid_id -> entity mappings for Keep mode
    let n_grid = world.grid.points.len();
    let mut old_state = vec![0u16; n_grid];
    let mut old_culture = vec![0u16; n_grid];
    let mut old_religion = vec![0u16; n_grid];
    let mut old_province = vec![0u16; n_grid];
    if !regenerate_all {
        let n_pack = world.pack.cells.grid_id.len();
        for i in 0..n_pack {
            let gid = world.pack.cells.grid_id[i] as usize;
            if gid < n_grid {
                old_state[gid] = world.pack.cells.state.get(i).copied().unwrap_or(0);
                old_culture[gid] = world.pack.cells.culture.get(i).copied().unwrap_or(0);
                old_religion[gid] = world.pack.cells.religion.get(i).copied().unwrap_or(0);
                old_province[gid] = world.pack.cells.province.get(i).copied().unwrap_or(0);
            }
        }
    }

    // 1. Markup grid features + climate
    vor_sim::features::markup_grid(&mut world.grid);
    let options = WorldgenOptions::randomized(&world.header.seed, n_grid as u32);
    vor_sim::climate::calculate_temperatures(&mut world.grid, &options.climate);
    vor_sim::climate::generate_precipitation(&mut world.grid, &options.climate, &world.header.seed);

    // 2. Rebuild Voronoi for grid and run `re_graph`
    let points: Vec<[f64; 2]> = world
        .grid
        .points
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let boundary: Vec<[f64; 2]> = world
        .grid
        .boundary
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let mut all_pts = Vec::with_capacity(points.len() + boundary.len());
    all_pts.extend_from_slice(&points);
    all_pts.extend_from_slice(&boundary);
    let flat_coords: Vec<f64> = all_pts.iter().flat_map(|p| [p[0], p[1]]).collect();
    let delaunay = vor_import::geometry::delaunay::triangulate(&flat_coords);
    let voronoi =
        vor_import::geometry::voronoi::calculate_voronoi(&delaunay, &all_pts, points.len() as u32);

    let feature_kinds: Vec<FeatureType> = world.grid.features.iter().map(|f| f.kind).collect();
    let (mut pack, _new_points) = vor_import::regraph::re_graph(
        &points,
        &boundary,
        &voronoi,
        &world.grid.cells.height,
        &world.grid.cells.water_type,
        &world.grid.cells.feature_id,
        &feature_kinds,
        world.grid.spacing as f64,
    );

    if regenerate_all {
        let mut names = NameGenerator::new();
        let catalogs = vor_sim::worldgen::populate(
            &mut pack,
            &world.grid,
            &world.header.seed,
            &options,
            &mut names,
        );
        world.pack = pack;
        world.biomes = catalogs.biomes;
        world.cultures = catalogs.cultures;
        world.states = catalogs.states;
        world.burgs = catalogs.burgs;
        world.religions = catalogs.religions;
        world.provinces = catalogs.provinces;
        world.rivers = catalogs.rivers;
        world.goods = catalogs.goods;
        world.markets = catalogs.markets;
        world.deals = catalogs.deals;
        world.routes.clear();
        add_routes(world);
        let world_seed = world.header.seed.clone();
        vor_sim::diplomacy::generate_diplomacy(world, &world_seed);
        vor_sim::military::generate_military(world, &world_seed);
    } else {
        vor_sim::features::markup_pack(&mut pack);
        vor_sim::features::define_groups(&mut pack, n_grid);
        let mut rivers =
            vor_sim::river::RiverGenerator::generate(&mut pack, &world.grid, false, &[]);
        for r in &mut rivers {
            if r.name.is_empty() {
                r.name = format!("River {}", r.id);
            }
        }
        vor_sim::biomes::define_biomes(&mut pack, &world.grid);

        let n_pack = pack.cells.len();
        pack.cells.state = vec![0; n_pack];
        pack.cells.culture = vec![0; n_pack];
        pack.cells.religion = vec![0; n_pack];
        pack.cells.province = vec![0; n_pack];
        pack.cells.burg = vec![0; n_pack];

        for i in 0..n_pack {
            if pack.cells.height.get(i).copied().unwrap_or(0) < 20 {
                continue;
            }
            let gid = pack.cells.grid_id.get(i).copied().unwrap_or(0) as usize;
            if gid < n_grid {
                pack.cells.state[i] = old_state[gid];
                pack.cells.culture[i] = old_culture[gid];
                pack.cells.religion[i] = old_religion[gid];
                pack.cells.province[i] = old_province[gid];
            }
        }

        // Re-snap burgs to nearest land pack cell (mark removed if now submerged)
        for b in &mut world.burgs {
            if b.id == 0 || b.removed {
                continue;
            }
            let mut best: Option<(usize, f32)> = None;
            for (ci, p) in pack.points.iter().enumerate() {
                if pack.cells.height.get(ci).copied().unwrap_or(0) < 20 {
                    continue;
                }
                let d2 = (p[0] - b.position[0]).powi(2) + (p[1] - b.position[1]).powi(2);
                if d2 < 400.0 && best.is_none_or(|(_, bd)| d2 < bd) {
                    best = Some((ci, d2));
                }
            }
            if let Some((ci, _)) = best {
                b.cell = ci as u32;
                b.position = pack.points[ci];
                pack.cells.burg[ci] = b.id;
            } else {
                b.removed = true;
            }
        }

        world.pack = pack;
        world.rivers = rivers;
        world.routes.clear();
        add_routes(world);
    }
}

/// Extracts current [`vor_sim::climate::ClimateOptions`] from a `World`'s
/// `coords` and `settings.options` JSON (falling back to FMG defaults).
pub fn climate_options_from_world(world: &World) -> vor_sim::climate::ClimateOptions {
    let mut opts = vor_sim::climate::ClimateOptions::default();
    if world.coordinates.lat_t > 0.0 {
        opts.lat_t = world.coordinates.lat_t as f64;
        opts.lat_n = world.coordinates.lat_n as f64;
        opts.lat_s = world.coordinates.lat_s as f64;
    }
    if world.settings.height_exponent > 0 {
        opts.height_exponent = world.settings.height_exponent as f64;
    }
    if let Some(obj) = world.settings.options.as_object() {
        if let Some(v) = obj.get("temperatureEquator").and_then(|v| v.as_f64()) {
            opts.temperature_equator = v;
        }
        if let Some(v) = obj.get("temperatureNorthPole").and_then(|v| v.as_f64()) {
            opts.temperature_north_pole = v;
        }
        if let Some(v) = obj.get("temperatureSouthPole").and_then(|v| v.as_f64()) {
            opts.temperature_south_pole = v;
        }
        if let Some(v) = obj.get("prec").and_then(|v| v.as_f64()) {
            opts.precipitation = v;
        }
        if let Some(arr) = obj.get("winds").and_then(|v| v.as_array()) {
            for (i, v) in arr.iter().take(6).enumerate() {
                if let Some(deg) = v.as_f64() {
                    opts.winds[i] = deg;
                }
            }
        }
    }
    opts
}

/// Applies updated world climate & coordinate settings (FMG "Configure World"),
/// recomputing grid temperatures, precipitation, and pack biomes in place.
pub fn apply_world_climate(world: &mut World, climate: &vor_sim::climate::ClimateOptions) {
    let lat_n = climate.lat_n.clamp(-89.0, 90.0);
    let lat_s = climate.lat_s.clamp(-90.0, lat_n - 1.0);
    let lat_t = (lat_n - lat_s).max(1.0);
    let aspect = world.grid.width.max(1.0) as f64 / world.grid.height.max(1.0) as f64;
    let lon_t = (lat_t * aspect).min(360.0);

    world.coordinates.lat_n = lat_n as f32;
    world.coordinates.lat_s = lat_s as f32;
    world.coordinates.lat_t = lat_t as f32;
    world.coordinates.lon_l = (-lon_t / 2.0) as f32;
    world.coordinates.lon_r = (lon_t / 2.0) as f32;

    let mut effective = climate.clone();
    effective.lat_n = lat_n;
    effective.lat_s = lat_s;
    effective.lat_t = lat_t;

    if let Some(obj) = world.settings.options.as_object_mut() {
        obj.insert(
            "temperatureEquator".into(),
            serde_json::json!(effective.temperature_equator),
        );
        obj.insert(
            "temperatureNorthPole".into(),
            serde_json::json!(effective.temperature_north_pole),
        );
        obj.insert(
            "temperatureSouthPole".into(),
            serde_json::json!(effective.temperature_south_pole),
        );
        obj.insert("prec".into(), serde_json::json!(effective.precipitation));
        obj.insert("winds".into(), serde_json::json!(effective.winds));
    }

    vor_sim::climate::calculate_temperatures(&mut world.grid, &effective);
    vor_sim::climate::generate_precipitation(&mut world.grid, &effective, &world.header.seed);
    vor_sim::biomes::define_biomes(&mut world.pack, &world.grid);
}

/// Resamples `world.grid.cells.height` with an affine transform (submap zoom,
/// pan in % of map dimensions, rotation in degrees) and runs `reGraph`.
pub fn transform_heightmap(
    world: &mut World,
    scale: f32,
    dx_pct: f32,
    dy_pct: f32,
    angle_deg: f32,
    regenerate_all: bool,
) {
    let n = world.grid.points.len();
    if n == 0 || world.grid.cells.height.len() < n {
        return;
    }
    let w = world.grid.width.max(1.0);
    let h = world.grid.height.max(1.0);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let scale = scale.clamp(0.25, 8.0);
    let rad = -angle_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let shift_x = dx_pct / 100.0 * w;
    let shift_y = dy_pct / 100.0 * h;

    let cells_x = world.grid.cells_x.max(1) as usize;
    let cells_y = world.grid.cells_y.max(1) as usize;
    let old_h = world.grid.cells.height.clone();
    let mut new_h = vec![0u8; n];

    for (i, pt) in world.grid.points.iter().enumerate() {
        let rx = (pt[0] - cx - shift_x) / scale;
        let ry = (pt[1] - cy - shift_y) / scale;
        let sx = rx * cos_a - ry * sin_a + cx;
        let sy = rx * sin_a + ry * cos_a + cy;

        if sx < 0.0 || sx >= w || sy < 0.0 || sy >= h {
            new_h[i] = 0;
            continue;
        }
        let gx = ((sx / w) * cells_x as f32).floor() as usize;
        let gy = ((sy / h) * cells_y as f32).floor() as usize;
        let gx = gx.min(cells_x.saturating_sub(1));
        let gy = gy.min(cells_y.saturating_sub(1));
        let src = gy * cells_x + gx;
        new_h[i] = old_h.get(src).copied().unwrap_or(0);
    }

    world.grid.cells.height = new_h;
    rebuild_from_grid_heights(world, regenerate_all);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_request(seed: &str) -> NewMapRequest {
        NewMapRequest {
            seed: seed.to_string(),
            width: 500,
            height: 500,
            cells: 2000,
            template: Some("Archipelago".to_string()),
        }
    }

    #[test]
    fn native_generation_is_coherent_and_deterministic() {
        let request = small_request("test-seed");
        let world = generate_world(&request).expect("world");
        validate_world(&world).expect("coherent world");

        let again = generate_world(&request).expect("world again");
        assert_eq!(world.pack.cells.height, again.pack.cells.height);
        assert_eq!(world.pack.cells.biome, again.pack.cells.biome);
        assert_eq!(world.states.len(), again.states.len());
        assert_eq!(
            world.states.iter().map(|s| &s.name).collect::<Vec<_>>(),
            again.states.iter().map(|s| &s.name).collect::<Vec<_>>()
        );

        let mesh = landmass_mesh(&world);
        assert!(!mesh.vertices.is_empty(), "landmass mesh is empty");
        assert!(!mesh.indices.is_empty(), "landmass mesh has no triangles");

        let mut animator = vor_render::trade_animation::TradeAnimator::new(&world, 8);
        assert!(animator.batch_count() > 0, "no trade batches");
        let vertices = animator.update(0.016);
        assert_eq!(vertices.len(), 32);
        assert!(
            vertices.iter().any(|v| v.color[3] > 0.0),
            "trade markers are transparent"
        );
    }

    #[test]
    fn every_template_generates_a_renderable_world() {
        for template in vor_sim::heightmap::HeightmapTemplate::ALL {
            let request = NewMapRequest {
                seed: format!("template-{}", template.name()),
                width: 320,
                height: 320,
                cells: 1600,
                template: Some(template.name().to_string()),
            };
            let world =
                generate_world(&request).unwrap_or_else(|e| panic!("{}: {e}", template.name()));
            validate_world(&world).unwrap_or_else(|e| panic!("{}: {e}", template.name()));
            let mesh = landmass_mesh(&world);
            assert!(
                !mesh.indices.is_empty(),
                "{}: landmass mesh has no triangles",
                template.name()
            );
        }
    }

    #[test]
    fn heightmap_stamp_and_regraph_keep_world_valid() {
        let request = small_request("regraph-test");
        let mut world = generate_world(&request).expect("world");
        apply_heightmap_stamp(&mut world, "Hill", "1", "50", "40-60", "40-60", 1, false);
        validate_world(&world).expect("valid after Keep reGraph");
        let mesh = landmass_mesh(&world);
        assert!(!mesh.indices.is_empty());
    }

    #[test]
    fn climate_configurator_and_submap_transform_keep_world_valid() {
        let request = small_request("climate-transform-test");
        let mut world = generate_world(&request).expect("world");
        let mut climate = climate_options_from_world(&world);
        climate.temperature_equator = 32.0;
        climate.precipitation = 140.0;
        climate.lat_n = 70.0;
        climate.lat_s = -40.0;
        apply_world_climate(&mut world, &climate);
        assert!((world.coordinates.lat_n - 70.0).abs() < 0.01);
        validate_world(&world).expect("valid after apply_world_climate");

        transform_heightmap(&mut world, 1.5, 5.0, -5.0, 15.0, false);
        validate_world(&world).expect("valid after transform_heightmap");
    }
}
