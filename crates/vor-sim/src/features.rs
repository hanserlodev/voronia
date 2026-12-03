//! Native feature markup — port of FMG `src/generators/features.ts`
//! (`Features.markupGrid` / `Features.markupPack` / `Features.defineGroups`).
//!
//! "Features" are contiguous water/land regions: oceans, lakes and islands. They
//! drive `reGraph` (which discards deep-ocean cells), rivers (lake outlets and
//! shorelines) and rendering (coastline polygons). The distance fields written to
//! `grid.cells.water_type` / `pack.cells.water_type` are also consumed by the
//! state/culture expansion cost functions.

use vor_core::feature::{Feature, FeatureType, LakeGroup, LandGroup};
use vor_core::grid::Grid;
use vor_core::pack::Pack;
use vor_core::voronoi::VoronoiVertices;

const DEEPER_LAND: i8 = 3;
const LANDLOCKED: i8 = 2;
const LAND_COAST: i8 = 1;
const UNMARKED: i8 = 0;
const WATER_COAST: i8 = -1;
const DEEP_WATER: i8 = -2;

/// `markup({distanceField, neighbors, start, increment, limit})`.
fn markup(distance_field: &mut [i8], neighbors: &[Vec<u32>], start: i8, increment: i8, limit: i8) {
    let mut distance = start;
    let mut marked = i32::MAX;
    while marked > 0 && distance != limit {
        marked = 0;
        let prev = distance - increment;
        for cell in 0..neighbors.len() {
            if distance_field[cell] != prev {
                continue;
            }
            for &n in &neighbors[cell] {
                let n = n as usize;
                if n >= distance_field.len() || distance_field[n] != UNMARKED {
                    continue;
                }
                distance_field[n] = distance;
                marked += 1;
            }
        }
        distance = distance.saturating_add(increment);
    }
}

/// `Features.markupGrid()`: grades the *grid* into ocean/lake/island features.
///
/// Fills `grid.cells.feature_id`, `grid.cells.water_type` and `grid.features`
/// (index 0 is the placeholder). No RNG is consumed by this step.
pub fn markup_grid(grid: &mut Grid) {
    let n = grid.points.len();
    if n == 0 {
        return;
    }
    let heights = &grid.cells.height;
    let neighbors = &grid.vertices.cell_neighbors;
    let border = &grid.vertices.cell_border;

    let mut distance_field = vec![UNMARKED; n];
    let mut feature_ids = vec![0u16; n];
    // Azgaar's `grid.features` is 1-based: index 0 is a placeholder so
    // `features[feature_id]` resolves directly.
    let mut features: Vec<Feature> = vec![Feature::placeholder()];

    let mut feature_id: u16 = 1;
    while let Some(first_cell) = feature_ids.iter().position(|&f| f == 0) {
        feature_ids[first_cell] = feature_id;

        let land = heights.get(first_cell).copied().unwrap_or(0) >= 20;
        let mut is_border = border.get(first_cell).copied().unwrap_or(0) != 0;
        let mut queue: Vec<usize> = vec![first_cell];

        while let Some(cell) = queue.pop() {
            if border.get(cell).copied().unwrap_or(0) != 0 {
                is_border = true;
            }
            let Some(cell_neighbors) = neighbors.get(cell) else {
                continue;
            };
            for &raw in cell_neighbors {
                let neighbor = raw as usize;
                if neighbor >= n {
                    continue;
                }
                let neighbor_land = heights.get(neighbor).copied().unwrap_or(0) >= 20;
                if land == neighbor_land && feature_ids[neighbor] == 0 {
                    feature_ids[neighbor] = feature_id;
                    queue.push(neighbor);
                } else if land && !neighbor_land {
                    distance_field[cell] = LAND_COAST;
                    distance_field[neighbor] = WATER_COAST;
                }
            }
        }

        let kind = if land {
            FeatureType::Island
        } else if is_border {
            FeatureType::Ocean
        } else {
            FeatureType::Lake
        };
        let mut feature = Feature::placeholder();
        feature.id = feature_id as u32;
        feature.is_land = land;
        feature.touches_border = is_border;
        feature.kind = kind;
        feature.first_cell = first_cell as u32;
        features.push(feature);

        feature_id = feature_id.saturating_add(1);
    }

    markup(&mut distance_field, neighbors, DEEP_WATER, -1, -10);

    grid.cells.feature_id = feature_ids;
    grid.cells.water_type = distance_field;
    grid.features = features;
}

/// `Features.markupPack()`: same marking on the packed (Voronoi) graph.
///
/// Also computes feature perimeters (needed by the coastline renderer) and lake
/// shorelines. Harbour helpers (`haven`/`harbor`) are derived on demand by
/// `burgs::rank_cells`, because the Voronia model does not persist them.
pub fn markup_pack(pack: &mut Pack) {
    let n = pack.points.len();
    if n == 0 {
        return;
    }
    let heights = pack.cells.height.clone();
    let neighbors = pack.cells.adjacency.clone();
    let border = pack.vertices.cell_border.clone();

    let mut distance_field = vec![UNMARKED; n];
    let mut feature_ids = vec![0u16; n];
    // Same 1-based layout as the grid: index 0 is the placeholder.
    let mut features: Vec<Feature> = vec![Feature::placeholder()];

    let mut feature_id: u16 = 1;
    while let Some(first_cell) = feature_ids.iter().position(|&f| f == 0) {
        feature_ids[first_cell] = feature_id;

        let land = heights.get(first_cell).copied().unwrap_or(0) >= 20;
        let mut is_border = border.get(first_cell).copied().unwrap_or(0) != 0;
        let mut total_cells: u32 = 0;
        let mut queue: Vec<usize> = vec![first_cell];

        while let Some(cell) = queue.pop() {
            total_cells += 1;
            if border.get(cell).copied().unwrap_or(0) != 0 {
                is_border = true;
            }
            let Some(cell_neighbors) = neighbors.get(cell) else {
                continue;
            };
            for &raw in cell_neighbors {
                let neighbor = raw as usize;
                if neighbor >= n {
                    continue;
                }
                let neighbor_land = heights.get(neighbor).copied().unwrap_or(0) >= 20;
                if land && !neighbor_land {
                    distance_field[cell] = LAND_COAST;
                    distance_field[neighbor] = WATER_COAST;
                } else if land && neighbor_land {
                    if distance_field[neighbor] == UNMARKED && distance_field[cell] == LAND_COAST {
                        distance_field[neighbor] = LANDLOCKED;
                    } else if distance_field[cell] == UNMARKED
                        && distance_field[neighbor] == LAND_COAST
                    {
                        distance_field[cell] = LANDLOCKED;
                    }
                }
                if feature_ids[neighbor] == 0 && land == neighbor_land {
                    feature_ids[neighbor] = feature_id;
                    queue.push(neighbor);
                }
            }
        }
        // Cells outside the map count as touching the border.

        let kind = if land {
            FeatureType::Island
        } else if is_border {
            FeatureType::Ocean
        } else {
            FeatureType::Lake
        };
        features.push(Feature {
            id: feature_id as u32,
            is_land: land,
            touches_border: is_border,
            kind,
            cell_count: total_cells,
            first_cell: first_cell as u32,
            ..Feature::placeholder()
        });

        feature_id = feature_id.saturating_add(1);
    }

    markup(&mut distance_field, &neighbors, DEEPER_LAND, 1, i8::MAX);
    markup(&mut distance_field, &neighbors, DEEP_WATER, -1, -10);

    pack.cells.water_type = distance_field;
    pack.cells.feature_id = feature_ids;
    pack.features = features;

    // Perimeter vertices and shorelines (needs the final ids).
    build_perimeters(pack);
}

fn build_perimeters(pack: &mut Pack) {
    let n = pack.points.len();
    let ids = pack.cells.feature_id.clone();
    let heights = pack.cells.height.clone();
    let vertices = pack.vertices.clone();
    let neighbors = pack.cells.adjacency.clone();
    let border = pack.vertices.cell_border.clone();

    for feature_index in 1..pack.features.len() {
        let kind = pack.features[feature_index].kind;
        let mut feature = pack.features[feature_index].clone();
        if kind == FeatureType::Ocean {
            continue;
        }

        let Some(start_cell) =
            find_on_border_cell(&neighbors, &border, &ids, feature.first_cell as usize)
        else {
            continue;
        };
        feature.first_cell = start_cell as u32;

        let Some(starting_vertex) =
            find_starting_vertex(&vertices, &ids, start_cell, feature_index as u16)
        else {
            continue;
        };
        let feature_id = feature_index as u16;
        let mut checked = Vec::new();
        let chain = connect_vertices(
            &vertices,
            starting_vertex,
            &|cell: usize| ids.get(cell).copied() == Some(feature_id),
            &mut |cell| checked.push(cell),
        );
        if chain.len() < 3 {
            continue;
        }

        let signed_area = polygon_area_signed(&chain, &vertices);
        feature.perimeter_vertices = if kind == FeatureType::Lake && signed_area > 0.0 {
            chain.iter().rev().copied().collect()
        } else {
            chain.clone()
        };

        if kind == FeatureType::Lake {
            let mut shoreline: Vec<u32> = Vec::new();
            for &v in &feature.perimeter_vertices {
                if let Some(cells) = vertices.adjacent_cells.get(v as usize) {
                    for &c in cells {
                        let c = c as usize;
                        if c < n
                            && heights.get(c).copied().unwrap_or(0) >= 20
                            && !shoreline.contains(&(c as u32))
                        {
                            shoreline.push(c as u32);
                        }
                    }
                }
            }
            feature.lake_height = shoreline
                .iter()
                .filter_map(|&c| heights.get(c as usize).copied())
                .min()
                .unwrap_or(0) as f32;
            feature.shoreline = shoreline;
        }

        pack.features[feature_index] = feature;
    }
}

fn find_on_border_cell(
    neighbors: &[Vec<u32>],
    border: &[u8],
    ids: &[u16],
    first_cell: usize,
) -> Option<usize> {
    let feature_id = ids.get(first_cell).copied().unwrap_or(0);
    let is_on_border = |cell: usize| {
        border.get(cell).copied().unwrap_or(0) != 0
            || neighbors.get(cell).is_some_and(|ns| {
                ns.iter()
                    .any(|&n| ids.get(n as usize).copied() != Some(feature_id))
            })
    };
    if is_on_border(first_cell) {
        return Some(first_cell);
    }
    (0..ids.len()).find(|&cell| ids[cell] == feature_id && is_on_border(cell))
}

fn find_starting_vertex(
    vertices: &VoronoiVertices,
    ids: &[u16],
    cell: usize,
    feature_id: u16,
) -> Option<u32> {
    let ring = vertices.cell_rings.get(cell)?;
    ring.iter().copied().find(|&v| {
        vertices
            .adjacent_cells
            .get(v as usize)
            .is_some_and(|cells| {
                cells.iter().any(|&c| {
                    let c = c as usize;
                    c >= ids.len() || ids[c] != feature_id
                })
            })
    })
}

/// `connectVertices` (`pathUtils.ts`) — walks the Voronoi dual until it returns
/// to the starting vertex.
fn connect_vertices(
    vertices: &VoronoiVertices,
    starting_vertex: u32,
    same_type: &impl Fn(usize) -> bool,
    check_cell: &mut impl FnMut(usize),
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
        for &c in &cells {
            if c >= 0 && same_type(c as usize) {
                check_cell(c as usize);
            }
        }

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

fn polygon_area_signed(chain: &[u32], vertices: &VoronoiVertices) -> f64 {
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

/// `Features.defineGroups()`: continent/island/isle and lake groups.
pub fn define_groups(pack: &mut Pack, grid_cells_number: usize) {
    let n = grid_cells_number as f32;
    let continent_min = n / 10.0;
    let island_min = n / 1000.0;

    for index in 1..pack.features.len() {
        let feature = &mut pack.features[index];
        match feature.kind {
            FeatureType::Island => {
                feature.land_group = Some(if feature.cell_count as f32 > continent_min {
                    LandGroup::Continent
                } else if feature.cell_count as f32 > island_min {
                    LandGroup::Island
                } else {
                    LandGroup::Isle
                });
            }
            FeatureType::Ocean => feature.land_group = None,
            FeatureType::Lake => {
                let lava = feature.lake_height > 60.0
                    && feature.cell_count < 10
                    && feature.first_cell.is_multiple_of(10);
                feature.lake_group = Some(if lava {
                    LakeGroup::Lava
                } else {
                    LakeGroup::Freshwater
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vor_core::cells::GridCells;
    use vor_core::grid::Grid;

    fn line_grid() -> Grid {
        // 5 cells: 0 water, 1-3 land, 4 water (neighbors in a line).
        let mut grid = Grid {
            cells_desired: 5,
            spacing: 10.0,
            cells_x: 5,
            cells_y: 1,
            width: 50.0,
            height: 10.0,
            points: (0..5).map(|i| [i as f32 * 10.0, 0.0]).collect(),
            boundary: Vec::new(),
            cells: GridCells::default(),
            vertices: VoronoiVertices::default(),
            features: Vec::new(),
        };
        grid.cells.height = vec![10, 30, 40, 50, 10];
        let mut neighbors = vec![vec![1], vec![0, 2], vec![1, 3], vec![2, 4], vec![3]];
        neighbors[0].push(9);
        neighbors[4].push(9);
        grid.vertices.cell_neighbors = neighbors;
        grid.vertices.cell_border = vec![1, 0, 0, 0, 1];
        grid
    }

    #[test]
    fn markup_grid_splits_land_and_water() {
        let mut grid = line_grid();
        markup_grid(&mut grid);
        assert_eq!(grid.cells.feature_id, vec![1, 2, 2, 2, 3]);
        // Index 0 is the 1-based placeholder.
        assert_eq!(grid.features.len(), 4);
        assert_eq!(grid.features[0].id, 0);
        assert_eq!(grid.features[1].kind, FeatureType::Ocean);
        assert_eq!(grid.features[2].kind, FeatureType::Island);
        assert!(grid.features[2].is_land);
        assert_eq!(grid.features[3].kind, FeatureType::Ocean);
    }
}
