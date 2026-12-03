//! Native routes — port of FMG `src/generators/routes-generator.ts`.
//!
//! The connection graph (Urquhart edges over burg positions) is computed by the
//! app, because it needs Delaunay triangles from `vor-import`. This module owns
//! the pathfinding (Dijkstra with FMG's land/water cost functions), the route
//! geometry (`[x, y, cell]` points + sharp-angle relaxation) and the
//! `pack.cells.routes` adjacency map.

use std::collections::HashSet;

use vor_core::entities::biome::Biome;
use vor_core::entities::river::River;
use vor_core::entities::route::{Route, RouteGroup};
use vor_core::grid::Grid;
use vor_core::pack::Pack;

use crate::queue::MinQueue;
use crate::rng::rn;

/// One connection to turn into a route. `from`/`to` are pack cell ids.
#[derive(Debug, Clone, Copy)]
pub struct RouteEdge {
    pub from: u32,
    pub to: u32,
    pub group: RouteGroup,
    pub feature: u32,
}

const MIN_NAVIGABLE_FLUX: u16 = 100;
const RIVER_TYPE_MODIFIER: f64 = 1.5;
const MIN_PASSABLE_SEA_TEMP: f64 = -4.0;
const ROUTES_SHARP_ANGLE: f64 = 135.0;
const ROUTES_VERY_SHARP_ANGLE: f64 = 115.0;

fn water_type_modifier(water_type: i8) -> f64 {
    match water_type {
        -1 => 1.0,
        -2 => 1.8,
        -3 => 4.0,
        -4 => 6.0,
        _ => 8.0,
    }
}

fn distance_squared(a: [f32; 2], b: [f32; 2]) -> f64 {
    let dx = (a[0] - b[0]) as f64;
    let dy = (a[1] - b[1]) as f64;
    dx * dx + dy * dy
}

struct PathContext<'a> {
    pack: &'a Pack,
    grid: &'a Grid,
    biomes: &'a [Biome],
    river_edges: &'a HashSet<(u32, u32)>,
    connections: &'a HashSet<(u32, u32)>,
    is_water: bool,
    exit: u32,
}

impl PathContext<'_> {
    fn cost(&self, current: u32, next: u32) -> f64 {
        if self.is_water {
            self.water_cost(current, next)
        } else {
            self.land_cost(current, next)
        }
    }

    fn land_cost(&self, current: u32, next: u32) -> f64 {
        let cu = current as usize;
        let nu = next as usize;
        let height = self.pack.cells.height.get(nu).copied().unwrap_or(0);
        if height < 20 {
            return f64::INFINITY;
        }
        let biome = self.pack.cells.biome.get(nu).copied().unwrap_or(0) as usize;
        let habitability = self
            .biomes
            .get(biome)
            .map(|b| b.habitability as f64)
            .unwrap_or(0.0);
        if habitability == 0.0 {
            return f64::INFINITY;
        }
        let Some(from) = self.pack.points.get(cu) else {
            return f64::INFINITY;
        };
        let Some(to) = self.pack.points.get(nu) else {
            return f64::INFINITY;
        };
        let distance = distance_squared(*from, *to);
        let habitability_modifier = 1.0 + (100.0 - habitability).max(0.0) / 1000.0;
        let height_modifier = 1.0 + (height as f64 - 25.0).max(25.0) / 25.0;
        let connection_modifier = if self.connections.contains(&(current, next)) {
            0.5
        } else {
            1.0
        };
        let burg_modifier = if self.pack.cells.burg.get(nu).copied().unwrap_or(0) != 0 {
            1.0
        } else {
            3.0
        };
        distance * habitability_modifier * height_modifier * connection_modifier * burg_modifier
    }

    fn water_cost(&self, current: u32, next: u32) -> f64 {
        let cu = current as usize;
        let nu = next as usize;
        let connection_modifier = if self.connections.contains(&(current, next)) {
            0.5
        } else {
            1.0
        };
        let height_next = self.pack.cells.height.get(nu).copied().unwrap_or(0);
        let height_current = self.pack.cells.height.get(cu).copied().unwrap_or(0);

        if height_next >= 20 {
            let flux = self.pack.cells.flux.get(nu).copied().unwrap_or(0);
            if flux < MIN_NAVIGABLE_FLUX {
                return f64::INFINITY;
            }
            if !self.river_edges.contains(&(current, next))
                && !self.river_edges.contains(&(next, current))
            {
                return f64::INFINITY;
            }
            let (Some(a), Some(b)) = (self.pack.points.get(cu), self.pack.points.get(nu)) else {
                return f64::INFINITY;
            };
            return distance_squared(*a, *b) * RIVER_TYPE_MODIFIER * connection_modifier;
        }

        // Leaving land: only through an adjacent water cell (haven approach).
        if height_current >= 20
            && self.pack.cells.river.get(cu).copied().unwrap_or(0) != 0
            && !self.river_edges.contains(&(current, next))
            && !self.river_edges.contains(&(next, current))
        {
            return f64::INFINITY;
        }

        let grid_id = self.pack.cells.grid_id.get(nu).copied().unwrap_or(0) as usize;
        let temperature = self
            .grid
            .cells
            .temperature
            .get(grid_id)
            .copied()
            .unwrap_or(0) as f64;
        if temperature < MIN_PASSABLE_SEA_TEMP {
            return f64::INFINITY;
        }

        let (Some(a), Some(b)) = (self.pack.points.get(cu), self.pack.points.get(nu)) else {
            return f64::INFINITY;
        };
        let type_modifier =
            water_type_modifier(self.pack.cells.water_type.get(nu).copied().unwrap_or(0));
        distance_squared(*a, *b) * type_modifier * connection_modifier
    }
}

fn find_path(context: &PathContext<'_>, start: u32) -> Option<Vec<u32>> {
    let n = context.pack.points.len();
    if start as usize >= n || start == context.exit {
        return None;
    }
    let mut dist = vec![f64::INFINITY; n];
    let mut from = vec![u32::MAX; n];
    dist[start as usize] = 0.0;
    let mut queue: MinQueue<u32> = MinQueue::new();
    queue.push(start, 0.0);

    while let Some(current) = queue.pop() {
        let current_cost = dist[current as usize];
        let Some(neighbors) = context.pack.cells.adjacency.get(current as usize) else {
            continue;
        };
        for &next in neighbors {
            if next as usize >= n {
                continue;
            }
            if next == context.exit {
                from[next as usize] = current;
                let mut path = vec![next];
                let mut cursor = current;
                while cursor != start {
                    path.push(cursor);
                    let prev = from[cursor as usize];
                    if prev == u32::MAX {
                        return None;
                    }
                    cursor = prev;
                }
                path.push(start);
                path.reverse();
                return Some(path);
            }
            let cost = context.cost(current, next);
            if !cost.is_finite() {
                continue;
            }
            let total = current_cost + cost;
            if total >= dist[next as usize] {
                continue;
            }
            from[next as usize] = current;
            dist[next as usize] = total;
            queue.push(next, total);
        }
    }
    None
}

/// Builds all routes. `edges` must already be deduplicated per group.
pub fn generate_routes(
    pack: &mut Pack,
    grid: &Grid,
    biomes: &[Biome],
    rivers: &[River],
    edges: &[RouteEdge],
) -> Vec<Route> {
    let n = pack.points.len();
    let mut river_edges: HashSet<(u32, u32)> = HashSet::new();
    for river in rivers {
        for pair in river.cell_path.windows(2) {
            river_edges.insert((pair[0], pair[1]));
            river_edges.insert((pair[1], pair[0]));
        }
    }

    let mut connections: HashSet<(u32, u32)> = HashSet::new();
    let mut routes: Vec<Route> = Vec::new();

    for edge in edges {
        if edge.from as usize >= n || edge.to as usize >= n || edge.from == edge.to {
            continue;
        }
        let is_water = matches!(edge.group, RouteGroup::Searoutes);
        let context = PathContext {
            pack,
            grid,
            biomes,
            river_edges: &river_edges,
            connections: &connections,
            is_water,
            exit: edge.to,
        };
        let Some(path) = find_path(&context, edge.from) else {
            continue;
        };
        if path.len() < 2 {
            continue;
        }
        for pair in path.windows(2) {
            connections.insert((pair[0], pair[1]));
            connections.insert((pair[1], pair[0]));
        }

        let points = route_points(pack, &path, is_water);
        let length: f32 = points
            .windows(2)
            .map(|pair| {
                let dx = pair[1][0] - pair[0][0];
                let dy = pair[1][1] - pair[0][1];
                (dx * dx + dy * dy).sqrt()
            })
            .sum();
        routes.push(Route {
            id: routes.len() as u32,
            group: edge.group,
            feature: edge.feature,
            points,
            length,
        });
    }

    build_links(pack, &routes);
    routes
}

fn route_points(pack: &Pack, cells: &[u32], is_water: bool) -> Vec<[f32; 3]> {
    let burgs = &pack.cells.burg;
    let mut points: Vec<[f32; 3]> = cells
        .iter()
        .map(|&cell| {
            let index = cell as usize;
            let burg_id = burgs.get(index).copied().unwrap_or(0);
            // Burg positions are not stored in `Pack`; use the cell point.
            let _ = burg_id;
            let point = pack.points.get(index).copied().unwrap_or([0.0, 0.0]);
            [point[0], point[1], cell as f32]
        })
        .collect();

    if is_water {
        return points;
    }

    // Resolve sharp angles (FMG `getPoints`).
    for i in 1..points.len().saturating_sub(1) {
        let cell = points[i][2] as usize;
        if pack.cells.burg.get(cell).copied().unwrap_or(0) != 0 {
            continue;
        }
        let prev = points[i - 1];
        let curr = points[i];
        let next = points[i + 1];

        let dax = prev[0] - curr[0];
        let day = prev[1] - curr[1];
        let dbx = next[0] - curr[0];
        let dby = next[1] - curr[1];
        let angle = ((dax * dby - day * dbx).atan2(dax * dbx + day * dby) * 180.0
            / std::f32::consts::PI)
            .abs();

        if angle < ROUTES_SHARP_ANGLE as f32 {
            let middle_x = (prev[0] + next[0]) / 2.0;
            let middle_y = (prev[1] + next[1]) / 2.0;
            let (new_x, new_y) = if angle < ROUTES_VERY_SHARP_ANGLE as f32 {
                (
                    rn(((curr[0] + middle_x * 2.0) / 3.0) as f64, 2) as f32,
                    rn(((curr[1] + middle_y * 2.0) / 3.0) as f64, 2) as f32,
                )
            } else {
                (
                    rn(((curr[0] + middle_x) / 2.0) as f64, 2) as f32,
                    rn(((curr[1] + middle_y) / 2.0) as f64, 2) as f32,
                )
            };
            points[i] = [new_x, new_y, cell as f32];
        }
    }

    points
}

fn build_links(pack: &mut Pack, routes: &[Route]) {
    if pack.cells.routes.len() != pack.points.len() {
        pack.cells.routes = vec![Default::default(); pack.points.len()];
    }
    for route in routes {
        for pair in route.points.windows(2) {
            let a = pair[0][2] as u32;
            let b = pair[1][2] as u32;
            if a == b {
                continue;
            }
            if let Some(entry) = pack.cells.routes.get_mut(a as usize) {
                if !entry.to.iter().any(|(to, _)| *to == b) {
                    entry.to.push((b, route.id));
                }
            }
            if let Some(entry) = pack.cells.routes.get_mut(b as usize) {
                if !entry.to.iter().any(|(to, _)| *to == a) {
                    entry.to.push((a, route.id));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_type_modifiers_match_fmg() {
        assert_eq!(water_type_modifier(-1), 1.0);
        assert_eq!(water_type_modifier(-2), 1.8);
        assert_eq!(water_type_modifier(5), 8.0);
    }
}
