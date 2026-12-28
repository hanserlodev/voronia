use vor_core::entities::burg::Burg;
use vor_core::World;

use crate::error::EditError;

/// Adjusts `pack.cells.height` within `radius_px` of `center_cell` using linear falloff.
/// Returns the number of modified cells.
pub fn paint_heightmap(world: &mut World, center_cell: usize, radius_px: f32, delta: i16) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r = radius_px.max(1.0);
    let r2 = r * r;
    let mut changed = 0usize;
    let n = world.pack.points.len().min(world.pack.cells.height.len());

    for i in 0..n {
        let p = world.pack.points[i];
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let d2 = dx * dx + dy * dy;
        if d2 > r2 {
            continue;
        }
        let falloff = 1.0 - (d2.sqrt() / r);
        let step = (delta as f32 * falloff).round() as i16;
        if step == 0 {
            continue;
        }
        let cur = world.pack.cells.height[i] as i16;
        let next = (cur + step).clamp(0, 100) as u8;
        if next != world.pack.cells.height[i] {
            world.pack.cells.height[i] = next;
            changed += 1;
        }
    }
    changed
}

/// Reassigns `pack.cells.state` for land cells within `radius_px` of `center_cell`.
/// Returns the number of modified cells.
pub fn paint_state_border(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    state_id: u16,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let mut changed = 0usize;
    let n = world
        .pack
        .points
        .len()
        .min(world.pack.cells.state.len())
        .min(world.pack.cells.height.len());

    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        if dx * dx + dy * dy <= r2 && world.pack.cells.state[i] != state_id {
            world.pack.cells.state[i] = state_id;
            changed += 1;
        }
    }
    changed
}

/// Adds a new burg at `cell_id` if it is a land cell without an existing burg.
pub fn add_burg_at_cell(world: &mut World, cell_id: usize, name: &str) -> Result<u16, EditError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "burg",
            id: 0,
        });
    }
    let h = world
        .pack
        .cells
        .height
        .get(cell_id)
        .copied()
        .ok_or(EditError::InvalidCell {
            cell_id,
            reason: "does not exist",
        })?;
    if h < 20 {
        return Err(EditError::InvalidCell {
            cell_id,
            reason: "is water (burgs require land)",
        });
    }
    if world.pack.cells.burg.get(cell_id).copied().unwrap_or(0) != 0 {
        return Err(EditError::InvalidCell {
            cell_id,
            reason: "already has a burg",
        });
    }
    let pos = world
        .pack
        .points
        .get(cell_id)
        .copied()
        .ok_or(EditError::InvalidCell {
            cell_id,
            reason: "missing point",
        })?;
    let next_id = world
        .burgs
        .iter()
        .map(|b| b.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1);
    let state = world.pack.cells.state.get(cell_id).copied().unwrap_or(0);
    let culture = world.pack.cells.culture.get(cell_id).copied().unwrap_or(0);
    let feature = world
        .pack
        .cells
        .feature_id
        .get(cell_id)
        .copied()
        .unwrap_or(0) as u32;

    world.burgs.push(Burg {
        id: next_id,
        name: trimmed.to_string(),
        cell: cell_id as u32,
        position: pos,
        state,
        culture,
        feature,
        population: 1.5,
        group: "town".to_string(),
        ..Burg::default()
    });
    if let Some(slot) = world.pack.cells.burg.get_mut(cell_id) {
        *slot = next_id;
    }
    Ok(next_id)
}

/// Removes a burg by id and clears its cell reference.
pub fn delete_burg(world: &mut World, burg_id: u16) -> Result<(), EditError> {
    let len = world.burgs.len();
    let idx =
        world
            .burgs
            .iter()
            .position(|b| b.id == burg_id)
            .ok_or(EditError::EntityNotFound {
                what: "burg",
                id: burg_id,
                len,
            })?;
    let cell_id = world.burgs[idx].cell as usize;
    world.burgs.remove(idx);
    if let Some(slot) = world.pack.cells.burg.get_mut(cell_id) {
        if *slot == burg_id {
            *slot = 0;
        }
    }
    Ok(())
}

/// Smooths `pack.cells.height` within `radius_px` of `center_cell` by blending each cell
/// with the average of its neighbors. Returns count of modified cells.
pub fn smooth_heightmap(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    strength: f32,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let alpha = strength.clamp(0.05, 1.0);
    let n = world.pack.points.len().min(world.pack.cells.height.len());
    let orig = world.pack.cells.height.clone();
    let mut changed = 0usize;

    for i in 0..n {
        let p = world.pack.points[i];
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        if dx * dx + dy * dy > r2 {
            continue;
        }
        let Some(adj) = world.pack.cells.adjacency.get(i) else {
            continue;
        };
        if adj.is_empty() {
            continue;
        }
        let mut sum = 0.0_f32;
        let mut cnt = 0usize;
        for &nb in adj {
            if let Some(&nh) = orig.get(nb as usize) {
                sum += nh as f32;
                cnt += 1;
            }
        }
        if cnt == 0 {
            continue;
        }
        let avg = sum / cnt as f32;
        let next = (orig[i] as f32 * (1.0 - alpha) + avg * alpha)
            .round()
            .clamp(0.0, 100.0) as u8;
        if next != world.pack.cells.height[i] {
            world.pack.cells.height[i] = next;
            changed += 1;
        }
    }
    changed
}

/// Flattens `pack.cells.height` within `radius_px` of `center_cell` toward `target_height`.
pub fn flatten_heightmap(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    target_height: u8,
    strength: f32,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r = radius_px.max(1.0);
    let r2 = r * r;
    let alpha = strength.clamp(0.05, 1.0);
    let target = target_height.min(100) as f32;
    let n = world.pack.points.len().min(world.pack.cells.height.len());
    let mut changed = 0usize;

    for i in 0..n {
        let p = world.pack.points[i];
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let d2 = dx * dx + dy * dy;
        if d2 > r2 {
            continue;
        }
        let falloff = 1.0 - (d2.sqrt() / r);
        let cur = world.pack.cells.height[i] as f32;
        let next = (cur + (target - cur) * alpha * falloff)
            .round()
            .clamp(0.0, 100.0) as u8;
        if next != world.pack.cells.height[i] {
            world.pack.cells.height[i] = next;
            changed += 1;
        }
    }
    changed
}

/// Shifts all `pack.cells.height` values globally by `delta` (clamped 0..=100).
pub fn shift_heightmap_global(world: &mut World, delta: i16) -> usize {
    let mut changed = 0usize;
    for h in &mut world.pack.cells.height {
        let next = (*h as i16 + delta).clamp(0, 100) as u8;
        if next != *h {
            *h = next;
            changed += 1;
        }
    }
    changed
}

/// Smooths the entire heightmap by one Laplacian pass.
pub fn smooth_heightmap_global(world: &mut World, strength: f32) -> usize {
    let alpha = strength.clamp(0.05, 1.0);
    let n = world.pack.cells.height.len();
    let orig = world.pack.cells.height.clone();
    let mut changed = 0usize;
    for i in 0..n {
        let Some(adj) = world.pack.cells.adjacency.get(i) else {
            continue;
        };
        if adj.is_empty() {
            continue;
        }
        let mut sum = 0.0_f32;
        let mut cnt = 0usize;
        for &nb in adj {
            if let Some(&nh) = orig.get(nb as usize) {
                sum += nh as f32;
                cnt += 1;
            }
        }
        if cnt == 0 {
            continue;
        }
        let avg = sum / cnt as f32;
        let next = (orig[i] as f32 * (1.0 - alpha) + avg * alpha)
            .round()
            .clamp(0.0, 100.0) as u8;
        if next != world.pack.cells.height[i] {
            world.pack.cells.height[i] = next;
            changed += 1;
        }
    }
    changed
}

/// Copies all current `pack.cells.height` values into their corresponding `grid.cells.height`.
pub fn sync_pack_to_grid_heights(world: &mut World) {
    let n = world
        .pack
        .cells
        .height
        .len()
        .min(world.pack.cells.grid_id.len());
    for i in 0..n {
        let gid = world.pack.cells.grid_id[i] as usize;
        if let Some(gh) = world.grid.cells.height.get_mut(gid) {
            *gh = world.pack.cells.height[i];
        }
    }
}

/// Reassigns `pack.cells.culture` for land cells within `radius_px` of `center_cell`.
pub fn paint_culture(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    culture_id: u16,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let mut changed = 0usize;
    let n = world
        .pack
        .points
        .len()
        .min(world.pack.cells.culture.len())
        .min(world.pack.cells.height.len());
    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        if (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) <= r2
            && world.pack.cells.culture[i] != culture_id
        {
            world.pack.cells.culture[i] = culture_id;
            changed += 1;
        }
    }
    changed
}

/// Reassigns `pack.cells.religion` for land cells within `radius_px` of `center_cell`.
pub fn paint_religion(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    religion_id: u16,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let mut changed = 0usize;
    let n = world
        .pack
        .points
        .len()
        .min(world.pack.cells.religion.len())
        .min(world.pack.cells.height.len());
    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        if (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) <= r2
            && world.pack.cells.religion[i] != religion_id
        {
            world.pack.cells.religion[i] = religion_id;
            changed += 1;
        }
    }
    changed
}

/// Reassigns `pack.cells.province` for land cells within `radius_px` of `center_cell`.
pub fn paint_province(
    world: &mut World,
    center_cell: usize,
    radius_px: f32,
    province_id: u16,
) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let mut changed = 0usize;
    let n = world
        .pack
        .points
        .len()
        .min(world.pack.cells.province.len())
        .min(world.pack.cells.height.len());
    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        if (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) <= r2
            && world.pack.cells.province[i] != province_id
        {
            world.pack.cells.province[i] = province_id;
            changed += 1;
        }
    }
    changed
}

/// Reassigns `pack.cells.biome` for land cells within `radius_px` of `center_cell`.
pub fn paint_biome(world: &mut World, center_cell: usize, radius_px: f32, biome_id: u8) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let mut changed = 0usize;
    let n = world
        .pack
        .points
        .len()
        .min(world.pack.cells.biome.len())
        .min(world.pack.cells.height.len());
    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        if (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) <= r2
            && world.pack.cells.biome[i] != biome_id
        {
            world.pack.cells.biome[i] = biome_id;
            changed += 1;
        }
    }
    changed
}

/// Adds land cells within `radius_px` of `center_cell` to `zone_id`.
pub fn paint_zone(world: &mut World, center_cell: usize, radius_px: f32, zone_id: u32) -> usize {
    let Some(&center) = world.pack.points.get(center_cell) else {
        return 0;
    };
    let r2 = radius_px.max(1.0).powi(2);
    let Some(zone) = world.zones.iter_mut().find(|z| z.id == zone_id) else {
        return 0;
    };
    let mut changed = 0usize;
    let n = world.pack.points.len().min(world.pack.cells.height.len());
    for i in 0..n {
        if world.pack.cells.height[i] < 20 {
            continue;
        }
        let p = world.pack.points[i];
        if (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) <= r2 {
            let cid = i as u32;
            if !zone.cells.contains(&cid) {
                zone.cells.push(cid);
                changed += 1;
            }
        }
    }
    changed
}

/// Merges state `from_id` into `into_id`, reassigning cells, burgs and provinces.
pub fn merge_states(world: &mut World, from_id: u16, into_id: u16) -> Result<(), EditError> {
    if from_id == 0 || into_id == 0 || from_id == into_id {
        return Err(EditError::EntityNotFound {
            what: "state",
            id: from_id,
            len: world.states.len(),
        });
    }
    let len = world.states.len();
    if !world.states.iter().any(|s| s.id == into_id && !s.removed) {
        return Err(EditError::EntityNotFound {
            what: "state",
            id: into_id,
            len,
        });
    }
    let from = world
        .states
        .iter_mut()
        .find(|s| s.id == from_id && !s.removed)
        .ok_or(EditError::EntityNotFound {
            what: "state",
            id: from_id,
            len,
        })?;
    from.removed = true;
    for s in &mut world.pack.cells.state {
        if *s == from_id {
            *s = into_id;
        }
    }
    for b in &mut world.burgs {
        if b.state == from_id {
            b.state = into_id;
            b.is_capital = false;
        }
    }
    for p in &mut world.provinces {
        if p.state == from_id {
            p.state = into_id;
        }
    }
    Ok(())
}

/// Creates a new state centered at `cell_id` and paints a small initial territory.
pub fn add_state_at_cell(
    world: &mut World,
    cell_id: usize,
    name: &str,
    hex_color: &str,
) -> Result<u16, EditError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "state",
            id: 0,
        });
    }
    let color = crate::color::normalize_hex(hex_color)?;
    let h = world
        .pack
        .cells
        .height
        .get(cell_id)
        .copied()
        .ok_or(EditError::InvalidCell {
            cell_id,
            reason: "does not exist",
        })?;
    if h < 20 {
        return Err(EditError::InvalidCell {
            cell_id,
            reason: "is water (states require land)",
        });
    }
    let pos = world
        .pack
        .points
        .get(cell_id)
        .copied()
        .unwrap_or([0.0, 0.0]);
    let next_id = world
        .states
        .iter()
        .map(|s| s.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1);
    let culture = world.pack.cells.culture.get(cell_id).copied().unwrap_or(0);
    world.states.push(vor_core::entities::state::State {
        id: next_id,
        name: trimmed.to_string(),
        full_name: format!("Kingdom of {trimmed}"),
        form: vor_core::entities::state::GovernmentForm::Monarchy,
        color,
        center_cell: cell_id as u32,
        pole_of_inaccessibility: pos,
        culture,
        expansionism: 1.0,
        sales_tax: 0.05,
        ..vor_core::entities::state::State::placeholder()
    });
    paint_state_border(world, cell_id, 25.0, next_id);
    Ok(next_id)
}
