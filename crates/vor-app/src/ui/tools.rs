use vor_core::entities::river::River;
use vor_core::entities::route::{Route, RouteGroup};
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
    PaintCulture,
    PaintReligion,
    PaintProvince,
    PaintBiome,
    PaintZone,
    CreateRiver,
    CreateRoute,
    Ruler,
}

#[derive(Debug, Clone)]
pub struct ToolState {
    pub brush_mode: BrushMode,
    pub brush_radius: f32,
    pub brush_power: i16,
    pub flatten_target: u8,
    pub target_state_id: u16,
    pub target_culture_id: u16,
    pub target_religion_id: u16,
    pub target_province_id: u16,
    pub target_biome_id: u8,
    pub target_zone_id: u32,
    pub route_create_group: RouteGroup,
    pub draft_cells: Vec<u32>,
    pub draft_points: Vec<[f32; 2]>,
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
            target_culture_id: 1,
            target_religion_id: 1,
            target_province_id: 1,
            target_biome_id: 1,
            target_zone_id: 0,
            route_create_group: RouteGroup::Roads,
            draft_cells: Vec::new(),
            draft_points: Vec::new(),
            new_burg_name: String::new(),
            status_msg: None,
        }
    }
}

pub struct ToolsContext<'a> {
    pub world: &'a mut World,
    pub dirty: &'a mut bool,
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
    egui::CollapsingHeader::new("Atlas & Geography")
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.toggle_value(&mut ctx.overviews.show_heightmap_editor, "Heightmap");
                ui.toggle_value(&mut ctx.overviews.show_biomes, "Biomes");
                ui.toggle_value(&mut ctx.overviews.show_rivers, "Rivers");
                ui.toggle_value(&mut ctx.overviews.show_lakes, "Lakes");
                ui.toggle_value(&mut ctx.overviews.show_routes, "Routes");
                ui.toggle_value(&mut ctx.overviews.show_world_config, "Climate");
                ui.toggle_value(&mut ctx.overviews.show_transform, "Transform");
            });
        });

    egui::CollapsingHeader::new("Realm & Society")
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.toggle_value(&mut ctx.overviews.show_states, "States");
                ui.toggle_value(&mut ctx.overviews.show_provinces, "Provinces");
                ui.toggle_value(&mut ctx.overviews.show_cultures, "Cultures");
                ui.toggle_value(&mut ctx.overviews.show_religions, "Religions");
                ui.toggle_value(&mut ctx.overviews.show_burgs, "Burgs");
                ui.toggle_value(&mut ctx.overviews.show_diplomacy, "Diplomacy");
                ui.toggle_value(&mut ctx.overviews.show_namesbases, "Names");
            });
        });

    egui::CollapsingHeader::new("Economy & Trade")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.toggle_value(&mut ctx.overviews.show_goods, "Goods");
                ui.toggle_value(&mut ctx.overviews.show_markets, "Markets");
                ui.toggle_value(&mut ctx.overviews.show_production, "Production");
                ui.toggle_value(&mut ctx.overviews.show_deals, "Deals");
                ui.toggle_value(&mut ctx.overviews.show_compare_prices, "Prices");
                ui.toggle_value(&mut ctx.overviews.show_production_chains, "Chains");
            });
        });

    egui::CollapsingHeader::new("Annotations & Analysis")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.toggle_value(&mut ctx.overviews.show_markers, "Markers");
                ui.toggle_value(&mut ctx.overviews.show_notes, "Notes");
                ui.toggle_value(&mut ctx.overviews.show_zones, "Zones");
                ui.toggle_value(&mut ctx.overviews.show_charts, "Charts");
                ui.toggle_value(&mut ctx.overviews.show_elevation_profile, "Elevation");
                ui.toggle_value(&mut ctx.overviews.show_temperature_graph, "Temp Graph");
                ui.toggle_value(&mut ctx.overviews.show_minimap, "Minimap");
            });
        });

    ui.separator();
    ui.heading("Brushes & Creators (Shift + Left Click)");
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
            BrushMode::SmoothTerrain,
            "Smooth",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::FlattenTerrain,
            "Flatten",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintStateBorder,
            "State",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintCulture,
            "Culture",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintReligion,
            "Religion",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintProvince,
            "Province",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::PaintBiome,
            "Biome",
        );
        ui.selectable_value(&mut ctx.tool_state.brush_mode, BrushMode::PaintZone, "Zone");
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::CreateRiver,
            "+River",
        );
        ui.selectable_value(
            &mut ctx.tool_state.brush_mode,
            BrushMode::CreateRoute,
            "+Route",
        );
        ui.selectable_value(&mut ctx.tool_state.brush_mode, BrushMode::Ruler, "Ruler");
    });

    let is_radius_brush = matches!(
        ctx.tool_state.brush_mode,
        BrushMode::RaiseTerrain
            | BrushMode::LowerTerrain
            | BrushMode::SmoothTerrain
            | BrushMode::FlattenTerrain
            | BrushMode::PaintStateBorder
            | BrushMode::PaintCulture
            | BrushMode::PaintReligion
            | BrushMode::PaintProvince
            | BrushMode::PaintBiome
            | BrushMode::PaintZone
    );
    if is_radius_brush {
        ui.add(egui::Slider::new(&mut ctx.tool_state.brush_radius, 8.0..=150.0).text("Radius"));
    }

    match ctx.tool_state.brush_mode {
        BrushMode::RaiseTerrain | BrushMode::LowerTerrain => {
            ui.add(egui::Slider::new(&mut ctx.tool_state.brush_power, 2..=40).text("Power"));
        }
        BrushMode::FlattenTerrain => {
            ui.add(egui::Slider::new(&mut ctx.tool_state.flatten_target, 0..=100).text("Target"));
        }
        BrushMode::PaintStateBorder => {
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
        BrushMode::PaintCulture => {
            let sel = ctx
                .world
                .cultures
                .iter()
                .find(|c| c.id == ctx.tool_state.target_culture_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "Wildlands".into());
            egui::ComboBox::from_id_salt("brush_target_culture")
                .selected_text(sel)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut ctx.tool_state.target_culture_id, 0, "Wildlands");
                    for c in ctx.world.cultures.iter().filter(|c| c.id > 0 && !c.removed) {
                        ui.selectable_value(&mut ctx.tool_state.target_culture_id, c.id, &c.name);
                    }
                });
        }
        BrushMode::PaintReligion => {
            let sel = ctx
                .world
                .religions
                .iter()
                .find(|r| r.id == ctx.tool_state.target_religion_id)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| "None".into());
            egui::ComboBox::from_id_salt("brush_target_religion")
                .selected_text(sel)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut ctx.tool_state.target_religion_id, 0, "None");
                    for r in ctx
                        .world
                        .religions
                        .iter()
                        .filter(|r| r.id > 0 && !r.removed)
                    {
                        ui.selectable_value(&mut ctx.tool_state.target_religion_id, r.id, &r.name);
                    }
                });
        }
        BrushMode::PaintProvince => {
            let sel = ctx
                .world
                .provinces
                .iter()
                .find(|p| p.id == ctx.tool_state.target_province_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "None".into());
            egui::ComboBox::from_id_salt("brush_target_province")
                .selected_text(sel)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut ctx.tool_state.target_province_id, 0, "None");
                    for p in ctx
                        .world
                        .provinces
                        .iter()
                        .filter(|p| p.id > 0 && !p.removed)
                    {
                        ui.selectable_value(&mut ctx.tool_state.target_province_id, p.id, &p.name);
                    }
                });
        }
        BrushMode::PaintBiome => {
            let sel = ctx
                .world
                .biomes
                .iter()
                .find(|b| b.id == ctx.tool_state.target_biome_id)
                .map(|b| b.name.clone())
                .unwrap_or_else(|| "Biome".into());
            egui::ComboBox::from_id_salt("brush_target_biome")
                .selected_text(sel)
                .show_ui(ui, |ui| {
                    for b in ctx.world.biomes.iter().filter(|b| b.id > 0) {
                        ui.selectable_value(&mut ctx.tool_state.target_biome_id, b.id, &b.name);
                    }
                });
        }
        BrushMode::PaintZone => {
            let sel = ctx
                .world
                .zones
                .iter()
                .find(|z| z.id == ctx.tool_state.target_zone_id)
                .map(|z| z.name.clone())
                .unwrap_or_else(|| "(pick or create zone)".into());
            egui::ComboBox::from_id_salt("brush_target_zone")
                .selected_text(sel)
                .show_ui(ui, |ui| {
                    for z in &ctx.world.zones {
                        ui.selectable_value(&mut ctx.tool_state.target_zone_id, z.id, &z.name);
                    }
                });
        }
        BrushMode::CreateRiver => {
            ui.label(format!(
                "Draft river: {} cells",
                ctx.tool_state.draft_cells.len()
            ));
            ui.horizontal(|ui| {
                if ui.button("Finish River").clicked() && ctx.tool_state.draft_cells.len() >= 2 {
                    let next_id = ctx
                        .world
                        .rivers
                        .iter()
                        .map(|r| r.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1)
                        .max(1);
                    let path = ctx.tool_state.draft_cells.clone();
                    let source = path[0];
                    let mouth = *path.last().unwrap_or(&source);
                    let len_px: f32 = path
                        .windows(2)
                        .map(|w| {
                            let a = ctx
                                .world
                                .pack
                                .points
                                .get(w[0] as usize)
                                .copied()
                                .unwrap_or([0.0; 2]);
                            let b = ctx
                                .world
                                .pack
                                .points
                                .get(w[1] as usize)
                                .copied()
                                .unwrap_or([0.0; 2]);
                            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
                        })
                        .sum();
                    for &c in &path {
                        if let Some(slot) = ctx.world.pack.cells.river.get_mut(c as usize) {
                            *slot = next_id;
                        }
                    }
                    ctx.world.rivers.push(River {
                        id: next_id,
                        name: format!("River #{next_id}"),
                        source_cell: source,
                        mouth_cell: mouth,
                        parent_river: None,
                        basin_id: next_id,
                        discharge_m3s: 60.0,
                        length_km: len_px,
                        width_km: 0.5,
                        width_factor: 1.2,
                        source_width_km: 0.08,
                        type_name: "River".into(),
                        cell_path: path,
                        meandered_points: Vec::new(),
                    });
                    ctx.tool_state.draft_cells.clear();
                    ctx.tool_state.draft_points.clear();
                    ctx.tool_state.status_msg = Some(format!("Created River #{next_id}"));
                    *ctx.dirty = true;
                }
                if ui.button("Clear").clicked() {
                    ctx.tool_state.draft_cells.clear();
                    ctx.tool_state.draft_points.clear();
                }
            });
        }
        BrushMode::CreateRoute => {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut ctx.tool_state.route_create_group,
                    RouteGroup::Roads,
                    "Road",
                );
                ui.selectable_value(
                    &mut ctx.tool_state.route_create_group,
                    RouteGroup::Trails,
                    "Trail",
                );
                ui.selectable_value(
                    &mut ctx.tool_state.route_create_group,
                    RouteGroup::Searoutes,
                    "Sea",
                );
            });
            ui.label(format!(
                "Draft route: {} pts",
                ctx.tool_state.draft_points.len()
            ));
            ui.horizontal(|ui| {
                if ui.button("Finish Route").clicked() && ctx.tool_state.draft_points.len() >= 2 {
                    let next_id = ctx
                        .world
                        .routes
                        .iter()
                        .map(|r| r.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1)
                        .max(1);
                    let pts: Vec<[f32; 3]> = ctx
                        .tool_state
                        .draft_points
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let cid = ctx.tool_state.draft_cells.get(i).copied().unwrap_or(0);
                            [p[0], p[1], cid as f32]
                        })
                        .collect();
                    let length: f32 = pts
                        .windows(2)
                        .map(|w| ((w[0][0] - w[1][0]).powi(2) + (w[0][1] - w[1][1]).powi(2)).sqrt())
                        .sum();
                    ctx.world.routes.push(Route {
                        id: next_id,
                        group: ctx.tool_state.route_create_group,
                        feature: 0,
                        points: pts,
                        length,
                    });
                    ctx.tool_state.draft_cells.clear();
                    ctx.tool_state.draft_points.clear();
                    ctx.tool_state.status_msg = Some(format!("Created Route #{next_id}"));
                    *ctx.dirty = true;
                }
                if ui.button("Clear").clicked() {
                    ctx.tool_state.draft_cells.clear();
                    ctx.tool_state.draft_points.clear();
                }
            });
        }
        BrushMode::Ruler => {
            let px: f32 = ctx
                .tool_state
                .draft_points
                .windows(2)
                .map(|w| ((w[0][0] - w[1][0]).powi(2) + (w[0][1] - w[1][1]).powi(2)).sqrt())
                .sum();
            let km = px * ctx.world.settings.distance_scale;
            ui.label(format!(
                "Ruler: {} pts · {:.1} {}",
                ctx.tool_state.draft_points.len(),
                km,
                ctx.world.settings.distance_unit
            ));
            if ui.button("Clear Ruler").clicked() {
                ctx.tool_state.draft_cells.clear();
                ctx.tool_state.draft_points.clear();
            }
        }
        BrushMode::None | BrushMode::SmoothTerrain => {}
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
