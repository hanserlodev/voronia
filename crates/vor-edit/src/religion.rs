use vor_core::World;

use crate::color::normalize_hex;
use crate::error::EditError;

pub fn rename_religion(
    world: &mut World,
    religion_id: u16,
    new_name: &str,
) -> Result<(), EditError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(EditError::EmptyName {
            what: "religion",
            id: religion_id,
        });
    }
    let len = world.religions.len();
    let rel = world
        .religions
        .iter_mut()
        .find(|r| r.id == religion_id)
        .ok_or(EditError::EntityNotFound {
            what: "religion",
            id: religion_id,
            len,
        })?;
    rel.name = trimmed.to_string();
    Ok(())
}

pub fn set_religion_color(world: &mut World, religion_id: u16, hex: &str) -> Result<(), EditError> {
    let normalized = normalize_hex(hex)?;
    let len = world.religions.len();
    let rel = world
        .religions
        .iter_mut()
        .find(|r| r.id == religion_id)
        .ok_or(EditError::EntityNotFound {
            what: "religion",
            id: religion_id,
            len,
        })?;
    rel.color = normalized;
    Ok(())
}

/// Soft-removes a state (FMG `removeState`): marks `removed = true` and clears cell/burg/province refs.
pub fn remove_state(world: &mut World, state_id: u16) -> Result<(), EditError> {
    if state_id == 0 {
        return Err(EditError::EntityNotFound {
            what: "state",
            id: 0,
            len: world.states.len(),
        });
    }
    let len = world.states.len();
    let st =
        world
            .states
            .iter_mut()
            .find(|s| s.id == state_id)
            .ok_or(EditError::EntityNotFound {
                what: "state",
                id: state_id,
                len,
            })?;
    st.removed = true;
    for cell_state in &mut world.pack.cells.state {
        if *cell_state == state_id {
            *cell_state = 0;
        }
    }
    for b in &mut world.burgs {
        if b.state == state_id {
            b.state = 0;
            b.is_capital = false;
        }
    }
    for p in &mut world.provinces {
        if p.state == state_id {
            p.removed = true;
        }
    }
    Ok(())
}

/// Soft-removes a province and clears cell references.
pub fn remove_province(world: &mut World, province_id: u16) -> Result<(), EditError> {
    if province_id == 0 {
        return Err(EditError::EntityNotFound {
            what: "province",
            id: 0,
            len: world.provinces.len(),
        });
    }
    let len = world.provinces.len();
    let pr = world
        .provinces
        .iter_mut()
        .find(|p| p.id == province_id)
        .ok_or(EditError::EntityNotFound {
            what: "province",
            id: province_id,
            len,
        })?;
    pr.removed = true;
    for cell_prov in &mut world.pack.cells.province {
        if *cell_prov == province_id {
            *cell_prov = 0;
        }
    }
    Ok(())
}

/// Soft-removes a culture and clears cell references.
pub fn remove_culture(world: &mut World, culture_id: u16) -> Result<(), EditError> {
    if culture_id == 0 {
        return Err(EditError::EntityNotFound {
            what: "culture",
            id: 0,
            len: world.cultures.len(),
        });
    }
    let len = world.cultures.len();
    let cu = world
        .cultures
        .iter_mut()
        .find(|c| c.id == culture_id)
        .ok_or(EditError::EntityNotFound {
            what: "culture",
            id: culture_id,
            len,
        })?;
    cu.removed = true;
    for cell_cul in &mut world.pack.cells.culture {
        if *cell_cul == culture_id {
            *cell_cul = 0;
        }
    }
    Ok(())
}

/// Soft-removes a religion and clears cell references.
pub fn remove_religion(world: &mut World, religion_id: u16) -> Result<(), EditError> {
    if religion_id == 0 {
        return Err(EditError::EntityNotFound {
            what: "religion",
            id: 0,
            len: world.religions.len(),
        });
    }
    let len = world.religions.len();
    let rel = world
        .religions
        .iter_mut()
        .find(|r| r.id == religion_id)
        .ok_or(EditError::EntityNotFound {
            what: "religion",
            id: religion_id,
            len,
        })?;
    rel.removed = true;
    for cell_rel in &mut world.pack.cells.religion {
        if *cell_rel == religion_id {
            *cell_rel = 0;
        }
    }
    Ok(())
}
