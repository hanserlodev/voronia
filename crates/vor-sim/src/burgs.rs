//! Native burg (settlement) generation — port of FMG `rankCells()` and
//! `src/generators/burgs-generator.ts` (`generate`, `specify`).
//!
//! `rank_cells` computes cell suitability and rural population (used by cultures,
//! religions and burg placement). `generate_burgs` places capitals (one per state)
//! and towns using the cell scores, with deterministic spacing and naming.

use rand::Rng;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;
use vor_core::entities::biome::Biome;
use vor_core::entities::burg::Burg;
use vor_core::entities::culture::CultureType;
use vor_core::feature::FeatureType;
use vor_core::pack::Pack;

use crate::namegen::NameGenerator;
use crate::rng::{normalize, rn, Alea};

/// Suitability modifiers by water feature (`scoreMap` in `rankCells`).
fn lake_score(group: &str) -> f64 {
    match group {
        "freshwater" => 30.0,
        "salt" => 10.0,
        "frozen" => 1.0,
        "dry" => -5.0,
        "sinkhole" => -5.0,
        "lava" => -30.0,
        _ => 0.0,
    }
}

/// `rankCells()` — fills `pack.cells.score` (suitability) and `pack.cells.population`.
pub fn rank_cells(pack: &mut Pack, biomes: &[Biome]) {
    let n = pack.points.len();
    if n == 0 {
        return;
    }
    let mean_flux = median(pack.cells.flux.iter().copied().filter(|&f| f > 0));
    let max_flux = pack.cells.flux.iter().copied().max().unwrap_or(0) as f64
        + pack.cells.confluence.iter().copied().max().unwrap_or(0) as f64;
    let mean_area = {
        let sum: f64 = pack.cells.area_px.iter().map(|&a| a as f64).sum();
        if sum > 0.0 {
            sum / n as f64
        } else {
            1.0
        }
    };

    let harbor_info = harbor_cells(pack);
    pack.cells.score = vec![0u16; n];
    pack.cells.population = vec![0f32; n];

    for cell in 0..n {
        let height = pack.cells.height.get(cell).copied().unwrap_or(0);
        if height < 20 {
            continue;
        }
        let biome = pack.cells.biome.get(cell).copied().unwrap_or(0) as usize;
        let habitability = biomes
            .get(biome)
            .map(|b| b.habitability as f64)
            .unwrap_or(0.0);
        let mut score = habitability;
        if score == 0.0 {
            continue;
        }

        let flux = pack.cells.flux.get(cell).copied().unwrap_or(0) as f64
            + pack.cells.confluence.get(cell).copied().unwrap_or(0) as f64;
        if mean_flux > 0.0 {
            score += normalize(flux, mean_flux, max_flux) * 250.0;
        }
        score -= (height as f64 - 50.0) / 5.0;

        if pack.cells.water_type.get(cell).copied().unwrap_or(0) == 1 {
            if pack.cells.river.get(cell).copied().unwrap_or(0) != 0 {
                score += 15.0;
            }
            if let Some(&(haven, harbor)) = harbor_info.get(cell) {
                let feature = pack
                    .cells
                    .feature_id
                    .get(haven as usize)
                    .and_then(|&id| pack.features.get(id as usize));
                match feature.map(|f| f.kind) {
                    Some(FeatureType::Lake) => {
                        let group = feature
                            .and_then(|f| f.lake_group)
                            .map(|g| format!("{g:?}").to_lowercase())
                            .unwrap_or_default();
                        score += lake_score(&group);
                    }
                    _ => {
                        score += 5.0;
                        if harbor == 1 {
                            score += 20.0;
                        }
                    }
                }
            }
        }

        // FMG stores `cells.s = score / 5` in an `Int16Array`; on small or
        // desert-heavy maps this truncates to 0 and leaves no populated cells.
        // Keep at least 1 for any positive-score land cell so cultures/burgs
        // can always be placed.
        let suitability = if score > 0.0 {
            ((score / 5.0) as u16).max(1)
        } else if habitability > 0.0 {
            // Harsh but habitable biome (e.g. the Taklamakan plateau): keep at
            // least one population point so the world still gets cultures.
            1
        } else {
            0
        };
        pack.cells.score[cell] = suitability;
        pack.cells.population[cell] = if suitability > 0 {
            suitability as f32 * pack.cells.area_px.get(cell).copied().unwrap_or(0) as f32
                / mean_area as f32
        } else {
            0.0
        };
    }

    // Extreme worlds (e.g. an all-glacier Taklamakan run) can end up with no
    // habitable cell at all. Give every land cell a minimal score so cultures,
    // states and burgs can still be generated.
    if pack.cells.score.iter().all(|&score| score == 0) {
        for cell in 0..n {
            if pack.cells.height.get(cell).copied().unwrap_or(0) >= 20 {
                pack.cells.score[cell] = 1;
                pack.cells.population[cell] =
                    pack.cells.area_px.get(cell).copied().unwrap_or(0) as f32 / mean_area as f32;
            }
        }
    }
}

fn median(values: impl Iterator<Item = u16>) -> f64 {
    let mut v: Vec<u16> = values.collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable();
    let mid = v.len() / 2;
    if v.len().is_multiple_of(2) {
        (v[mid - 1] as f64 + v[mid] as f64) / 2.0
    } else {
        v[mid] as f64
    }
}

/// Nearest adjacent water cell (`haven`) and number of adjacent water cells (`harbor`).
fn harbor_cells(pack: &Pack) -> Vec<(u32, u32)> {
    let n = pack.points.len();
    let mut result: Vec<(u32, u32)> = vec![(0, 0); n];
    for (cell, slot) in result.iter_mut().enumerate() {
        if pack.cells.height.get(cell).copied().unwrap_or(0) < 20 {
            continue;
        }
        let Some(neighbors) = pack.cells.adjacency.get(cell) else {
            continue;
        };
        let water: Vec<u32> = neighbors
            .iter()
            .copied()
            .filter(|&c| pack.cells.height.get(c as usize).copied().unwrap_or(0) < 20)
            .collect();
        if water.is_empty() {
            continue;
        }
        let [x, y] = pack.points.get(cell).copied().unwrap_or([0.0, 0.0]);
        let mut best = water[0];
        let mut best_dist = f64::INFINITY;
        for &candidate in &water {
            let [cx, cy] = pack
                .points
                .get(candidate as usize)
                .copied()
                .unwrap_or([0.0, 0.0]);
            let dx = (x - cx) as f64;
            let dy = (y - cy) as f64;
            let dist = dx * dx + dy * dy;
            if dist < best_dist {
                best_dist = dist;
                best = candidate;
            }
        }
        *slot = (best, water.len() as u32);
    }
    result
}

/// Options for native burg placement.
#[derive(Debug, Clone, PartialEq)]
pub struct BurgOptions {
    /// Number of capitals/states (`#statesNumber`). Reduced automatically when
    /// there are not enough populated cells.
    pub states_number: usize,
    /// Number of towns; `None` = FMG auto (`populated / 5 / (cells/10000)^0.8`).
    pub towns_number: Option<usize>,
}

impl Default for BurgOptions {
    fn default() -> Self {
        Self {
            states_number: 18,
            towns_number: None,
        }
    }
}

/// `Burgs.generate()` — fills `pack.burgs`, `pack.cells.burg`, `pack.burgs[i].state`.
///
/// Names come from each culture's `namebase_id`; if that is unset (native
/// cultures), a deterministic base is derived from the culture id.
pub fn generate_burgs(
    pack: &mut Pack,
    cultures: &[vor_core::entities::culture::Culture],
    options: &BurgOptions,
    seed: u64,
    names: &mut NameGenerator,
) -> Vec<Burg> {
    let n = pack.points.len();
    let mut rng = Pcg64Mcg::seed_from_u64(seed);
    let mut burgs: Vec<Burg> = vec![Burg::placeholder()];
    pack.cells.burg = vec![0u16; n];
    if n == 0 {
        return burgs;
    }

    let populated: Vec<usize> = (0..n)
        .filter(|&i| {
            pack.cells.score.get(i).copied().unwrap_or(0) > 0
                && pack.cells.culture.get(i).copied().unwrap_or(0) != 0
        })
        .collect();
    if populated.is_empty() {
        return burgs;
    }

    let mut capitals_number = options.states_number;
    if populated.len() < capitals_number * 10 {
        capitals_number = populated.len() / 10;
    }
    capitals_number = capitals_number.max(1);

    let width = pack.points.iter().map(|p| p[0]).fold(0.0f32, f32::max);
    let height = pack.points.iter().map(|p| p[1]).fold(0.0f32, f32::max);
    let mut spacing = (width as f64 + height as f64) / 2.0 / capitals_number as f64;

    let base_for = |culture_id: u16, names: &NameGenerator| -> usize {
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
    };

    // Capitals: randomized scores, spacing enforced by a linear scan (the burg
    // count is small, so a quadtree is unnecessary).
    for _attempt in 0..40 {
        burgs.truncate(1);
        pack.cells.burg = vec![0u16; n];
        let mut score: Vec<i32> = pack.cells.score.iter().map(|&s| s as i32).collect();
        for s in &mut score {
            *s = (*s as f64 * (0.5 + rng.gen::<f64>() * 0.5)) as i32;
        }
        let mut sorted = populated.clone();
        sorted.sort_by_key(|&cell| -score[cell]);

        let mut placed: Vec<usize> = Vec::new();
        for &cell in &sorted {
            if burgs.len() > capitals_number {
                break;
            }
            let [x, y] = pack.points[cell];
            if placed.iter().any(|&other| {
                let [ox, oy] = pack.points[other];
                let dx = (x - ox) as f64;
                let dy = (y - oy) as f64;
                (dx * dx + dy * dy).sqrt() < spacing
            }) {
                continue;
            }
            placed.push(cell);
            let id = burgs.len() as u16;
            let culture_id = pack.cells.culture.get(cell).copied().unwrap_or(0);
            let base = base_for(culture_id, names);
            let mut alea = Alea::new(&format!("{seed}_burg{id}"));
            let name = names.get_base_short(base, &mut alea);
            burgs.push(Burg {
                id,
                name,
                cell: cell as u32,
                position: [x, y],
                culture: culture_id,
                state: id,
                feature: pack.cells.feature_id.get(cell).copied().unwrap_or(0) as u32,
                is_capital: true,
                group: "capital".to_string(),
                ..Burg::placeholder()
            });
            pack.cells.burg[cell] = id;
        }
        if burgs.len() > capitals_number {
            break;
        }
        spacing /= 1.2;
    }

    // Towns: auto count from populated cells, Gaussian-randomized score.
    let towns_number = options.towns_number.unwrap_or_else(|| {
        ((populated.len() as f64 / 5.0) / (n as f64 / 10000.0).powf(0.8)).round() as usize
    });
    let mut town_score: Vec<i32> = pack.cells.score.iter().map(|&s| s as i32).collect();
    let mut town_rng = Alea::new(&format!("{seed}_towns"));
    for s in &mut town_score {
        *s = (*s as f64 * town_rng.gauss(1.0, 3.0, 0.0, 20.0, 3)) as i32;
    }
    let mut sorted = populated.clone();
    sorted.sort_by_key(|&cell| -town_score[cell]);

    let mut town_spacing =
        (width as f64 + height as f64) / 150.0 / ((towns_number as f64).max(1.0).powf(0.7) / 66.0);
    let mut added = 0usize;
    while added < towns_number && town_spacing > 1.0 {
        for &cell in &sorted {
            if added >= towns_number {
                break;
            }
            if pack.cells.burg.get(cell).copied().unwrap_or(0) != 0 {
                continue;
            }
            let [x, y] = pack.points[cell];
            let min_spacing = town_spacing * town_rng.gauss(1.0, 0.3, 0.2, 2.0, 2);
            let too_close = burgs.iter().skip(1).any(|b| {
                let dx = (x - b.position[0]) as f64;
                let dy = (y - b.position[1]) as f64;
                (dx * dx + dy * dy).sqrt() < min_spacing
            });
            if too_close {
                continue;
            }
            let id = burgs.len() as u16;
            let culture_id = pack.cells.culture.get(cell).copied().unwrap_or(0);
            let base = base_for(culture_id, names);
            let mut alea = Alea::new(&format!("{seed}_burg{id}"));
            let name = names.get_base(base, None, None, None, &mut alea);
            burgs.push(Burg {
                id,
                name,
                cell: cell as u32,
                position: [x, y],
                culture: culture_id,
                state: 0,
                feature: pack.cells.feature_id.get(cell).copied().unwrap_or(0) as u32,
                is_capital: false,
                ..Burg::placeholder()
            });
            pack.cells.burg[cell] = id;
            added += 1;
        }
        town_spacing *= 0.5;
    }

    burgs
}

/// `Burgs.specify()` (population + group) — called after states exist.
pub fn specify_burgs(pack: &mut Pack, burgs: &mut [Burg], seed: u64) {
    let mut rng = Pcg64Mcg::seed_from_u64(seed);
    for burg in burgs.iter_mut().skip(1) {
        if burg.removed {
            continue;
        }
        let cell = burg.cell as usize;
        let mut population = pack.cells.score.get(cell).copied().unwrap_or(0) as f64 / 5.0;
        if burg.is_capital {
            population *= 1.5;
        }
        population *= rng.gen::<f64>() * 0.5 + 0.75;
        population += ((burg.id % 100) as f64 - (cell % 100) as f64) / 1000.0;
        burg.population = rn(population.max(0.01), 3) as f32;

        burg.kind = burg_type(pack, cell, burg.port_feature.is_some());
        burg.group = if burg.is_capital {
            "capital".to_string()
        } else if burg.population >= 5.0 {
            "city".to_string()
        } else if burg.population <= 0.1 {
            "hamlet".to_string()
        } else if burg.population < 2.0 {
            "village".to_string()
        } else {
            "town".to_string()
        };
    }
}

fn burg_type(pack: &Pack, cell: usize, port: bool) -> CultureType {
    if port {
        return CultureType::Naval;
    }
    if pack.cells.height.get(cell).copied().unwrap_or(0) > 60 {
        return CultureType::Highland;
    }
    if pack.cells.river.get(cell).copied().unwrap_or(0) != 0 {
        return CultureType::River;
    }
    let biome = pack.cells.biome.get(cell).copied().unwrap_or(0);
    let population = pack.cells.population.get(cell).copied().unwrap_or(0.0);
    if population < 5.0 {
        if (1..=4).contains(&biome) {
            return CultureType::Nomadic;
        }
        if (5..10).contains(&biome) {
            return CultureType::Hunting;
        }
    }
    CultureType::Generic
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_matches_expected() {
        assert_eq!(median([1u16, 3, 2].into_iter()), 2.0);
        assert_eq!(median([1u16, 2, 3, 4].into_iter()), 2.5);
        assert_eq!(median(std::iter::empty()), 0.0);
    }
}
