//! Native world generation orchestration.
//!
//! Two phases, because geometry lives in `vor-import` (architecture rule: `vor-sim`
//! never depends on it):
//!
//! 1. [`prepare_grid`] runs on the jittered grid: heightmap → features markup →
//!    temperature → precipitation.
//! 2. The caller builds the pack with `vor-import::regraph::re_graph`.
//! 3. [`populate`] runs on the pack: features → rivers → biomes → cell ranking →
//!    cultures → burgs → states → religions → provinces → names.
//!
//! Everything is seeded: the same seed and options produce the same world.

use vor_core::entities::biome::Biome;
use vor_core::entities::burg::Burg;
use vor_core::entities::culture::Culture;
use vor_core::entities::deal::Deal;
use vor_core::entities::good::Good;
use vor_core::entities::market::Market;
use vor_core::entities::province::Province;
use vor_core::entities::religion::Religion;
use vor_core::entities::river::River;
use vor_core::entities::state::{GovernmentForm, State};
use vor_core::grid::Grid;
use vor_core::pack::Pack;

use crate::biomes::default_biomes;
use crate::biomes::define_biomes;
use crate::burgs::{generate_burgs, rank_cells, specify_burgs, BurgOptions};
use crate::climate::{calculate_temperatures, generate_precipitation, ClimateOptions};
use crate::cultures::generate_cultures;
use crate::features::{define_groups, markup_grid, markup_pack};
use crate::goods::{default_goods, place_bonus_goods};
use crate::heightmap::{HeightmapGenerator, HeightmapTemplate};
use crate::markets::generate_economy;
use crate::namebases_data::NAME_BASES;
use crate::namegen::NameGenerator;
use crate::provinces::generate_provinces;
use crate::religions::generate_religions;
use crate::river::RiverGenerator;
use crate::rng::Alea;
use crate::states::generate_states;

/// All knobs used by native generation (mirrors FMG's Options panel).
#[derive(Debug, Clone, PartialEq)]
pub struct WorldgenOptions {
    pub template: HeightmapTemplate,
    pub climate: ClimateOptions,
    pub burgs: BurgOptions,
    pub cultures_number: usize,
    pub religions_number: usize,
    pub provinces_ratio: f64,
    pub size_variety: f32,
    pub neutral_rate: f32,
    pub growth_rate: f32,
    /// Cells desired (Azgaar's `#pointsInput`, e.g. 10000).
    pub cells_desired: u32,
}

impl WorldgenOptions {
    /// Fixed defaults (safe for tests and the CLI).
    pub fn defaults() -> Self {
        Self {
            template: HeightmapTemplate::Continents,
            climate: ClimateOptions::default(),
            burgs: BurgOptions::default(),
            cultures_number: 12,
            religions_number: 6,
            provinces_ratio: 20.0,
            size_variety: 4.0,
            neutral_rate: 1.0,
            growth_rate: 1.5,
            cells_desired: 10000,
        }
    }

    /// FMG's `randomizeOptions()` with the same distributions, seeded.
    pub fn randomized(seed: &str, cells_desired: u32) -> Self {
        let mut rng = Alea::new(&format!("{seed}_options"));
        let templates = HeightmapTemplate::ALL;
        let template = *rng.ra(&templates).unwrap_or(&HeightmapTemplate::Continents);

        let climate = ClimateOptions {
            temperature_equator: rng.gauss(25.0, 7.0, 20.0, 35.0, 0),
            temperature_north_pole: rng.gauss(-25.0, 7.0, -40.0, 10.0, 0),
            temperature_south_pole: rng.gauss(-15.0, 7.0, -40.0, 10.0, 0),
            precipitation: rng.gauss(100.0, 40.0, 5.0, 500.0, 0),
            ..ClimateOptions::default()
        };

        let states_number = rng.gauss(18.0, 5.0, 2.0, 30.0, 0) as usize;
        let cultures_number = rng.gauss(12.0, 3.0, 5.0, 30.0, 0) as usize;
        let religions_number = rng.gauss(6.0, 3.0, 2.0, 10.0, 0) as usize;
        let provinces_ratio = rng.gauss(20.0, 10.0, 20.0, 100.0, 0);
        let size_variety = rng.gauss(4.0, 2.0, 0.0, 10.0, 1) as f32;
        let growth_rate = 1.0 + rng.next_f64();

        Self {
            template,
            climate,
            burgs: BurgOptions {
                states_number,
                towns_number: None,
            },
            cultures_number,
            religions_number,
            provinces_ratio,
            size_variety,
            neutral_rate: 1.0,
            growth_rate: growth_rate as f32,
            cells_desired,
        }
    }
}

/// Catalogs produced by [`populate`].
#[derive(Debug, Clone, Default)]
pub struct GeneratedCatalogs {
    pub biomes: Vec<Biome>,
    pub cultures: Vec<Culture>,
    pub burgs: Vec<Burg>,
    pub states: Vec<State>,
    pub religions: Vec<Religion>,
    pub provinces: Vec<Province>,
    pub rivers: Vec<River>,
    pub goods: Vec<Good>,
    pub markets: Vec<Market>,
    pub deals: Vec<Deal>,
}

/// Step 1 (grid): heightmap + feature markup + climate.
pub fn prepare_grid(
    grid: &mut Grid,
    template: HeightmapTemplate,
    climate: &ClimateOptions,
    seed: &str,
) {
    let points: Vec<[f64; 2]> = grid
        .points
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64])
        .collect();
    let neighbors = grid.vertices.cell_neighbors.clone();

    let heights = HeightmapGenerator::new(
        &points,
        &neighbors,
        grid.cells_x,
        grid.cells_y,
        grid.spacing as f64,
        grid.width as f64,
        grid.height as f64,
        grid.cells_desired,
        seed,
    )
    .from_template(template);

    grid.cells.height = heights;
    markup_grid(grid);
    calculate_temperatures(grid, climate);
    generate_precipitation(grid, climate, &format!("{seed}_prec"));
}

/// Step 3 (pack): full human geography + economy-less world.
pub fn populate(
    pack: &mut Pack,
    grid: &Grid,
    seed: &str,
    options: &WorldgenOptions,
    names: &mut NameGenerator,
) -> GeneratedCatalogs {
    init_pack_cells(pack);
    copy_grid_attributes(pack, grid);
    compute_cell_areas(pack);
    markup_pack(pack);

    let mut rivers = RiverGenerator::generate(pack, grid, true, &[]);
    let biomes = default_biomes();
    define_biomes(pack, grid);
    let goods = default_goods();
    place_bonus_goods(pack, grid, &biomes, &format!("{seed}_goods"));
    rank_cells(pack, &biomes);

    let mut cultures = generate_cultures(
        pack,
        &biomes,
        options.cultures_number,
        options.size_variety,
        options.neutral_rate,
        seed_u64(seed, "cultures"),
    );
    assign_culture_names(&mut cultures, names, seed);
    rename_rivers(&mut rivers, pack, &cultures, names, seed);

    let mut burgs = generate_burgs(
        pack,
        &cultures,
        &options.burgs,
        seed_u64(seed, "burgs"),
        names,
    );

    let mut states = generate_states(
        pack,
        &mut burgs,
        &cultures,
        &biomes,
        options.size_variety,
        options.growth_rate,
        seed_u64(seed, "states"),
    );

    let mut religions = generate_religions(
        pack,
        &cultures,
        options.religions_number,
        options.growth_rate,
        options.size_variety,
        seed_u64(seed, "religions"),
    );

    let mut provinces = generate_provinces(
        pack,
        &states,
        &mut burgs,
        options.provinces_ratio,
        seed_u64(seed, "provinces"),
    );

    assign_ports(pack, &mut burgs);
    specify_burgs(pack, &mut burgs, seed_u64(seed, "burgs_specify"));
    let (markets, deals) = generate_economy(pack, &mut burgs, &goods, &states, seed);
    compute_state_poles(pack, &mut states);
    compute_province_poles(pack, &mut provinces);
    rename_states(&mut states, &cultures, names, seed);
    rename_provinces(&mut provinces, &states, &cultures, names, seed);
    rename_religions(&mut religions, pack, &cultures, names, seed);
    define_groups(pack, grid.points.len());

    GeneratedCatalogs {
        biomes,
        cultures,
        burgs,
        states,
        religions,
        provinces,
        rivers,
        goods,
        markets,
        deals,
    }
}

/// Marks coastal burgs as ports (adjacent water feature). Called before
/// `specify_burgs`, which derives the burg type from the port flag.
fn assign_ports(pack: &Pack, burgs: &mut [Burg]) {
    for burg in burgs.iter_mut().filter(|b| b.id != 0 && !b.removed) {
        let cell = burg.cell as usize;
        if pack.cells.height.get(cell).copied().unwrap_or(0) < 20
            || pack.cells.water_type.get(cell).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let Some(neighbors) = pack.cells.adjacency.get(cell) else {
            continue;
        };
        let water_feature = neighbors
            .iter()
            .copied()
            .find(|&n| pack.cells.height.get(n as usize).copied().unwrap_or(0) < 20)
            .and_then(|n| pack.cells.feature_id.get(n as usize).copied());
        if let Some(feature) = water_feature {
            burg.port_feature = Some(feature as u32);
        }
    }
}

fn seed_u64(seed: &str, salt: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.bytes().chain(salt.bytes()) {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn init_pack_cells(pack: &mut Pack) {
    let n = pack.points.len();
    let cells = &mut pack.cells;
    cells.biome = vec![0; n];
    cells.burg = vec![0; n];
    cells.confluence = vec![0; n];
    cells.culture = vec![0; n];
    cells.flux = vec![0; n];
    cells.population = vec![0.0; n];
    cells.river = vec![0; n];
    cells.score = vec![0; n];
    cells.state = vec![0; n];
    cells.religion = vec![0; n];
    cells.province = vec![0; n];
    cells.good = vec![0; n];
    cells.market = vec![0; n];
    cells.routes = vec![Default::default(); n];
    cells.feature_id = vec![0; n];
    cells.water_type = vec![0; n];
    cells.area_px = vec![0; n];
}

fn copy_grid_attributes(pack: &mut Pack, grid: &Grid) {
    for cell in 0..pack.points.len() {
        let grid_id = pack.cells.grid_id.get(cell).copied().unwrap_or(0) as usize;
        pack.cells.feature_id[cell] = grid.cells.feature_id.get(grid_id).copied().unwrap_or(0);
        pack.cells.water_type[cell] = grid.cells.water_type.get(grid_id).copied().unwrap_or(0);
    }
}

/// `cells.area` — absolute Voronoi polygon area per pack cell.
fn compute_cell_areas(pack: &mut Pack) {
    let vertices = &pack.vertices;
    for cell in 0..pack.points.len() {
        let Some(ring) = vertices.cell_rings.get(cell) else {
            continue;
        };
        if ring.len() < 3 {
            continue;
        }
        let mut area = 0.0f64;
        let mut previous = vertices
            .positions
            .get(*ring.last().unwrap_or(&0) as usize)
            .copied()
            .unwrap_or([0.0, 0.0]);
        for &v in ring {
            let current = vertices
                .positions
                .get(v as usize)
                .copied()
                .unwrap_or([0.0, 0.0]);
            area += previous[0] as f64 * current[1] as f64 - current[0] as f64 * previous[1] as f64;
            previous = current;
        }
        let area = (area / 2.0).abs();
        pack.cells.area_px[cell] = area.min(u16::MAX as f64) as u16;
    }
}

fn assign_culture_names(cultures: &mut [Culture], names: &mut NameGenerator, seed: &str) {
    let mut rng = Alea::new(&format!("{seed}_culture_names"));
    let count = names.base_count().max(1);
    for (index, culture) in cultures.iter_mut().enumerate() {
        if culture.id == 0 {
            continue;
        }
        let base = (index - 1 + (rng.rand(0.0, count as f64 - 1.0) as usize)) % count;
        culture.namebase_id = base as u16;
        culture.name = names.culture_name(base, &mut rng);
    }
}

fn base_for_culture(cultures: &[Culture], culture_id: u16, names: &NameGenerator) -> usize {
    let base = cultures
        .iter()
        .find(|c| c.id == culture_id)
        .map(|c| c.namebase_id as usize)
        .unwrap_or(0);
    if base < names.base_count() {
        base
    } else {
        (culture_id as usize) % names.base_count().max(1)
    }
}

/// Discrete pole of inaccessibility: the cell of the territory farthest from
/// any cell outside it (state/province border or map edge). This approximates
/// Mapbox's `polylabel` on the territory polygon and keeps labels inside the
/// area, unlike a plain centroid.
fn pole_of_inaccessibility(pack: &Pack, ids: &[u16], id: u16) -> Option<usize> {
    let n = ids.len();
    let mut distance = vec![-1i32; n];
    let mut queue = std::collections::VecDeque::new();

    for cell in 0..n {
        if ids[cell] != id {
            continue;
        }
        let is_boundary = match pack.cells.adjacency.get(cell) {
            Some(neighbors) => {
                neighbors.len() < 3
                    || neighbors
                        .iter()
                        .any(|&neighbor| ids.get(neighbor as usize).copied() != Some(id))
            }
            None => true,
        };
        if is_boundary {
            distance[cell] = 0;
            queue.push_back(cell);
        }
    }

    let mut farthest = queue.front().copied()?;
    while let Some(cell) = queue.pop_front() {
        farthest = cell;
        let Some(neighbors) = pack.cells.adjacency.get(cell) else {
            continue;
        };
        for &neighbor in neighbors {
            let neighbor = neighbor as usize;
            if neighbor >= n || ids[neighbor] != id || distance[neighbor] >= 0 {
                continue;
            }
            distance[neighbor] = distance[cell] + 1;
            queue.push_back(neighbor);
        }
    }
    Some(farthest)
}

fn compute_state_poles(pack: &Pack, states: &mut [State]) {
    let ids = &pack.cells.state;
    for state in states.iter_mut() {
        if state.id == 0 || state.removed {
            continue;
        }
        if let Some(cell) = pole_of_inaccessibility(pack, ids, state.id) {
            state.pole_of_inaccessibility = pack.points.get(cell).copied().unwrap_or([0.0, 0.0]);
        }
    }
}

fn compute_province_poles(pack: &Pack, provinces: &mut [Province]) {
    let ids = &pack.cells.province;
    for province in provinces.iter_mut() {
        if province.id == 0 || province.removed {
            continue;
        }
        if let Some(cell) = pole_of_inaccessibility(pack, ids, province.id) {
            province.pole_of_inaccessibility = pack.points.get(cell).copied().unwrap_or([0.0, 0.0]);
        }
    }
}

fn rename_rivers(
    rivers: &mut [River],
    pack: &Pack,
    cultures: &[Culture],
    names: &mut NameGenerator,
    seed: &str,
) {
    let mut rng = Alea::new(&format!("{seed}_river_names"));
    for river in rivers.iter_mut() {
        if !river.name.is_empty() {
            continue;
        }
        let culture_id = pack
            .cells
            .culture
            .get(river.mouth_cell as usize)
            .or_else(|| pack.cells.culture.get(river.source_cell as usize))
            .copied()
            .unwrap_or(0);
        let base = base_for_culture(cultures, culture_id, names);
        river.name = names.culture_name(base, &mut rng);
        if river.type_name.is_empty() {
            river.type_name = "River".to_string();
        }
    }
}

fn rename_states(
    states: &mut [State],
    cultures: &[Culture],
    names: &mut NameGenerator,
    seed: &str,
) {
    let mut rng = Alea::new(&format!("{seed}_state_names"));
    for state in states.iter_mut() {
        if state.id == 0 || state.removed {
            continue;
        }
        let base = base_for_culture(cultures, state.culture, names);
        let name = names.state_name(base, &mut rng);
        let form = match rng.rand(0.0, 3.0) as u32 {
            0 => GovernmentForm::Monarchy,
            1 => GovernmentForm::Republic,
            2 => GovernmentForm::Theocracy,
            _ => GovernmentForm::Union,
        };
        state.form = form;
        state.sales_tax = match form {
            GovernmentForm::Monarchy => 0.1,
            GovernmentForm::Republic => 0.05,
            GovernmentForm::Theocracy => 0.2,
            GovernmentForm::Union => 0.1,
            GovernmentForm::Anarchy => 0.0,
        };
        state.full_name = match form {
            GovernmentForm::Monarchy => format!("Kingdom of {name}"),
            GovernmentForm::Republic => format!("Republic of {name}"),
            GovernmentForm::Theocracy => format!("Theocracy of {name}"),
            GovernmentForm::Union => format!("Union of {name}"),
            GovernmentForm::Anarchy => name.clone(),
        };
        state.name = name;
    }
}

fn rename_provinces(
    provinces: &mut [Province],
    states: &[State],
    cultures: &[Culture],
    names: &mut NameGenerator,
    seed: &str,
) {
    let mut rng = Alea::new(&format!("{seed}_province_names"));
    for province in provinces.iter_mut() {
        if province.id == 0 || province.removed {
            continue;
        }
        let culture_id = states
            .iter()
            .find(|s| s.id == province.state)
            .map(|s| s.culture)
            .unwrap_or(0);
        let base = base_for_culture(cultures, culture_id, names);
        province.name = names.state_name(base, &mut rng);
    }
}

fn rename_religions(
    religions: &mut [Religion],
    pack: &Pack,
    cultures: &[Culture],
    names: &mut NameGenerator,
    seed: &str,
) {
    let mut rng = Alea::new(&format!("{seed}_religion_names"));
    for religion in religions.iter_mut() {
        if religion.id == 0 || religion.removed {
            continue;
        }
        let culture_id = pack
            .cells
            .culture
            .get(religion.center_cell as usize)
            .copied()
            .unwrap_or(0);
        let base = base_for_culture(cultures, culture_id, names);
        let root = names.culture_name(base, &mut rng);
        religion.name = match religion.kind {
            vor_core::entities::religion::ReligionType::Folk => format!("{root} Faith"),
            vor_core::entities::religion::ReligionType::Organized => format!("{root}ism"),
            vor_core::entities::religion::ReligionType::Cult => format!("Cult of {root}"),
            vor_core::entities::religion::ReligionType::Heresy => format!("{root} Heresy"),
        };
    }
}

/// Builds the `world.namebases` catalog from the embedded Azgaar name bases.
pub fn namebase_catalog() -> Vec<vor_core::entities::namebase::NameBase> {
    NAME_BASES
        .iter()
        .enumerate()
        .map(|(id, base)| vor_core::entities::namebase::NameBase {
            id: id as u16,
            name: base.name.to_string(),
            min_length: base.min,
            max_length: base.max,
            d: base.duplicate.to_string(),
            m: format!("{}", base.multi_word),
            b: base.base.to_string(),
            multiword_probability: Some(base.multi_word as f32),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_deterministic() {
        let a = WorldgenOptions::randomized("42", 10000);
        let b = WorldgenOptions::randomized("42", 10000);
        assert_eq!(a, b);
        assert!((2..=30).contains(&a.burgs.states_number));
        assert!((5..=30).contains(&a.cultures_number));
    }

    #[test]
    fn namebase_catalog_is_complete() {
        let catalog = namebase_catalog();
        assert_eq!(catalog.len(), NAME_BASES.len());
        assert_eq!(catalog[0].name, "German");
        assert!(!catalog[0].b.is_empty());
    }
}
