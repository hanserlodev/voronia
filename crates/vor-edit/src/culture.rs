use vor_core::World;

use crate::color::normalize_hex;
use crate::error::EditError;

pub fn rename_culture(world: &mut World, culture_id: u16, new_name: &str) -> Result<(), EditError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "culture",
            id: culture_id,
        });
    }
    let len = world.cultures.len();
    let culture = world
        .cultures
        .iter_mut()
        .find(|c| c.id == culture_id)
        .ok_or(EditError::EntityNotFound {
            what: "culture",
            id: culture_id,
            len,
        })?;
    culture.name = trimmed.to_string();
    Ok(())
}

pub fn set_culture_color(world: &mut World, culture_id: u16, hex: &str) -> Result<(), EditError> {
    let normalized = normalize_hex(hex)?;
    let len = world.cultures.len();
    let culture = world
        .cultures
        .iter_mut()
        .find(|c| c.id == culture_id)
        .ok_or(EditError::EntityNotFound {
            what: "culture",
            id: culture_id,
            len,
        })?;
    culture.color = normalized;
    Ok(())
}
