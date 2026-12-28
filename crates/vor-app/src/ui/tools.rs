use vor_core::World;
use vor_edit::{EditBuffer, SelectedEntity};
use vor_render::{Camera, LayerFlags};

use crate::ui::{OverviewsState, TabId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrushMode {
    #[default]
    None,
    RaiseTerrain,
    LowerTerrain,
    SmoothTerrain,
    FlattenTerrain,
    PaintStateBorder,
}

#[derive(Debug, Clone)]
pub struct ToolState {
    pub brush_mode: BrushMode,
    pub brush_radius: f32,
    pub brush_power: i16,
    pub flatten_target: u8,
    pub target_state_id: u16,
    pub new_burg_name: String,
    pub status_msg: Option<String>,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            brush_mode: BrushMode::None,
            brush_radius: 35.0,
            brush_power: 12,
            flatten_target: 35,
            target_state_id: 1,
            new_burg_name: String::new(),
            status_msg: None,
        }
    }
}

pub struct ToolsContext<'a> {
    pub world: &'a mut World,
    pub dirty: &'a mut bool,
    pub undo_requested: &'a mut bool,
    pub redo_requested: &'a mut bool,
    pub tool_state: &'a mut ToolState,
    pub overviews: &'a mut OverviewsState,
    pub edit_buffer: &'a mut EditBuffer,
    pub active_tab: &'a mut TabId,
    pub picked_cell: Option<usize>,
    pub layer_flags: &'a mut LayerFlags,
    pub camera: &'a mut Camera,
    pub mesh_bounds: ([f32; 2], [f32; 2]),
}

pub fn show(ui: &mut egui::Ui, ctx: ToolsContext<'_>) {
    ui.heading("Overviews");
    ui.horizontal_wrapped(|ui| {
        ui.toggle_value(&mut ctx.overviews.show_states, "States");
        ui.toggle_value(&mut ctx.overviews.show_provinces, "Provinces");
        ui.toggle_value(&mut ctx.overviews.show_cultures, "Cultures");
        ui.toggle_value(&mut ctx.overviews.show_religions, "Religions");
        ui.toggle_value(&mut ctx.overviews.show_burgs, "Burgs");
        ui.toggle_value(&mut ctx.overviews.show_diplomacy, "Diplomacy");
        ui.toggle_value(&mut ctx.overviews.show_rivers, "Rivers");
        ui.toggle_value(&mut ctx.overviews.show_biomes, "Biomes");
        ui.toggle_value(&mut ctx.overviews.show_lakes, "Lakes");
        ui.toggle_value(&mut ctx.overviews.show_routes, "Routes");
        ui.toggle_value(&mut ctx.overviews.show_goods, "Goods");
        ui.toggle_value(&mut ctx.overviews.show_markets, "Markets");
        ui.toggle_value(&mut ctx.overviews.show_deals, "Deals");
        ui.toggle_value(&mut ctx.overviews.show_production, "Production");
        ui.toggle_value(&mut ctx.overviews.show_heightmap_editor, "Heightmap");
        ui.toggle_value(&mut ctx.overviews.show_markers, "Markers");
        ui.toggle_value(&mut ctx.overviews.show_notes, "Notes");
        ui.toggle_value(&mut ctx.overviews.show_zones, "Zones");
        ui.toggle_value(&mut ctx.overviews.show_namesbases, "Names");
        ui.toggle_value(&mut ctx.overviews.show_charts, "Charts");
        ui.toggle_value(&mut ctx.overviews.show_minimap, "Minimap");
    });

    ui.separator();
    ui.heading("History");
    ui.horizontal(|ui| {
        if ui.button("Undo (Ctrl+Z)").clicked() {
            *ctx.undo_requested = true;
        }
        if ui.button("Redo (Ctrl+Y)").clicked() {
            *ctx.redo_requested = true;
        }
    });

    ui.separator();
    ui.heading("Brushes (Shift + Left Click)");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut ctx.tool_state.brush_mode, BrushMode::None, "Off");
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::RaiseTerrain,
            "Raise",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::LowerTerrain,
            "Lower",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintStateBorder,
            "Borders",
        );
    });
    if ctx.tool_state.brush_mode != BrushMode::None {
        ui.add(egui::Slider::new(&mut ctx.tool_state.brush_radius, 8.0..=150.0).text("Radius"));
        if matches!(
            ctx.tool_state.brush_mode,
            BrushMode::RaiseTerrain | BrushMode::LowerTerrain
        ) {
            ui.add(egui::Slider::new(&mut ctx.tool_state.brush_power, 2..=40).text("Power"));
        } else if ctx.tool_state.brush_mode == BrushMode::PaintStateBorder {
            let selected_name = if ctx.tool_state.target_state_id == 0 {
                "Wildlands".to_string()
            } else {
                ctx.world
                    .states
                    .iter()
                    .find(|s| s.id == ctx.tool_state.target_state_id)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| format!("State #{}", ctx.tool_state.target_state_id))
            };
            egui::ComboBox::from_id_salt("brush_target_state")
                .selected_text(selected_name)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut ctx.tool_state.target_state_id, 0, "Wildlands");
                    for s in ctx.world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                        ui.selectable_value(&mut ctx.tool_state.target_state_id, s.id, &s.name);
                    }
                });
        }
    }

    ui.separator();
    ui.heading("Edit Entity");
    ui.horizontal_wrapped(|ui| {
        if ui.button("First State").clicked() {
            if let Some(s) = ctx.world.states.iter().find(|s| s.id > 0 && !s.removed) {
                ctx.edit_buffer.selected_entity_id = Some(SelectedEntity::State(s.id));
                ctx.edit_buffer.load_entity(ctx.world);
                *ctx.active_tab = TabId::Info;
            }
        }
        if ui.button("First Burg").clicked() {
            if let Some(b) = ctx.world.burgs.iter().find(|b| b.id > 0 && !b.removed) {
                ctx.edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(b.id));
                ctx.edit_buffer.load_entity(ctx.world);
                *ctx.active_tab = TabId::Info;
            }
        }
        if ui.button("First River").clicked() {
            if let Some(r) = ctx.world.rivers.first() {
                ctx.edit_buffer.selected_entity_id = Some(SelectedEntity::River(r.id));
                ctx.edit_buffer.load_entity(ctx.world);
                *ctx.active_tab = TabId::Info;
            }
        }
        if ui.button("First Culture").clicked() {
            if let Some(c) = ctx.world.cultures.iter().find(|c| c.id > 0 && !c.removed) {
                ctx.edit_buffer.selected_entity_id = Some(SelectedEntity::Culture(c.id));
                ctx.edit_buffer.load_entity(ctx.world);
                *ctx.active_tab = TabId::Info;
            }
        }
    });

    ui.separator();
    ui.heading("Regenerate");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Rivers").clicked() {
            let n = ctx.world.pack.cells.len();
            ctx.world.pack.cells.river = vec![0; n];
            ctx.world.pack.cells.confluence = vec![0; n];
            ctx.world.pack.cells.flux = vec![0; n];
            let mut rivers = vor_sim::river::RiverGenerator::generate(
                &mut ctx.world.pack,
                &ctx.world.grid,
                false,
                &[],
            );
            for r in &mut rivers {
                if r.name.is_empty() {
                    r.name = format!("River {}", r.id);
                }
            }
            ctx.world.rivers = rivers;
            ctx.tool_state.status_msg =
                Some(format!("Regenerated {} rivers", ctx.world.rivers.len()));
            *ctx.dirty = true;
        }
        if ui.button("Burgs").clicked() {
            let n = ctx.world.pack.cells.len();
            ctx.world.pack.cells.burg = vec![0; n];
            let seed = ctx.world.header.seed.parse::<u64>().unwrap_or(42);
            let options = vor_sim::worldgen::WorldgenOptions::randomized(
                &ctx.world.header.seed,
                ctx.world.grid.points.len() as u32,
            );
            let mut names = vor_sim::namegen::NameGenerator::new();
            vor_sim::burgs::rank_cells(&mut ctx.world.pack, &ctx.world.biomes);
            let mut burgs = vor_sim::burgs::generate_burgs(
                &mut ctx.world.pack,
                &ctx.world.cultures,
                &options.burgs,
                seed,
                &mut names,
            );
            vor_sim::burgs::specify_burgs(&mut ctx.world.pack, &mut burgs, seed);
            ctx.world.burgs = burgs;
            ctx.tool_state.status_msg = Some(format!(
                "Regenerated {} burgs",
                ctx.world.burgs.len().saturating_sub(1)
            ));
            *ctx.dirty = true;
        }
        if ui.button("States").clicked() {
            let n = ctx.world.pack.cells.len();
            ctx.world.pack.cells.state = vec![0; n];
            let seed = ctx.world.header.seed.parse::<u64>().unwrap_or(42);
            let options = vor_sim::worldgen::WorldgenOptions::randomized(
                &ctx.world.header.seed,
                ctx.world.grid.points.len() as u32,
            );
            let states = vor_sim::states::generate_states(
                &mut ctx.world.pack,
                &mut ctx.world.burgs,
                &ctx.world.cultures,
                &ctx.world.biomes,
                options.size_variety,
                options.growth_rate,
                seed,
            );
            ctx.world.states = states;
            ctx.tool_state.status_msg = Some(format!(
                "Regenerated {} states",
                ctx.world.states.len().saturating_sub(1)
            ));
            *ctx.dirty = true;
        }
    });

    ui.separator();
    ui.heading("Add Burg");
    ui.horizontal(|ui| {
        ui.label("Name:");
        ui.text_edit_singleline(&mut ctx.tool_state.new_burg_name);
    });
    if let Some(cid) = ctx.picked_cell {
        if ui.button(format!("Place at Cell #{cid}")).clicked() {
            let name = if ctx.tool_state.new_burg_name.trim().is_empty() {
                format!("Burg {}", ctx.world.burgs.len())
            } else {
                ctx.tool_state.new_burg_name.clone()
            };
            match vor_edit::add_burg_at_cell(ctx.world, cid, &name) {
                Ok(id) => {
                    ctx.tool_state.status_msg = Some(format!("Added Burg #{id} ({name})"));
                    ctx.tool_state.new_burg_name.clear();
                    *ctx.dirty = true;
                }
                Err(e) => {
                    ctx.tool_state.status_msg = Some(format!("Cannot add burg: {e}"));
                }
            }
        }
    } else {
        ui.label("Right-click a land cell first.");
    }

    ui.separator();
    ui.heading("Show");
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut ctx.layer_flags.cells, "Cells");
        ui.checkbox(&mut ctx.layer_flags.grid, "Grid");
        ui.checkbox(&mut ctx.layer_flags.coordinates, "Coords");
        ui.checkbox(&mut ctx.layer_flags.borders_state, "Borders");
        ui.checkbox(&mut ctx.layer_flags.burgs, "Burgs");
        ui.checkbox(&mut ctx.layer_flags.routes, "Routes");
    });
    if ui.button("Reset Zoom").clicked() {
        let (bmin, bmax) = ctx.mesh_bounds;
        ctx.camera.frame_bounds(bmin, bmax);
    }

    if let Some(msg) = &ctx.tool_state.status_msg {
        ui.separator();
        ui.label(msg);
    }
}
