use vor_core::feature::{FeatureType, LakeGroup};
use vor_core::World;

use crate::color::normalize_hex;
use crate::error::EditError;

pub fn rename_biome(world: &mut World, biome_id: u8, new_name: &str) -> Result<(), EditError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "biome",
            id: biome_id as u16,
        });
    }
    let len = world.biomes.len();
    let b =
        world
            .biomes
            .iter_mut()
            .find(|b| b.id == biome_id)
            .ok_or(EditError::EntityNotFound {
                what: "biome",
                id: biome_id as u16,
                len,
            })?;
    b.name = trimmed.to_string();
    Ok(())
}

pub fn set_biome_color(world: &mut World, biome_id: u8, hex: &str) -> Result<(), EditError> {
    let normalized = normalize_hex(hex)?;
    let len = world.biomes.len();
    let b =
        world
            .biomes
            .iter_mut()
            .find(|b| b.id == biome_id)
            .ok_or(EditError::EntityNotFound {
                what: "biome",
                id: biome_id as u16,
                len,
            })?;
    b.color = normalized;
    Ok(())
}

pub fn set_biome_habitability(
    world: &mut World,
    biome_id: u8,
    habitability: f32,
) -> Result<(), EditError> {
    let len = world.biomes.len();
    let b =
        world
            .biomes
            .iter_mut()
            .find(|b| b.id == biome_id)
            .ok_or(EditError::EntityNotFound {
                what: "biome",
                id: biome_id as u16,
                len,
            })?;
    b.habitability = habitability.clamp(0.0, 200.0);
    Ok(())
}

pub fn set_biome_move_cost(
    world: &mut World,
    biome_id: u8,
    move_cost: f32,
) -> Result<(), EditError> {
    let len = world.biomes.len();
    let b =
        world
            .biomes
            .iter_mut()
            .find(|b| b.id == biome_id)
            .ok_or(EditError::EntityNotFound {
                what: "biome",
                id: biome_id as u16,
                len,
            })?;
    b.move_cost = move_cost.clamp(0.0, 5000.0);
    Ok(())
}

pub fn set_lake_group(
    world: &mut World,
    feature_id: u32,
    group: LakeGroup,
) -> Result<(), EditError> {
    let len = world.pack.features.len();
    let feat = world
        .pack
        .features
        .iter_mut()
        .find(|f| f.id == feature_id && f.kind == FeatureType::Lake)
        .ok_or(EditError::EntityNotFound {
            what: "lake",
            id: feature_id as u16,
            len,
        })?;
    feat.lake_group = Some(group);
    Ok(())
}

pub fn rename_lake(world: &mut World, feature_id: u32, new_name: &str) -> Result<(), EditError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "lake",
            id: feature_id as u16,
        });
    }
    let len = world.pack.features.len();
    let feat = world
        .pack
        .features
        .iter_mut()
        .find(|f| f.id == feature_id && f.kind == FeatureType::Lake)
        .ok_or(EditError::EntityNotFound {
            what: "lake",
            id: feature_id as u16,
            len,
        })?;
    feat.name = Some(trimmed.to_string());
    Ok(())
}
