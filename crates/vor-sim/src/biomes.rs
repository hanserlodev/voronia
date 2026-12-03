//! Native biome classification — port of FMG `src/generators/biomes.ts`
//! (`Biomes.getDefault()` + `Biomes.define()`).
//!
//! The default catalog (names, colors, habitability, movement cost and the
//! moisture × temperature matrix) is copied verbatim. Classification uses the
//! generated `grid.cells.temperature` / `grid.cells.precipitation` and the packed
//! river/flux data, exactly like the original.

use vor_core::entities::biome::Biome;
use vor_core::grid::Grid;
use vor_core::pack::Pack;

use crate::rng::rn;

const MIN_LAND_HEIGHT: u8 = 20;

/// `Biomes.getDefault()` — the 13 base biomes in Azgaar order.
pub fn default_biomes() -> Vec<Biome> {
    const NAMES: [&str; 13] = [
        "Marine",
        "Hot desert",
        "Cold desert",
        "Savanna",
        "Grassland",
        "Tropical seasonal forest",
        "Temperate deciduous forest",
        "Tropical rainforest",
        "Temperate rainforest",
        "Taiga",
        "Tundra",
        "Glacier",
        "Wetland",
    ];
    const COLORS: [&str; 13] = [
        "#466eab", "#fbe79f", "#b5b887", "#d2d082", "#c8d68f", "#b6d95d", "#29bc56", "#7dcb35",
        "#409c43", "#4b6b32", "#96784b", "#d5e7eb", "#0b9131",
    ];
    const HABITABILITY: [f32; 13] = [
        0.0, 4.0, 10.0, 22.0, 30.0, 50.0, 100.0, 80.0, 90.0, 12.0, 4.0, 0.0, 12.0,
    ];
    const COST: [f32; 13] = [
        10.0, 200.0, 150.0, 60.0, 50.0, 70.0, 70.0, 80.0, 90.0, 200.0, 1000.0, 5000.0, 150.0,
    ];

    (0..13)
        .map(|i| Biome {
            id: i as u8,
            color: COLORS[i].to_string(),
            habitability: HABITABILITY[i],
            move_cost: COST[i],
            name: NAMES[i].to_string(),
        })
        .collect()
}

/// `biomesData.biomesMatrix`: moisture band `[0-4] × temperature band [0-25]`.
const BIOMES_MATRIX: [&[u8; 26]; 5] = [
    &[
        1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 10,
    ],
    &[
        3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 9, 9, 9, 9, 10, 10, 10,
    ],
    &[
        5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 9, 9, 9, 9, 9, 10, 10, 10,
    ],
    &[
        5, 6, 6, 6, 6, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 9, 10, 10, 10,
    ],
    &[
        7, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 9, 9, 10, 10,
    ],
];

fn is_wetland(moisture: f64, temperature: f64, height: u8) -> bool {
    if temperature <= -2.0 {
        return false;
    }
    if moisture > 40.0 && height < 25 {
        return true;
    }
    if moisture > 24.0 && height > 24 && height < 60 {
        return true;
    }
    false
}

/// `Biomes.getId(moisture, temperature, height, hasRiver)`.
pub fn biome_id(moisture: f64, temperature: f64, height: u8, has_river: bool) -> u8 {
    if height < MIN_LAND_HEIGHT {
        return 0;
    }
    if temperature < -5.0 {
        return 11;
    }
    if temperature >= 25.0 && !has_river && moisture < 8.0 {
        return 1;
    }
    if is_wetland(moisture, temperature, height) {
        return 12;
    }

    let moisture_band = ((moisture / 5.0) as usize).min(4);
    let temperature_band = (20.0 - temperature).clamp(0.0, 25.0) as usize;
    BIOMES_MATRIX[moisture_band][temperature_band]
}

/// `Biomes.define()` — fills `pack.cells.biome`.
pub fn define_biomes(pack: &mut Pack, grid: &Grid) {
    let n = pack.points.len();
    let heights = &pack.cells.height;
    let grid_ids = &pack.cells.grid_id;

    let temperature = |cell: usize| -> f64 {
        grid_ids
            .get(cell)
            .and_then(|&g| grid.cells.temperature.get(g as usize))
            .copied()
            .unwrap_or(0) as f64
    };
    let precipitation = |cell: usize| -> f64 {
        grid_ids
            .get(cell)
            .and_then(|&g| grid.cells.precipitation.get(g as usize))
            .copied()
            .unwrap_or(0) as f64
    };

    pack.cells.biome = vec![0u8; n];
    for cell in 0..n {
        let height = heights.get(cell).copied().unwrap_or(0);
        let moisture = if height < MIN_LAND_HEIGHT {
            0.0
        } else {
            let has_river = pack.cells.river.get(cell).copied().unwrap_or(0) != 0;
            let mut moisture = precipitation(cell);
            if has_river {
                moisture +=
                    (pack.cells.flux.get(cell).copied().unwrap_or(0) as f64 / 10.0).max(2.0);
            }
            let neighbors = pack.cells.adjacency.get(cell);
            let mut sum = moisture;
            let mut count = 1.0;
            if let Some(neighbors) = neighbors {
                for &neighbor in neighbors {
                    let neighbor = neighbor as usize;
                    if heights.get(neighbor).copied().unwrap_or(0) >= MIN_LAND_HEIGHT {
                        sum += precipitation(neighbor);
                        count += 1.0;
                    }
                }
            }
            rn(4.0 + sum / count, 0)
        };
        let temperature = temperature(cell);
        let has_river = pack.cells.river.get(cell).copied().unwrap_or(0) != 0;
        pack.cells.biome[cell] = biome_id(moisture, temperature, height, has_river);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_catalog_matches_azgaar_size() {
        let biomes = default_biomes();
        assert_eq!(biomes.len(), 13);
        assert_eq!(biomes[0].name, "Marine");
        assert_eq!(biomes[6].move_cost, 70.0);
        assert_eq!(biomes[6].habitability, 100.0);
    }

    #[test]
    fn classification_thresholds() {
        assert_eq!(biome_id(30.0, 20.0, 10, false), 0);
        assert_eq!(biome_id(30.0, -10.0, 40, false), 11);
        assert_eq!(biome_id(2.0, 30.0, 40, false), 1);
        assert_eq!(biome_id(45.0, 20.0, 22, false), 12);
    }
}
