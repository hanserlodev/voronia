//! `vor-edit` — Voronia editing commands and undo/redo.
//!
//! In Phase 5 commands are direct mutation (no Command stack). The caller
//! marks the app as dirty and regenerates meshes of affected layers. Undo/redo
//! with the Command pattern arrives in Phase 6.
//!
//! Mutators always look up entities by `id` field (not by position in the
//! Vec), because the `.map` loader omits placeholders with `skip(1)`.

pub mod brush;
pub mod burg;
pub mod color;
pub mod culture;
pub mod error;
pub mod province;
pub mod religion;
pub mod river;
pub mod state;
pub mod world_env;

pub use brush::{
    add_burg_at_cell, add_state_at_cell, delete_burg, flatten_heightmap, merge_states, paint_biome,
    paint_culture, paint_heightmap, paint_province, paint_religion, paint_state_border, paint_zone,
    shift_heightmap_global, smooth_heightmap, smooth_heightmap_global, sync_pack_to_grid_heights,
};
pub use burg::{
    rename_burg, set_burg_features, set_burg_group, set_burg_kind, set_burg_population,
    toggle_burg_capital,
};
pub use color::normalize_hex;
pub use culture::{rename_culture, set_culture_color};
pub use error::EditError;
pub use province::{rename_province, set_province_color};
pub use religion::{
    remove_culture, remove_province, remove_religion, remove_state, rename_religion,
    set_religion_color,
};
pub use river::{remove_river, rename_river, set_river_type, set_river_width_factor};
pub use state::{rename_state, set_state_color, set_state_form};
pub use world_env::{
    rename_biome, rename_lake, set_biome_color, set_biome_habitability, set_biome_move_cost,
    set_lake_group,
};

/// Ephemeral editing state for egui bindings.
///
/// Edits happen on the real World through this crate's functions; this struct
/// only tracks the dirty flag and temporary string buffers so egui can show
/// text fields without asking the user to "confirm" each keystroke.
#[derive(Debug, Clone, Default)]
pub struct EditBuffer {
    pub selected_entity_id: Option<SelectedEntity>,
    /// Temporary string for the rename field (egui text edit).
    pub rename_buffer: String,
    /// Temporary string for the hex color field.
    pub color_buffer: String,
    /// Temporary numeric buffer for river width factor.
    pub width_factor_buffer: f32,
    /// Dirty flag: set to `true` after each mutation. The app reads it and
    /// resets it to `false` after regenerating meshes.
    pub dirty: bool,
}

/// Which entity is selected in the inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedEntity {
    State(u16),
    Burg(u16),
    Province(u16),
    Culture(u16),
    River(u16),
}

impl EditBuffer {
    pub fn clear_selection(&mut self) {
        self.selected_entity_id = None;
        self.rename_buffer.clear();
        self.color_buffer.clear();
        self.width_factor_buffer = 1.0;
    }

    /// Populates the buffers from the selected entity (to bind to egui).
    pub fn load_entity(&mut self, world: &vor_core::World) {
        match self.selected_entity_id {
            Some(SelectedEntity::State(id)) => {
                if let Some(s) = world.states.iter().find(|s| s.id == id) {
                    self.rename_buffer = s.name.clone();
                    self.color_buffer = s.color.clone();
                }
            }
            Some(SelectedEntity::Province(id)) => {
                if let Some(p) = world.provinces.iter().find(|p| p.id == id) {
                    self.rename_buffer = p.name.clone();
                    self.color_buffer = p.color.clone();
                }
            }
            Some(SelectedEntity::Burg(id)) => {
                if let Some(b) = world.burgs.iter().find(|b| b.id == id) {
                    self.rename_buffer = b.name.clone();
                }
            }
            Some(SelectedEntity::Culture(id)) => {
                if let Some(c) = world.cultures.iter().find(|c| c.id == id) {
                    self.rename_buffer = c.name.clone();
                    self.color_buffer = c.color.clone();
                }
            }
            Some(SelectedEntity::River(id)) => {
                if let Some(r) = world.rivers.iter().find(|r| r.id == id) {
                    self.rename_buffer = r.name.clone();
                    self.width_factor_buffer = if r.width_factor > 0.0 {
                        r.width_factor
                    } else {
                        1.0
                    };
                }
            }
            None => {}
        }
    }
}
