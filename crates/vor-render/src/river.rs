use lyon::geom::point;
use lyon::path::Path;
use lyon::tessellation::{BuffersBuilder, FillOptions, FillTessellator, VertexBuffers};
use vor_core::entities::river::River;

use crate::biome::hex_color_to_linear;
use crate::heightmap::{ColorCtor, HeightmapMesh, HeightmapVertex};
use crate::mesh::catmull_rom_open_alpha;

/// Port of Azgaar's `meander()` from pathUtils.ts.
/// Inserts intermediate points between cell centers with perpendicular displacement.
/// Meander magnitude decreases downstream (as `step` increases).
fn meander_anchors(anchors: &[[f32; 2]], anchor_flux: &[f32]) -> (Vec<[f32; 2]>, Vec<f32>) {
    let n = anchors.len();
    if n < 2 {
        let flux = (0..n)
            .map(|i| anchor_flux.get(i).copied().unwrap_or(0.0))
            .collect();
        return (anchors.to_vec(), flux);
    }
    let meandering = 0.5f32;
    let cell_count = n;
    let mut step = 10f32;
    let mut result: Vec<[f32; 2]> = Vec::new();
    let mut result_flux: Vec<f32> = Vec::new();
    let mut anchor_indices: Vec<usize> = Vec::new();

    for i in 0..n {
        let p1 = anchors[i];
        anchor_indices.push(result.len());
        result.push(p1);
        result_flux.push(anchor_flux.get(i).copied().unwrap_or(0.0));

        if i == n - 1 {
            break;
        }

        let p2 = anchors[i + 1];
        let dx = p2[0] - p1[0];
        let dy = p2[1] - p1[1];
        let dist2 = dx * dx + dy * dy;

        if dist2 <= 25.0 && cell_count >= 6 {
            step += 1.0;
            continue;
        }

        let meander_val = meandering + 1.0 / step + (meandering - step / 100.0).max(0.0);
        let angle = dy.atan2(dx);
        let sin_m = angle.sin() * meander_val;
        let cos_m = angle.cos() * meander_val;

        if step < 20.0 && (dist2 > 64.0 || (dist2 > 36.0 && cell_count < 5)) {
            let p1x = (p1[0] * 2.0 + p2[0]) / 3.0 - sin_m;
            let p1y = (p1[1] * 2.0 + p2[1]) / 3.0 + cos_m;
            let p2x = (p1[0] + p2[0] * 2.0) / 3.0 + sin_m * 0.5;
            let p2y = (p1[1] + p2[1] * 2.0) / 3.0 - cos_m * 0.5;
            result.push([p1x, p1y]);
            result_flux.push(0.0);
            result.push([p2x, p2y]);
            result_flux.push(0.0);
        } else if dist2 > 25.0 || cell_count < 6 {
            let mx = (p1[0] + p2[0]) * 0.5 - sin_m;
            let my = (p1[1] + p2[1]) * 0.5 + cos_m;
            result.push([mx, my]);
            result_flux.push(0.0);
        }

        step += 1.0;
    }

    relax_acute_angles(&mut result, &anchor_indices);
    (result, result_flux)
}

fn corner_cos(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    let ax = a[0] - b[0];
    let ay = a[1] - b[1];
    let cx = c[0] - b[0];
    let cy = c[1] - b[1];
    let la = (ax * ax + ay * ay).sqrt();
    let lc = (cx * cx + cy * cy).sqrt();
    if la == 0.0 || lc == 0.0 {
        return -1.0;
    }
    (ax * cx + ay * cy) / (la * lc)
}

fn reflect_across_line(m: [f32; 2], p: [f32; 2], q: [f32; 2]) -> [f32; 2] {
    let dx = q[0] - p[0];
    let dy = q[1] - p[1];
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return m;
    }
    let t = ((m[0] - p[0]) * dx + (m[1] - p[1]) * dy) / len2;
    let foot_x = p[0] + t * dx;
    let foot_y = p[1] + t * dy;
    [2.0 * foot_x - m[0], 2.0 * foot_y - m[1]]
}

fn relax_acute_angles(points: &mut [[f32; 2]], anchor_indices: &[usize]) {
    let n = points.len();
    if n < 3 {
        return;
    }
    let mut is_anchor = vec![false; n];
    for &idx in anchor_indices {
        is_anchor[idx] = true;
    }

    let mut prev_anchor = vec![-1i32; n];
    let mut next_anchor = vec![-1i32; n];
    let mut last = -1i32;
    for i in 0..n {
        prev_anchor[i] = last;
        if is_anchor[i] {
            last = i as i32;
        }
    }
    let mut last = -1i32;
    for i in (0..n).rev() {
        next_anchor[i] = last;
        if is_anchor[i] {
            last = i as i32;
        }
    }

    let acute_cost = |pos: &[[f32; 2]], i: usize| -> f32 {
        if i == 0 || i >= n - 1 {
            return 0.0;
        }
        let cos = corner_cos(pos[i - 1], pos[i], pos[i + 1]);
        if cos > 0.0 {
            cos
        } else {
            0.0
        }
    };

    for _ in 0..4 {
        let snapshot: Vec<[f32; 2]> = points.to_vec();
        let mut flipped_any = false;

        for i in 1..n - 1 {
            if is_anchor[i] {
                continue;
            }
            let p = prev_anchor[i];
            let q = next_anchor[i];
            if p < 0 || q < 0 {
                continue;
            }
            let flipped =
                reflect_across_line(snapshot[i], snapshot[p as usize], snapshot[q as usize]);

            let before = acute_cost(&snapshot, i - 1)
                + acute_cost(&snapshot, i)
                + acute_cost(&snapshot, i + 1);

            let after = acute_cost_vec(&snapshot, i - 1, flipped, i)
                + acute_cost_vec(&snapshot, i, flipped, i)
                + acute_cost_vec(&snapshot, i + 1, flipped, i);

            if after < before - 1e-6 {
                points[i] = flipped;
                flipped_any = true;
            }
        }

        if !flipped_any {
            break;
        }
    }
}

// Azgaar's exact width formulas (getOffset + getWidth from width.ts)
// LENGTH_PROGRESSION = Fibonacci / 200: [0.005, 0.005, 0.01, 0.015, 0.025, 0.04, 0.065, 0.105, 0.17]
const FLUX_FACTOR: f32 = 500.0;
const MAX_FLUX_WIDTH: f32 = 1.0;
const LENGTH_STEP_WIDTH: f32 = 1.0 / 200.0;
const LENGTH_PROGRESSION: [f32; 9] = [
    1.0 / 200.0,
    1.0 / 200.0,
    2.0 / 200.0,
    3.0 / 200.0,
    5.0 / 200.0,
    8.0 / 200.0,
    13.0 / 200.0,
    21.0 / 200.0,
    34.0 / 200.0,
];

pub fn get_offset(flux: f32, point_index: usize, width_factor: f32, starting_width: f32) -> f32 {
    if point_index == 0 {
        return starting_width;
    }
    let flux_width = (flux.powf(0.7) / FLUX_FACTOR).min(MAX_FLUX_WIDTH);
    let prog_idx = point_index.min(LENGTH_PROGRESSION.len() - 1);
    let length_width = point_index as f32 * LENGTH_STEP_WIDTH + LENGTH_PROGRESSION[prog_idx];
    width_factor * (length_width + flux_width) + starting_width
}

pub fn get_width(offset: f32) -> f32 {
    (offset / 1.5).powf(1.8)
}

fn acute_cost_vec(pos: &[[f32; 2]], i: usize, flipped: [f32; 2], flip_idx: usize) -> f32 {
    if i == 0 || i >= pos.len() - 1 {
        return 0.0;
    }
    let a = if i - 1 == flip_idx {
        flipped
    } else {
        pos[i - 1]
    };
    let b = if i == flip_idx { flipped } else { pos[i] };
    let c = if i + 1 == flip_idx {
        flipped
    } else {
        pos[i + 1]
    };
    let cos = corner_cos(a, b, c);
    if cos > 0.0 {
        cos
    } else {
        0.0
    }
}

/// Azgaar's `getBorderPoint` (river-generator.ts): a river cell of `-1`
/// means the mouth reaches the map edge. Project the previous real cell onto
/// the nearest edge (top/bottom/left/right) instead of guessing a direction.
fn edge_point(prev: [f32; 2], map_w: f32, map_h: f32) -> [f32; 2] {
    let [x, y] = prev;
    let min = y.min(map_h - y).min(x.min(map_w - x));
    if min == y {
        [x, 0.0]
    } else if min == map_h - y {
        [x, map_h]
    } else if min == x {
        [0.0, y]
    } else {
        [map_w, y]
    }
}

pub fn build_river_mesh(
    points: &[[f32; 2]],
    cell_flux: &[u16],
    rivers: &[River],
    km_per_px: f32,
    map_w: f32,
    map_h: f32,
) -> HeightmapMesh {
    let mut result = HeightmapMesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        bounds_min: [f32::INFINITY, f32::INFINITY],
        bounds_max: [f32::NEG_INFINITY, f32::NEG_INFINITY],
    };
    let mut tess = FillTessellator::new();

    for r in rivers.iter() {
        let path = &r.cell_path;
        if path.len() < 2 {
            continue;
        }
        let mut raw: Vec<[f32; 2]> = Vec::with_capacity(path.len());
        let mut raw_flux: Vec<f32> = Vec::with_capacity(path.len());
        for (i, &ci) in path.iter().enumerate() {
            if ci == u32::MAX {
                let prev_cell = path[..i].iter().rev().find(|&&c| c != u32::MAX);
                if let Some(&pc) = prev_cell {
                    if let Some(&p) = points.get(pc as usize) {
                        raw.push(edge_point(p, map_w, map_h));
                        raw_flux.push(cell_flux.get(pc as usize).copied().unwrap_or(0) as f32);
                    }
                }
            } else if let Some(&p) = points.get(ci as usize) {
                raw.push(p);
                raw_flux.push(cell_flux.get(ci as usize).copied().unwrap_or(0) as f32);
            }
        }
        if raw.len() < 2 {
            continue;
        }
        // FMG clips the river polygon with `mask: url(#land)` at render time
        // (index.css `#rivers`), NOT against the cell ring — the raw path
        // keeps its water-cell points and the stencil cuts it at the fractal
        // coastline. No manual mouth clipping here anymore.

        let (meandered, meander_flux) = meander_anchors(&raw, &raw_flux);
        let n = meandered.len();
        if n < 2 {
            continue;
        }

        // FMG `#rivers` fill (default.json): #5d97bb, opacity null (=1).
        // The per-river `width_factor` already carries the main-stem ×1.2
        // boost: FMG computes it at generation (`mainStemWidthFactor`) and
        // stores it in the .map rivers slot.
        let color = hex_color_to_linear("#5d97bb");
        let wf = if r.width_factor > 0.0 {
            r.width_factor
        } else {
            1.0
        };
        let sw = r.source_width_km.max(0.05);
        let _ = km_per_px;

        // Azgaar's `getRiverPath`: cumulative max flux per anchor, banks first,
        // then Catmull-Rom applied to each bank independently.
        // Note: `get_offset()` already returns the half-width in SVG map pixels;
        // `get_width(offset)` is only for converting to km metadata.
        let mut left_bank: Vec<[f32; 2]> = Vec::with_capacity(n);
        let mut right_bank: Vec<[f32; 2]> = Vec::with_capacity(n);
        let mut flux: f32 = 0.0;

        for i in 0..n {
            let prev = if i == 0 {
                meandered[i]
            } else {
                meandered[i - 1]
            };
            let next = if i == n - 1 {
                meandered[i]
            } else {
                meandered[i + 1]
            };
            let angle = (prev[1] - next[1]).atan2(prev[0] - next[0]);

            flux = flux.max(meander_flux.get(i).copied().unwrap_or(0.0));
            let offset = get_offset(flux, i, wf, sw);

            let sin_o = angle.sin() * offset;
            let cos_o = angle.cos() * offset;
            left_bank.push([meandered[i][0] - sin_o, meandered[i][1] + cos_o]);
            right_bank.push([meandered[i][0] + sin_o, meandered[i][1] - cos_o]);
        }

        let left_bank = catmull_rom_open_alpha(&left_bank, 0.1, 4);
        let right_bank = catmull_rom_open_alpha(&right_bank, 0.1, 4);

        // Filled polygon: left bank forward + right bank reversed
        let mut builder = Path::builder();
        if let Some(first) = left_bank.first() {
            builder.begin(point(first[0], first[1]));
            for pt in left_bank.iter().skip(1) {
                builder.line_to(point(pt[0], pt[1]));
            }
            for pt in right_bank.iter().rev() {
                builder.line_to(point(pt[0], pt[1]));
            }
            builder.end(true);
        }
        let path = builder.build();

        let mut mesh: VertexBuffers<HeightmapVertex, u32> = VertexBuffers::new();
        let mut buffer_builder = BuffersBuilder::new(&mut mesh, ColorCtor(color));
        let opts = FillOptions::default().with_fill_rule(lyon::tessellation::FillRule::NonZero);
        if tess
            .tessellate_path(&path, &opts, &mut buffer_builder)
            .is_err()
        {
            continue;
        }

        let base = result.vertices.len() as u32;
        result.vertices.extend_from_slice(&mesh.vertices);
        result.indices.extend(mesh.indices.iter().map(|i| i + base));
        for v in &mesh.vertices {
            result.bounds_min[0] = result.bounds_min[0].min(v.pos[0]);
            result.bounds_min[1] = result.bounds_min[1].min(v.pos[1]);
            result.bounds_max[0] = result.bounds_max[0].max(v.pos[0]);
            result.bounds_max[1] = result.bounds_max[1].max(v.pos[1]);
        }
    }

    if !result.bounds_min[0].is_finite() {
        result.bounds_min = [0.0, 0.0];
        result.bounds_max = [0.0, 0.0];
    }

    result
}

#[cfg(test)]
mod tests {
    use super::edge_point;

    #[test]
    fn edge_point_top() {
        // y = 5 is nearer the top edge than the left (x=10) in a 100x100 map
        let p = edge_point([10.0, 5.0], 100.0, 100.0);
        assert_eq!(p, [10.0, 0.0]);
    }

    #[test]
    fn edge_point_bottom() {
        let p = edge_point([10.0, 95.0], 100.0, 100.0);
        assert_eq!(p, [10.0, 100.0]);
    }

    #[test]
    fn edge_point_left() {
        let p = edge_point([4.0, 50.0], 100.0, 100.0);
        assert_eq!(p, [0.0, 50.0]);
    }

    #[test]
    fn edge_point_right() {
        let p = edge_point([96.0, 50.0], 100.0, 100.0);
        assert_eq!(p, [100.0, 50.0]);
    }

    #[test]
    fn edge_point_corner_prefers_top() {
        // Tie between top and left → Azgaar's `if` order picks top first
        let p = edge_point([10.0, 10.0], 100.0, 100.0);
        assert_eq!(p, [10.0, 0.0]);
    }
}
