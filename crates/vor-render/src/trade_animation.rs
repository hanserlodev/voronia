//! Animated trade markers — port of FMG `src/renderers/trade-animation.ts`
//! and `draw-trade-animation.ts` (frame-based instead of DOM/CSS).
//!
//! Batches are built from `World.deals` (market → market), paths are computed
//! with FMG's two-layer Dijkstra (land/water route edges with a switching cost)
//! over `pack.cells.routes`, and markers (wagons/ships) slide along the stored
//! route geometry. The renderer only needs to rewrite one small vertex buffer
//! per frame.

use std::collections::BTreeMap;

use vor_core::entities::deal::Deal;
use vor_core::entities::route::RouteGroup;
use vor_core::world::World;

use crate::biome::hex_color_to_linear;
use crate::heightmap::{HeightmapMesh, HeightmapVertex};

const WATER_COST: f64 = 1.0;
const LAND_COST: f64 = 5.0;
const SWITCH_COST: f64 = 20.0;
const MARKER_SIZE: f32 = 4.0;
const BASE_DURATION: f32 = 5.0;

/// Summary of a trade batch returned when picking an animated trade marker.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeBatchInfo {
    pub from_burg: u16,
    pub to_burg: u16,
    pub good_id: u16,
    pub units: f32,
    pub total_value: f32,
    pub total_tax: f32,
    pub is_sea: bool,
}

#[derive(Debug, Clone)]
struct TradeBatch {
    points: Vec<[f32; 2]>,
    cumulative: Vec<f32>,
    land_fraction: f32,
    color: [f32; 4],
    from_burg: u16,
    to_burg: u16,
    good_id: u16,
    units: f32,
    total_value: f32,
    total_tax: f32,
}

#[derive(Debug, Clone)]
struct ActiveMarker {
    batch: usize,
    t: f32,
    duration: f32,
}

/// Animated markers over the generated/imported trade network.
pub struct TradeAnimator {
    batches: Vec<TradeBatch>,
    active: Vec<ActiveMarker>,
    max_markers: usize,
    cursor: usize,
    elapsed: f32,
}

impl TradeAnimator {
    /// Builds the batches/paths for `world` and seeds the marker pool.
    pub fn new(world: &World, max_markers: usize) -> Self {
        let batches = build_batches(world);
        let mut animator = Self {
            batches,
            active: Vec::new(),
            max_markers,
            cursor: 0,
            elapsed: 0.0,
        };
        animator.seed_markers();
        animator
    }

    /// Number of usable deal batches (for diagnostics).
    pub fn batch_count(&self) -> usize {
        self.batches.len()
    }

    /// Picks the closest active trade marker within `radius` world units of `world_pos`.
    pub fn pick_marker(&self, world_pos: [f32; 2], radius: f32) -> Option<TradeBatchInfo> {
        let r2 = radius.max(1.0).powi(2);
        let mut best: Option<(f32, &TradeBatch)> = None;
        for marker in &self.active {
            let Some(batch) = self.batches.get(marker.batch) else {
                continue;
            };
            let Some(pt) = point_at(batch, marker.t) else {
                continue;
            };
            let d2 = (pt[0] - world_pos[0]).powi(2) + (pt[1] - world_pos[1]).powi(2);
            if d2 <= r2 && best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, batch));
            }
        }
        best.map(|(_, b)| TradeBatchInfo {
            from_burg: b.from_burg,
            to_burg: b.to_burg,
            good_id: b.good_id,
            units: b.units,
            total_value: b.total_value,
            total_tax: b.total_tax,
            is_sea: b.land_fraction < 0.5,
        })
    }

    fn seed_markers(&mut self) {
        if self.batches.is_empty() {
            return;
        }
        for slot in 0..self.max_markers {
            let batch = slot % self.batches.len();
            let land = self.batches[batch].land_fraction;
            self.active.push(ActiveMarker {
                batch,
                t: (slot as f32 / self.max_markers.max(1) as f32).fract(),
                duration: BASE_DURATION * (1.0 + land * 2.0),
            });
        }
    }

    /// Advances the animation and returns a fixed-size vertex buffer
    /// (`4 * max_markers` quads slots). Unused slots are transparent.
    pub fn update(&mut self, dt: f32) -> Vec<HeightmapVertex> {
        let mut vertices = vec![
            HeightmapVertex {
                pos: [0.0, 0.0],
                color: [0.0, 0.0, 0.0, 0.0],
            };
            self.max_markers * 4
        ];
        if self.batches.is_empty() {
            return vertices;
        }

        self.elapsed += dt;
        for index in 0..self.active.len() {
            let finished = {
                let marker = &mut self.active[index];
                marker.t += dt / marker.duration.max(0.001);
                marker.t >= 1.0
            };
            if finished {
                self.cursor = (self.cursor + 1) % self.batches.len();
                let batch = self.cursor;
                let land = self.batches[batch].land_fraction;
                self.active[index] = ActiveMarker {
                    batch,
                    t: 0.0,
                    duration: BASE_DURATION * (1.0 + land * 2.0),
                };
            }

            let marker = &self.active[index];
            let Some(batch) = self.batches.get(marker.batch) else {
                continue;
            };
            let Some(point) = point_at(batch, marker.t) else {
                continue;
            };
            let direction = direction_at(batch, marker.t);
            let (sin, cos) = direction.sin_cos();
            let is_ship = batch.land_fraction < 0.5;
            let half = if is_ship {
                MARKER_SIZE * 0.75
            } else {
                MARKER_SIZE / 2.0
            };
            let (ux, uy) = (cos * half, sin * half);
            let (vx, vy) = (-sin * half, cos * half);
            let base = index * 4;
            if is_ship {
                // Ship: a triangle pointing along the travel direction.
                let tip = [point[0] + ux, point[1] + uy];
                let back_left = [point[0] - ux - vx, point[1] - uy - vy];
                let back_right = [point[0] - ux + vx, point[1] - uy + vy];
                vertices[base] = HeightmapVertex {
                    pos: tip,
                    color: batch.color,
                };
                vertices[base + 1] = HeightmapVertex {
                    pos: back_left,
                    color: batch.color,
                };
                vertices[base + 2] = HeightmapVertex {
                    pos: back_right,
                    color: batch.color,
                };
                vertices[base + 3] = HeightmapVertex {
                    pos: back_right,
                    color: batch.color,
                };
            } else {
                // Wagon: an oriented quad.
                vertices[base] = HeightmapVertex {
                    pos: [point[0] - ux - vx, point[1] - uy - vy],
                    color: batch.color,
                };
                vertices[base + 1] = HeightmapVertex {
                    pos: [point[0] - ux + vx, point[1] - uy + vy],
                    color: batch.color,
                };
                vertices[base + 2] = HeightmapVertex {
                    pos: [point[0] + ux - vx, point[1] + uy - vy],
                    color: batch.color,
                };
                vertices[base + 3] = HeightmapVertex {
                    pos: [point[0] + ux + vx, point[1] + uy + vy],
                    color: batch.color,
                };
            }
        }

        vertices
    }

    /// Static index buffer for the marker slots (`max_markers` quads).
    pub fn index_buffer(max_markers: usize) -> Vec<u32> {
        let mut indices = Vec::with_capacity(max_markers * 6);
        for marker in 0..max_markers {
            let base = (marker * 4) as u32;
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        indices
    }

    /// Empty initial mesh used to register the layer.
    pub fn empty_mesh(max_markers: usize) -> HeightmapMesh {
        HeightmapMesh {
            vertices: vec![
                HeightmapVertex {
                    pos: [0.0, 0.0],
                    color: [0.0, 0.0, 0.0, 0.0],
                };
                max_markers * 4
            ],
            indices: Self::index_buffer(max_markers),
            bounds_min: [0.0, 0.0],
            bounds_max: [0.0, 0.0],
        }
    }
}

fn point_at(batch: &TradeBatch, t: f32) -> Option<[f32; 2]> {
    if batch.points.is_empty() {
        return None;
    }
    if batch.points.len() == 1 {
        return Some(batch.points[0]);
    }
    let total = batch.cumulative.last().copied().unwrap_or(0.0);
    if total <= 0.0 {
        return batch.points.first().copied();
    }
    let target = t.clamp(0.0, 1.0) * total;
    let index = batch
        .cumulative
        .partition_point(|length| *length < target)
        .min(batch.points.len() - 1);
    if index == 0 {
        return batch.points.first().copied();
    }
    let previous = batch.points[index - 1];
    let current = batch.points[index];
    let start = batch.cumulative[index - 1];
    let end = batch.cumulative[index];
    let span = (end - start).max(1e-6);
    let local = ((target - start) / span).clamp(0.0, 1.0);
    Some([
        previous[0] + (current[0] - previous[0]) * local,
        previous[1] + (current[1] - previous[1]) * local,
    ])
}

fn direction_at(batch: &TradeBatch, t: f32) -> f32 {
    if batch.points.len() < 2 {
        return 0.0;
    }
    let total = batch.cumulative.last().copied().unwrap_or(0.0);
    let target = t.clamp(0.0, 1.0) * total;
    let index = batch
        .cumulative
        .partition_point(|length| *length < target)
        .clamp(1, batch.points.len() - 1);
    let a = batch.points[index - 1];
    let b = batch.points[index];
    (b[1] - a[1]).atan2(b[0] - a[0])
}

struct GroupAgg {
    color: [f32; 4],
    good_id: u16,
    units: f32,
    total_value: f32,
    total_tax: f32,
}

fn build_batches(world: &World) -> Vec<TradeBatch> {
    let mut groups: BTreeMap<(u16, u16), GroupAgg> = BTreeMap::new();
    for deal in &world.deals {
        let start = deal_burg(world, deal, true);
        let end = deal_burg(world, deal, false);
        let (Some(start), Some(end)) = (start, end) else {
            continue;
        };
        if start == end {
            continue;
        }
        let color = world
            .goods
            .iter()
            .find(|g| g.id == deal.good)
            .map(|g| hex_color_to_linear(&g.color))
            .unwrap_or([0.8, 0.6, 0.2, 0.9]);
        let color = [color[0], color[1], color[2], 0.95];
        let entry = groups.entry((start, end)).or_insert(GroupAgg {
            color,
            good_id: deal.good,
            units: 0.0,
            total_value: 0.0,
            total_tax: 0.0,
        });
        entry.units += deal.units;
        entry.total_value += deal.units * deal.price;
        entry.total_tax += deal.tax;
    }

    let is_water: Vec<bool> = {
        let max_id = world
            .routes
            .iter()
            .map(|r| r.id as usize)
            .max()
            .unwrap_or(0);
        let mut flags = vec![false; max_id + 1];
        for route in &world.routes {
            if let Some(slot) = flags.get_mut(route.id as usize) {
                *slot = matches!(route.group, RouteGroup::Searoutes);
            }
        }
        flags
    };

    let mut batches = Vec::new();
    // Bound the work before pathfinding (huge imported economies can have
    // thousands of market pairs).
    for ((start, end), agg) in groups.into_iter().take(300) {
        let Some(start_cell) = burg_cell(world, start) else {
            continue;
        };
        let Some(end_cell) = burg_cell(world, end) else {
            continue;
        };
        if start_cell == end_cell {
            continue;
        }
        let Some((cells, edges_water)) = route_path(world, start_cell, end_cell, &is_water) else {
            continue;
        };
        if cells.len() < 2 {
            continue;
        }
        let points: Vec<[f32; 2]> = cells.iter().map(|&cell| cell_point(world, cell)).collect();
        let mut cumulative = Vec::with_capacity(points.len());
        let mut total = 0.0f32;
        for index in 0..points.len() {
            if index > 0 {
                let dx = points[index][0] - points[index - 1][0];
                let dy = points[index][1] - points[index - 1][1];
                total += (dx * dx + dy * dy).sqrt();
            }
            cumulative.push(total);
        }
        let water_edges = edges_water.iter().filter(|w| **w).count() as f32;
        let land_fraction = if edges_water.is_empty() {
            1.0
        } else {
            1.0 - water_edges / edges_water.len() as f32
        };
        batches.push(TradeBatch {
            points,
            cumulative,
            land_fraction,
            color: agg.color,
            from_burg: start,
            to_burg: end,
            good_id: agg.good_id,
            units: agg.units,
            total_value: agg.total_value,
            total_tax: agg.total_tax,
        });
    }

    batches
}

fn deal_burg(world: &World, deal: &Deal, seller: bool) -> Option<u16> {
    use vor_core::entities::deal::DealEntityType;
    let (id, kind) = if seller {
        (deal.seller, deal.seller_type)
    } else {
        (deal.buyer, deal.buyer_type)
    };
    match kind {
        DealEntityType::Market => world
            .markets
            .iter()
            .find(|m| m.id as u32 == id)
            .map(|m| m.center_burg_id),
        DealEntityType::Burg | DealEntityType::State => Some(id as u16),
    }
}

fn burg_cell(world: &World, burg_id: u16) -> Option<u32> {
    world
        .burgs
        .iter()
        .find(|b| b.id == burg_id && !b.removed)
        .map(|b| b.cell)
}

fn cell_point(world: &World, cell: u32) -> [f32; 2] {
    let index = cell as usize;
    if let Some(&burg_id) = world.pack.cells.burg.get(index) {
        if burg_id != 0 {
            if let Some(burg) = world.burgs.iter().find(|b| b.id == burg_id) {
                return burg.position;
            }
        }
    }
    world.pack.points.get(index).copied().unwrap_or([0.0, 0.0])
}

/// FMG `findRoutePath`: state = cell * 2 + is_water, switching costs on mode
/// changes. Returns the cell path plus the per-edge water flags.
fn route_path(
    world: &World,
    start: u32,
    end: u32,
    is_water_route: &[bool],
) -> Option<(Vec<u32>, Vec<bool>)> {
    let n = world.pack.points.len();
    if start as usize >= n || end as usize >= n || start == end {
        return None;
    }
    let max_state = n * 2;
    let mut dist = vec![f64::INFINITY; max_state];
    let mut prev_cell = vec![u32::MAX; max_state];
    let mut prev_state = vec![usize::MAX; max_state];

    dist[start as usize * 2] = 0.0;
    dist[start as usize * 2 + 1] = 0.0;

    let start_neighbors = world.pack.cells.routes.get(start as usize)?;
    let mut queue = MinQueueUsize::new();
    for &(next, route_id) in &start_neighbors.to {
        let water = is_water_route
            .get(route_id as usize)
            .copied()
            .unwrap_or(false);
        let cost = if water { WATER_COST } else { LAND_COST };
        let state = next as usize * 2 + usize::from(water);
        if state < max_state && cost < dist[state] {
            dist[state] = cost;
            prev_cell[state] = start;
            queue.push(state, cost);
        }
    }

    while let Some(state) = queue.pop() {
        if dist[state] == f64::INFINITY {
            continue;
        }
        let cell = (state >> 1) as u32;
        let was_water = state & 1 == 1;
        if cell == end {
            return Some(reconstruct_path(state, &prev_cell, &prev_state));
        }
        let Some(neighbors) = world.pack.cells.routes.get(cell as usize) else {
            continue;
        };
        for &(next, route_id) in &neighbors.to {
            let water = is_water_route
                .get(route_id as usize)
                .copied()
                .unwrap_or(false);
            let edge_cost = if water != was_water {
                SWITCH_COST
            } else if water {
                WATER_COST
            } else {
                LAND_COST
            };
            let next_state = next as usize * 2 + usize::from(water);
            if next_state >= max_state {
                continue;
            }
            let new_cost = dist[state] + edge_cost;
            if new_cost < dist[next_state] {
                dist[next_state] = new_cost;
                prev_cell[next_state] = cell;
                prev_state[next_state] = state;
                queue.push(next_state, new_cost);
            }
        }
    }
    None
}

/// Tiny min-heap for the state Dijkstra (f64 cost + insertion order).
struct MinQueueUsize {
    heap: Vec<(f64, u64, usize)>,
    seq: u64,
}

impl MinQueueUsize {
    fn new() -> Self {
        Self {
            heap: Vec::new(),
            seq: 0,
        }
    }

    fn push(&mut self, item: usize, cost: f64) {
        self.seq += 1;
        self.heap.push((cost, self.seq, item));
        let mut index = self.heap.len() - 1;
        while index > 0 {
            let parent = (index - 1) / 2;
            if Self::less(&self.heap[index], &self.heap[parent]) {
                self.heap.swap(index, parent);
                index = parent;
            } else {
                break;
            }
        }
    }

    fn pop(&mut self) -> Option<usize> {
        if self.heap.is_empty() {
            return None;
        }
        let last = self.heap.len() - 1;
        self.heap.swap(0, last);
        let (_, _, item) = self.heap.pop()?;
        if !self.heap.is_empty() {
            let mut index = 0;
            loop {
                let left = index * 2 + 1;
                let right = left + 1;
                let mut smallest = index;
                if left < self.heap.len() && Self::less(&self.heap[left], &self.heap[smallest]) {
                    smallest = left;
                }
                if right < self.heap.len() && Self::less(&self.heap[right], &self.heap[smallest]) {
                    smallest = right;
                }
                if smallest == index {
                    break;
                }
                self.heap.swap(index, smallest);
                index = smallest;
            }
        }
        Some(item)
    }

    fn less(a: &(f64, u64, usize), b: &(f64, u64, usize)) -> bool {
        a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
    }
}

fn reconstruct_path(
    terminal: usize,
    prev_cell: &[u32],
    prev_state: &[usize],
) -> (Vec<u32>, Vec<bool>) {
    let mut cells = vec![(terminal >> 1) as u32];
    let mut water_flags: Vec<bool> = Vec::new();
    let mut state = terminal;
    while prev_state[state] != usize::MAX {
        water_flags.push(state & 1 == 1);
        let cell = prev_cell[state];
        cells.push(cell);
        state = prev_state[state];
    }
    water_flags.push(state & 1 == 1);
    cells.reverse();
    water_flags.reverse();
    (cells, water_flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_buffer_has_six_indices_per_marker() {
        assert_eq!(TradeAnimator::index_buffer(5).len(), 30);
    }

    #[test]
    fn empty_animator_returns_transparent_vertices() {
        let world = World::default();
        let mut animator = TradeAnimator::new(&world, 4);
        let vertices = animator.update(0.016);
        assert_eq!(vertices.len(), 16);
        assert!(vertices.iter().all(|v| v.color[3] == 0.0));
    }
}
