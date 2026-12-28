use vor_core::World;

use crate::error::EditError;

pub fn rename_river(world: &mut World, river_id: u16, new_name: &str) -> Result<(), EditError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "river",
            id: river_id,
        });
    }
    let len = world.rivers.len();
    let river =
        world
            .rivers
            .iter_mut()
            .find(|r| r.id == river_id)
            .ok_or(EditError::EntityNotFound {
                what: "river",
                id: river_id,
                len,
            })?;
    river.name = trimmed.to_string();
    Ok(())
}

pub fn set_river_width_factor(
    world: &mut World,
    river_id: u16,
    width_factor: f32,
) -> Result<(), EditError> {
    if !width_factor.is_finite() || width_factor <= 0.0 {
        return Err(EditError::InvalidValue {
            what: "width_factor",
            value: width_factor,
        });
    }
    let len = world.rivers.len();
    let river =
        world
            .rivers
            .iter_mut()
            .find(|r| r.id == river_id)
            .ok_or(EditError::EntityNotFound {
                what: "river",
                id: river_id,
                len,
            })?;
    river.width_factor = width_factor.clamp(0.1, 10.0);
    Ok(())
}

pub fn set_river_type(world: &mut World, river_id: u16, type_name: &str) -> Result<(), EditError> {
    let trimmed = type_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "river type",
            id: river_id,
        });
    }
    let len = world.rivers.len();
    let river =
        world
            .rivers
            .iter_mut()
            .find(|r| r.id == river_id)
            .ok_or(EditError::EntityNotFound {
                what: "river",
                id: river_id,
                len,
            })?;
    river.type_name = trimmed.to_string();
    Ok(())
}

pub fn remove_river(world: &mut World, river_id: u16) -> Result<(), EditError> {
    let len = world.rivers.len();
    let idx =
        world
            .rivers
            .iter()
            .position(|r| r.id == river_id)
            .ok_or(EditError::EntityNotFound {
                what: "river",
                id: river_id,
                len,
            })?;
    world.rivers.remove(idx);
    for r in &mut world.pack.cells.river {
        if *r == river_id {
            *r = 0;
        }
    }
    Ok(())
}
