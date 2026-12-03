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
