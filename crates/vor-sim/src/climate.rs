//! Native climate generation — port of FMG `calculateTemperatures()` and
//! `generatePrecipitation()` (`public/main.js:945-1150`).
//!
//! Both operate on the **grid** (not the pack). Temperature uses a latitude
//! gradient with a tropical band and a 6.5 °C/km altitude drop; precipitation
//! uses prevailing winds, latitude bands and orographic lift. The formulas and
//! wind band tables are copied literally so the generated `grid.cells.temp` /
//! `grid.cells.prec` match Azgaar for the same seed and options.

use vor_core::grid::Grid;

use crate::rng::{minmax, rn, Alea};

/// Climate options mirroring `options` in FMG (`public/main.js:158-170`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClimateOptions {
    pub temperature_equator: f64,
    pub temperature_north_pole: f64,
    pub temperature_south_pole: f64,
    pub height_exponent: f64,
    /// `options.prec` (100 = normal).
    pub precipitation: f64,
    pub winds: [f64; 6],
    /// `MapCoordinates.latT` (latitudinal span of the canvas).
    pub lat_t: f64,
    /// `MapCoordinates.latN` (northern edge).
    pub lat_n: f64,
    /// `MapCoordinates.latS` (southern edge).
    pub lat_s: f64,
}

impl Default for ClimateOptions {
    fn default() -> Self {
        Self {
            temperature_equator: 27.0,
            temperature_north_pole: -30.0,
            temperature_south_pole: -15.0,
            height_exponent: 2.0,
            precipitation: 100.0,
            winds: [225.0, 45.0, 225.0, 315.0, 135.0, 315.0],
            lat_t: 180.0,
            lat_n: 90.0,
            lat_s: -90.0,
        }
    }
}

/// `calculateTemperatures()` — writes `grid.cells.temperature`.
pub fn calculate_temperatures(grid: &mut Grid, options: &ClimateOptions) {
    let n = grid.points.len();
    if n == 0 {
        return;
    }
    let cells_x = grid.cells_x.max(1) as usize;
    let graph_height = grid.height as f64;
    let tropics = [16.0_f64, -20.0];
    let tropical_gradient = 0.15;

    let temp_north_tropic = options.temperature_equator - tropics[0] * tropical_gradient;
    let northern_gradient =
        (temp_north_tropic - options.temperature_north_pole) / (90.0 - tropics[0]);
    let temp_south_tropic = options.temperature_equator + tropics[1] * tropical_gradient;
    let southern_gradient =
        (temp_south_tropic - options.temperature_south_pole) / (90.0 + tropics[1]);

    let sea_level_temp = |latitude: f64| -> f64 {
        let is_tropical = (-20.0..=16.0).contains(&latitude);
        if is_tropical {
            return options.temperature_equator - latitude.abs() * tropical_gradient;
        }
        if latitude > 0.0 {
            temp_north_tropic - (latitude - tropics[0]) * northern_gradient
        } else {
            temp_south_tropic + (latitude - tropics[1]) * southern_gradient
        }
    };

    let altitude_drop = |height: u8| -> f64 {
        if height < 20 {
            return 0.0;
        }
        let h = (height as f64 - 18.0).powf(options.height_exponent);
        rn((h / 1000.0) * 6.5, 0)
    };

    grid.cells.temperature = vec![0i8; n];
    let mut row = 0;
    while row < n {
        let y = grid.points[row][1] as f64;
        let row_latitude = options.lat_n - (y / graph_height) * options.lat_t;
        let temp_sea = sea_level_temp(row_latitude);
        let end = (row + cells_x).min(n);
        for cell in row..end {
            let height = grid.cells.height.get(cell).copied().unwrap_or(0);
            let value = minmax(temp_sea - altitude_drop(height), -128.0, 127.0);
            grid.cells.temperature[cell] = value as i8;
        }
        row += cells_x;
    }
}

/// `generatePrecipitation()` — writes `grid.cells.precipitation`.
pub fn generate_precipitation(grid: &mut Grid, options: &ClimateOptions, seed: &str) {
    let n = grid.points.len();
    if n == 0 {
        return;
    }
    let cells_x = grid.cells_x.max(1) as usize;
    let cells_y = grid.cells_y.max(1) as usize;

    let cells_number_modifier = (grid.cells_desired as f64 / 10000.0).powf(0.25);
    let prec_input_modifier = options.precipitation / 100.0;
    let modifier = cells_number_modifier * prec_input_modifier;

    let latitude_modifier = [
        4.0_f64, 2.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 3.0, 3.0, 2.0, 2.0, 1.0, 1.0, 1.0,
        0.5,
    ];

    let mut rng = Alea::new(seed);
    let mut westerly: Vec<WindSource> = Vec::new();
    let mut easterly: Vec<WindSource> = Vec::new();
    let mut southerly = 0usize;
    let mut northerly = 0usize;

    for row in 0..cells_y {
        let lat = options.lat_n - (row as f64 / cells_y as f64) * options.lat_t;
        let lat_band = (((lat.abs() - 1.0) / 5.0) as i32).max(0) as usize;
        let lat_mod = latitude_modifier.get(lat_band).copied().unwrap_or(1.0);
        let wind_tier = (((lat - 89.0).abs() / 30.0) as usize).min(5);
        let angle = options.winds[wind_tier];

        let is_west = angle > 40.0 && angle < 140.0;
        let is_east = angle > 220.0 && angle < 320.0;
        let is_north = angle > 100.0 && angle < 260.0;
        let is_south = !(80.0..=280.0).contains(&angle);

        let start = row * cells_x;
        if is_west {
            westerly.push(WindSource {
                cell: start,
                lat_mod,
            });
        }
        if is_east {
            easterly.push(WindSource {
                cell: start + cells_x - 1,
                lat_mod,
            });
        }
        if is_north {
            northerly += 1;
        }
        if is_south {
            southerly += 1;
        }
    }

    grid.cells.precipitation = vec![0u16; n];

    if !westerly.is_empty() {
        pass_wind(
            grid,
            WindInput::Rows(&westerly),
            120.0 * modifier,
            1,
            cells_x,
            modifier,
            &mut rng,
        );
    }
    if !easterly.is_empty() {
        pass_wind(
            grid,
            WindInput::Rows(&easterly),
            120.0 * modifier,
            -1,
            cells_x,
            modifier,
            &mut rng,
        );
    }

    let vertical_total = southerly + northerly;
    if northerly > 0 && vertical_total > 0 {
        let band_n =
            (((options.lat_n.abs() - 1.0) / 5.0) as usize).min(latitude_modifier.len() - 1);
        let lat_mod_n = if options.lat_t > 60.0 {
            latitude_modifier.iter().sum::<f64>() / latitude_modifier.len() as f64
        } else {
            latitude_modifier[band_n]
        };
        let max_prec = (northerly as f64 / vertical_total as f64) * 60.0 * modifier * lat_mod_n;
        let sources: Vec<usize> = (0..cells_x).collect();
        pass_wind(
            grid,
            WindInput::Columns(&sources),
            max_prec,
            cells_x as isize,
            cells_y,
            modifier,
            &mut rng,
        );
    }

    if southerly > 0 && vertical_total > 0 {
        let band_s =
            (((options.lat_s.abs() - 1.0) / 5.0) as usize).min(latitude_modifier.len() - 1);
        let lat_mod_s = if options.lat_t > 60.0 {
            latitude_modifier.iter().sum::<f64>() / latitude_modifier.len() as f64
        } else {
            latitude_modifier[band_s]
        };
        let max_prec = (southerly as f64 / vertical_total as f64) * 60.0 * modifier * lat_mod_s;
        let sources: Vec<usize> = (n - cells_x..n).collect();
        pass_wind(
            grid,
            WindInput::Columns(&sources),
            max_prec,
            -(cells_x as isize),
            cells_y,
            modifier,
            &mut rng,
        );
    }
}

#[derive(Debug, Clone, Copy)]
struct WindSource {
    cell: usize,
    lat_mod: f64,
}

enum WindInput<'a> {
    Rows(&'a [WindSource]),
    Columns(&'a [usize]),
}

fn pass_wind(
    grid: &mut Grid,
    source: WindInput<'_>,
    max_prec_input: f64,
    next: isize,
    steps: usize,
    modifier: f64,
    rng: &mut Alea,
) {
    let mut max_prec = max_prec_input;
    let n = grid.points.len();
    let mut starts: Vec<(usize, Option<f64>)> = Vec::new();
    match source {
        WindInput::Rows(rows) => {
            for row in rows {
                starts.push((row.cell, Some(row.lat_mod)));
            }
        }
        WindInput::Columns(cols) => {
            for &col in cols {
                starts.push((col, None));
            }
        }
    }

    for (first, lat_mod) in starts {
        if let Some(lat_mod) = lat_mod {
            max_prec = (max_prec_input * lat_mod).min(255.0);
        }

        let first_height = grid.cells.height.get(first).copied().unwrap_or(0);
        let mut humidity = max_prec - first_height as f64;
        if humidity <= 0.0 {
            continue;
        }

        let mut current = first as isize;
        for _ in 0..steps {
            if current < 0 || current as usize >= n {
                break;
            }
            let cell = current as usize;
            if grid.cells.temperature.get(cell).copied().unwrap_or(0) < -5 {
                current += next;
                continue;
            }

            let height = grid.cells.height.get(cell).copied().unwrap_or(0);
            let next_cell = current + next;
            let next_height = if next_cell >= 0 && (next_cell as usize) < n {
                Some(grid.cells.height[next_cell as usize])
            } else {
                None
            };

            if height < 20 {
                if next_height.is_some_and(|h| h >= 20) {
                    let divisor = rng.rand(10.0, 20.0).max(1.0);
                    let add = (humidity / divisor).max(1.0);
                    if let Some(h) = next_cell
                        .try_into()
                        .ok()
                        .and_then(|idx: usize| grid.cells.precipitation.get_mut(idx))
                    {
                        *h = (*h as f64 + add).min(u16::MAX as f64) as u16;
                    }
                } else {
                    humidity = (humidity + 5.0 * modifier).min(max_prec);
                    let add = 5.0 * modifier;
                    if let Some(p) = grid.cells.precipitation.get_mut(cell) {
                        *p = (*p as f64 + add).min(u16::MAX as f64) as u16;
                    }
                }
                current += next;
                continue;
            }

            let passable = next_height.is_some_and(|h| h <= 85);
            let precipitation = if passable {
                get_precipitation(grid, humidity, cell, next_cell as usize, modifier)
            } else {
                humidity
            };
            if let Some(p) = grid.cells.precipitation.get_mut(cell) {
                *p = (*p as f64 + precipitation).min(u16::MAX as f64) as u16;
            }
            let evaporation = if precipitation > 1.5 { 1.0 } else { 0.0 };
            humidity = if passable {
                minmax(humidity - precipitation + evaporation, 0.0, max_prec)
            } else {
                0.0
            };

            current += next;
        }
    }
}

fn get_precipitation(
    grid: &Grid,
    humidity: f64,
    cell: usize,
    next_cell: usize,
    modifier: f64,
) -> f64 {
    let normal_loss = (humidity / (10.0 * modifier)).max(1.0);
    let h = grid.cells.height.get(cell).copied().unwrap_or(0) as f64;
    let hn = grid.cells.height.get(next_cell).copied().unwrap_or(0) as f64;
    let diff = (hn - h).max(0.0);
    let m = (hn / 70.0).powi(2);
    minmax(normal_loss + diff * m, 1.0, humidity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vor_core::cells::GridCells;
    use vor_core::grid::Grid;

    fn flat_grid() -> Grid {
        let cells_x = 10u32;
        let cells_y = 10u32;
        let mut grid = Grid {
            cells_desired: 100,
            spacing: 10.0,
            cells_x,
            cells_y,
            width: 100.0,
            height: 100.0,
            points: (0..cells_y)
                .flat_map(|y| (0..cells_x).map(move |x| [x as f32 * 10.0, y as f32 * 10.0]))
                .collect(),
            boundary: Vec::new(),
            cells: GridCells::default(),
            vertices: Default::default(),
            features: Vec::new(),
        };
        grid.cells.height = vec![30; 100];
        grid
    }

    #[test]
    fn temperature_is_warmer_at_the_equator() {
        let mut grid = flat_grid();
        let options = ClimateOptions::default();
        calculate_temperatures(&mut grid, &options);
        // Rows are ordered north -> south; the equator is at y = 50 (row 5).
        let north = grid.cells.temperature[0];
        let equator = grid.cells.temperature[55];
        let south = grid.cells.temperature[95];
        assert!(equator > north);
        assert!(equator > south);
    }

    #[test]
    fn precipitation_is_deterministic() {
        let mut a = flat_grid();
        let mut b = flat_grid();
        let options = ClimateOptions::default();
        generate_precipitation(&mut a, &options, "123");
        generate_precipitation(&mut b, &options, "123");
        assert_eq!(a.cells.precipitation, b.cells.precipitation);
        assert!(a.cells.precipitation.iter().any(|&p| p > 0));
    }
}
