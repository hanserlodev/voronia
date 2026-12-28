use std::collections::HashMap;

use vor_core::entities::marker::Marker;
use vor_core::entities::note::Note;

use crate::ui::overviews::{
    color_swatch, fmt_pop, focus_point, parse_hex_color32, OverviewsContext,
};
use crate::ui::{BrushMode, ToolState};

pub fn show_world_tools_windows(
    ctx: &egui::Context,
    oc: &mut OverviewsContext<'_>,
    tool_state: &mut ToolState,
    picked_cell: Option<usize>,
) {
    if oc.state.show_heightmap_editor {
        show_heightmap_window(ctx, oc, tool_state);
    }
    if oc.state.show_markers {
        show_markers_window(ctx, oc, picked_cell);
    }
    if oc.state.show_notes {
        show_notes_window(ctx, oc);
    }
    if oc.state.show_zones {
        show_zones_window(ctx, oc);
    }
    if oc.state.show_namesbases {
        show_namesbase_window(ctx, oc);
    }
    if oc.state.show_charts {
        show_charts_window(ctx, oc);
    }
    if oc.state.show_minimap {
        show_minimap_window(ctx, oc);
    }
    if oc.state.show_elevation_profile {
        show_elevation_profile_window(ctx, oc, tool_state);
    }
    if oc.state.show_temperature_graph {
        show_temperature_graph_window(ctx, oc);
    }
    if oc.state.show_world_config {
        show_world_config_window(ctx, oc);
    }
    if oc.state.show_transform {
        show_transform_window(ctx, oc);
    }
}

fn show_heightmap_window(
    ctx: &egui::Context,
    oc: &mut OverviewsContext<'_>,
    tool_state: &mut ToolState,
) {
    let mut open = oc.state.show_heightmap_editor;
    egui::Window::new("Heightmap Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([420.0, 380.0])
        .show(ctx, |ui| {
            ui.heading("Brushes (Shift + Left Click on map)");
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut tool_state.brush_mode, BrushMode::None, "Off");
                ui.selectable_value(&mut tool_state.brush_mode, BrushMode::RaiseTerrain, "Raise");
                ui.selectable_value(&mut tool_state.brush_mode, BrushMode::LowerTerrain, "Lower");
                ui.selectable_value(
                    &mut tool_state.brush_mode,
                    BrushMode::SmoothTerrain,
                    "Smooth",
                );
                ui.selectable_value(
                    &mut tool_state.brush_mode,
                    BrushMode::FlattenTerrain,
                    "Flatten",
                );
            });
            ui.add(egui::Slider::new(&mut tool_state.brush_radius, 8.0..=160.0).text("Radius"));
            match tool_state.brush_mode {
                BrushMode::RaiseTerrain | BrushMode::LowerTerrain => {
                    ui.add(egui::Slider::new(&mut tool_state.brush_power, 2..=40).text("Power"));
                }
                BrushMode::FlattenTerrain => {
                    ui.add(
                        egui::Slider::new(&mut tool_state.flatten_target, 0..=100)
                            .text("Target height"),
                    );
                }
                _ => {}
            }

            ui.separator();
            ui.heading("Rebuild Mode");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut oc.state.hm_regenerate_all, false, "Keep Countries");
                ui.selectable_value(&mut oc.state.hm_regenerate_all, true, "Regenerate All");
            });

            ui.separator();
            ui.heading("FMG Procedural Tools");
            let regen = oc.state.hm_regenerate_all;
            ui.horizontal_wrapped(|ui| {
                if ui.button("+ Hill").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Hill",
                        "1",
                        "40-60",
                        "20-80",
                        "20-80",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("+ Pit").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Pit",
                        "1",
                        "25-45",
                        "20-80",
                        "20-80",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("+ Range").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Range",
                        "1",
                        "45-65",
                        "15-85",
                        "15-85",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("+ Trough").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Trough",
                        "1",
                        "30-50",
                        "15-85",
                        "15-85",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("+ Strait").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Strait",
                        "4-8",
                        "vertical",
                        "0",
                        "0",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("Mask Edges").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Mask",
                        "2",
                        "0",
                        "0",
                        "0",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
                if ui.button("Invert X").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    crate::worldgen::apply_heightmap_stamp(
                        oc.world,
                        "Invert",
                        "1",
                        "x",
                        "0",
                        "0",
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
            });

            ui.horizontal(|ui| {
                let templates = vor_sim::heightmap::HeightmapTemplate::ALL;
                let idx = oc.state.hm_template_idx.min(templates.len() - 1);
                egui::ComboBox::from_id_salt("hm_template_combo")
                    .selected_text(templates[idx].name())
                    .show_ui(ui, |ui| {
                        for (i, t) in templates.iter().enumerate() {
                            ui.selectable_value(&mut oc.state.hm_template_idx, i, t.name());
                        }
                    });
                if ui.button("Apply Template").clicked() {
                    oc.state.hm_salt = oc.state.hm_salt.wrapping_add(1);
                    let tpl = templates[oc.state.hm_template_idx.min(templates.len() - 1)];
                    crate::worldgen::apply_heightmap_template(
                        oc.world,
                        tpl,
                        oc.state.hm_salt,
                        regen,
                    );
                    *oc.dirty = true;
                }
            });

            ui.separator();
            ui.heading("Global Transforms");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Raise All (+5)").clicked()
                    && vor_edit::shift_heightmap_global(oc.world, 5) > 0
                {
                    *oc.dirty = true;
                }
                if ui.button("Lower All (-5)").clicked()
                    && vor_edit::shift_heightmap_global(oc.world, -5) > 0
                {
                    *oc.dirty = true;
                }
                if ui.button("Smooth All").clicked()
                    && vor_edit::smooth_heightmap_global(oc.world, 0.5) > 0
                {
                    *oc.dirty = true;
                }
            });

            if ui
                .button("Apply & Rebuild Coastlines (reGraph)")
                .on_hover_text(
                    "Syncs painted heights to the grid, runs reGraph to redraw coastlines/islands, and updates rivers & biomes",
                )
                .clicked()
            {
                vor_edit::sync_pack_to_grid_heights(oc.world);
                crate::worldgen::rebuild_from_grid_heights(oc.world, oc.state.hm_regenerate_all);
                *oc.dirty = true;
            }

            ui.separator();
            ui.heading("Elevation Distribution");
            let mut buckets = [0u32; 5]; // Ocean, Low, Mid, Hills, Mountains
            for &h in &oc.world.pack.cells.height {
                let idx = if h < 20 {
                    0
                } else if h < 35 {
                    1
                } else if h < 55 {
                    2
                } else if h < 75 {
                    3
                } else {
                    4
                };
                buckets[idx] += 1;
            }
            let total = oc.world.pack.cells.height.len().max(1) as f32;
            let labels = [
                ("Ocean (<20)", egui::Color32::from_rgb(70, 110, 171)),
                ("Lowlands (20–34)", egui::Color32::from_rgb(102, 194, 165)),
                ("Plains (35–54)", egui::Color32::from_rgb(171, 221, 164)),
                ("Hills (55–74)", egui::Color32::from_rgb(253, 174, 97)),
                ("Mountains (75+)", egui::Color32::from_rgb(213, 62, 79)),
            ];
            for (i, (label, color)) in labels.iter().enumerate() {
                let frac = buckets[i] as f32 / total;
                ui.horizontal(|ui| {
                    ui.label(format!("{label:<18} {:>4.1}%", frac * 100.0));
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(150.0, 12.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 2.0, egui::Color32::from_gray(40));
                    let fill = egui::Rect::from_min_size(
                        rect.min,
                        egui::vec2(rect.width() * frac, rect.height()),
                    );
                    ui.painter().rect_filled(fill, 2.0, *color);
                });
            }
        });
    oc.state.show_heightmap_editor = open;
}

fn show_markers_window(
    ctx: &egui::Context,
    oc: &mut OverviewsContext<'_>,
    picked_cell: Option<usize>,
) {
    let mut open = oc.state.show_markers;
    egui::Window::new("Markers Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([640.0, 400.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Icon:");
                ui.add(
                    egui::TextEdit::singleline(&mut oc.state.new_marker_icon).desired_width(36.0),
                );
                ui.label("Kind:");
                ui.add(
                    egui::TextEdit::singleline(&mut oc.state.new_marker_kind).desired_width(100.0),
                );
                ui.label("Legend:");
                ui.text_edit_singleline(&mut oc.state.new_marker_legend);
                if let Some(cid) = picked_cell {
                    if ui.button(format!("+ Add @ #{cid}")).clicked() {
                        if let Some(&pos) = oc.world.pack.points.get(cid) {
                            let next_id =
                                oc.world.markers.iter().map(|m| m.id).max().unwrap_or(0) + 1;
                            let icon = if oc.state.new_marker_icon.trim().is_empty() {
                                "📍".to_string()
                            } else {
                                oc.state.new_marker_icon.trim().to_string()
                            };
                            let kind = if oc.state.new_marker_kind.trim().is_empty() {
                                "custom".to_string()
                            } else {
                                oc.state.new_marker_kind.trim().to_string()
                            };
                            let legend = if oc.state.new_marker_legend.trim().is_empty() {
                                None
                            } else {
                                Some(oc.state.new_marker_legend.trim().to_string())
                            };
                            oc.world.markers.push(Marker {
                                id: next_id,
                                icon,
                                kind,
                                position: pos,
                                cell: cid as u32,
                                legend,
                                ..Marker::default()
                            });
                            oc.state.new_marker_legend.clear();
                            *oc.dirty = true;
                        }
                    }
                } else {
                    ui.label("(right-click cell to place)");
                }
            });
            ui.separator();

            let mut to_remove: Option<u32> = None;
            let markers: Vec<(u32, String, String, u32, String, [f32; 2])> = oc
                .world
                .markers
                .iter()
                .filter(|m| !m.removed && (!m.icon.is_empty() || !m.kind.is_empty()))
                .map(|m| {
                    (
                        m.id,
                        m.icon.clone(),
                        m.kind.clone(),
                        m.cell,
                        m.legend.clone().unwrap_or_default(),
                        m.position,
                    )
                })
                .collect();

            egui::ScrollArea::both().max_height(300.0).show(ui, |ui| {
                egui::Grid::new("markers_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Icon");
                        ui.strong("Kind");
                        ui.strong("Cell");
                        ui.strong("Legend");
                        ui.strong("Actions");
                        ui.end_row();

                        for (id, icon, kind, cell, legend, pos) in &markers {
                            ui.label(icon);
                            ui.label(kind);
                            ui.label(format!("#{cell}"));
                            let short: String = legend.chars().take(48).collect();
                            ui.label(short).on_hover_text(legend);
                            ui.horizontal(|ui| {
                                if ui.small_button("⌖").clicked() {
                                    focus_point(oc.camera, *pos);
                                }
                                if ui.small_button("✕").clicked() {
                                    to_remove = Some(*id);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

            if let Some(id) = to_remove {
                if let Some(m) = oc.world.markers.iter_mut().find(|m| m.id == id) {
                    m.removed = true;
                    *oc.dirty = true;
                }
            }

            ui.separator();
            ui.label(format!("Markers: {}", markers.len()));
        });
    oc.state.show_markers = open;
}

fn show_notes_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_notes;
    egui::Window::new("Notes Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([560.0, 360.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("+ Add Note").clicked() {
                    let next_id = oc.world.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                    oc.world.notes.push(Note {
                        id: next_id,
                        content: format!("Note #{next_id}"),
                        linked_id: None,
                    });
                    oc.state.selected_note_id = Some(next_id);
                }
                if let Some(sel_id) = oc.state.selected_note_id {
                    if ui.button("Delete Note").clicked() {
                        oc.world.notes.retain(|n| n.id != sel_id);
                        oc.state.selected_note_id = oc.world.notes.first().map(|n| n.id);
                    }
                }
            });
            ui.separator();

            if oc.world.notes.is_empty() {
                ui.label("No notes yet. Click '+ Add Note' to create one.");
                return;
            }

            if oc.state.selected_note_id.is_none() {
                oc.state.selected_note_id = oc.world.notes.first().map(|n| n.id);
            }

            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .id_salt("notes_list_scroll")
                    .max_height(280.0)
                    .show(&mut cols[0], |ui| {
                        for n in &oc.world.notes {
                            let preview: String = n
                                .content
                                .lines()
                                .next()
                                .unwrap_or("(empty)")
                                .chars()
                                .take(28)
                                .collect();
                            let sel = oc.state.selected_note_id == Some(n.id);
                            if ui
                                .selectable_label(sel, format!("#{} {preview}", n.id))
                                .clicked()
                            {
                                oc.state.selected_note_id = Some(n.id);
                            }
                        }
                    });

                if let Some(sel_id) = oc.state.selected_note_id {
                    if let Some(note) = oc.world.notes.iter_mut().find(|n| n.id == sel_id) {
                        cols[1].label(format!("Note #{}", note.id));
                        egui::ScrollArea::vertical()
                            .id_salt("note_content_scroll")
                            .max_height(250.0)
                            .show(&mut cols[1], |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut note.content)
                                        .desired_rows(12)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    }
                }
            });
        });
    oc.state.show_notes = open;
}

fn show_zones_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_zones;
    egui::Window::new("Zones Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([620.0, 360.0])
        .show(ctx, |ui| {
            if ui.button("+ Add Zone").clicked() {
                let next_id = oc.world.zones.iter().map(|z| z.id).max().unwrap_or(0) + 1;
                oc.world.zones.push(vor_core::entities::zone::Zone {
                    id: next_id,
                    name: format!("Zone #{next_id}"),
                    color: "#66cc99".into(),
                    cells: Vec::new(),
                    style: None,
                    description: None,
                    hidden: false,
                    kind: "custom".into(),
                });
                *oc.dirty = true;
            }
            ui.separator();
            if oc.world.zones.is_empty() {
                ui.label("No zones defined yet. Click '+ Add Zone', then use Tools → Zone brush.");
                return;
            }
            let mut toggle_hide: Option<(u32, bool)> = None;
            let mut to_remove: Option<u32> = None;

            struct ZRow {
                id: u32,
                hidden: bool,
                color: String,
                name: String,
                kind: String,
                cells: usize,
                pos: [f32; 2],
            }
            let rows: Vec<ZRow> = oc
                .world
                .zones
                .iter()
                .map(|z| {
                    let pos = z
                        .cells
                        .first()
                        .and_then(|&c| oc.world.pack.points.get(c as usize).copied())
                        .unwrap_or([0.0, 0.0]);
                    ZRow {
                        id: z.id,
                        hidden: z.hidden,
                        color: z.color.clone(),
                        name: z.name.clone(),
                        kind: z.kind.clone(),
                        cells: z.cells.len(),
                        pos,
                    }
                })
                .collect();

            egui::ScrollArea::both().max_height(290.0).show(ui, |ui| {
                egui::Grid::new("zones_editor_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Vis");
                        ui.label("");
                        ui.strong("Zone");
                        ui.strong("Kind");
                        ui.strong("Cells");
                        ui.strong("Actions");
                        ui.end_row();

                        for r in &rows {
                            let mut vis = !r.hidden;
                            if ui.checkbox(&mut vis, "").changed() {
                                toggle_hide = Some((r.id, !vis));
                            }
                            color_swatch(ui, &r.color);
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                            }
                            ui.label(&r.kind);
                            ui.label(r.cells.to_string());
                            ui.horizontal(|ui| {
                                if ui.small_button("⌖").clicked() {
                                    focus_point(oc.camera, r.pos);
                                }
                                if ui.small_button("✕").clicked() {
                                    to_remove = Some(r.id);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

            if let Some((id, hidden)) = toggle_hide {
                if let Some(z) = oc.world.zones.iter_mut().find(|z| z.id == id) {
                    z.hidden = hidden;
                    *oc.dirty = true;
                }
            }
            if let Some(id) = to_remove {
                oc.world.zones.retain(|z| z.id != id);
                *oc.dirty = true;
            }
        });
    oc.state.show_zones = open;
}

fn show_namesbase_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_namesbases;
    egui::Window::new("Namesbases Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([560.0, 400.0])
        .show(ctx, |ui| {
            let nb_count = oc.world.namebases.len();
            if nb_count == 0 {
                ui.label("No namebases loaded.");
                return;
            }
            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .id_salt("nb_list_scroll")
                    .max_height(330.0)
                    .show(&mut cols[0], |ui| {
                        for nb in &oc.world.namebases {
                            let sel = oc.state.selected_namebase_id == nb.id;
                            if ui
                                .selectable_label(sel, format!("#{} {}", nb.id, nb.name))
                                .clicked()
                            {
                                oc.state.selected_namebase_id = nb.id;
                                oc.state.namebase_samples.clear();
                            }
                        }
                    });

                let sel = oc.state.selected_namebase_id;
                if let Some(nb) = oc.world.namebases.iter().find(|n| n.id == sel) {
                    cols[1].heading(&nb.name);
                    cols[1].label(format!("Length: {}–{}", nb.min_length, nb.max_length));
                    if let Some(mw) = nb.multiword_probability {
                        cols[1].label(format!("Multiword probability: {:.0}%", mw * 100.0));
                    }
                    cols[1].separator();
                    if cols[1].button("Generate 10 Sample Names").clicked() {
                        let mut gen = vor_sim::namegen::NameGenerator::new();
                        oc.state.namebase_sample_seed =
                            oc.state.namebase_sample_seed.wrapping_add(1);
                        let mut rng = vor_sim::rng::Alea::new(&format!(
                            "nb-{}-{}-{}",
                            oc.world.header.seed, sel, oc.state.namebase_sample_seed
                        ));
                        oc.state.namebase_samples = (0..10)
                            .map(|_| gen.get_base(sel as usize, None, None, None, &mut rng))
                            .collect();
                    }
                    if !oc.state.namebase_samples.is_empty() {
                        cols[1].separator();
                        for s in &oc.state.namebase_samples {
                            cols[1].label(format!("• {s}"));
                        }
                    }
                }
            });
        });
    oc.state.show_namesbases = open;
}

fn show_charts_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_charts;
    egui::Window::new("Charts Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([560.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut oc.state.charts_tab, 0, "States (Pop)");
                ui.selectable_value(&mut oc.state.charts_tab, 1, "States (Area)");
                ui.selectable_value(&mut oc.state.charts_tab, 2, "Cultures (Pop)");
                ui.selectable_value(&mut oc.state.charts_tab, 3, "Biomes (Area)");
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let dist2 = oc.world.settings.distance_scale * oc.world.settings.distance_scale;

            let mut entries: Vec<(String, f32, egui::Color32, String)> = match oc.state.charts_tab {
                0 => oc
                    .world
                    .states
                    .iter()
                    .filter(|s| s.id > 0 && !s.removed)
                    .map(|s| {
                        let v = (s.rural_pop + s.urban_pop) * pop_rate;
                        (s.name.clone(), v, parse_hex_color32(&s.color), fmt_pop(v))
                    })
                    .collect(),
                1 => oc
                    .world
                    .states
                    .iter()
                    .filter(|s| s.id > 0 && !s.removed)
                    .map(|s| {
                        let v = s.area_px as f32 * dist2;
                        (
                            s.name.clone(),
                            v,
                            parse_hex_color32(&s.color),
                            format!("{v:.0} km²"),
                        )
                    })
                    .collect(),
                2 => oc
                    .world
                    .cultures
                    .iter()
                    .filter(|c| c.id > 0 && !c.removed)
                    .map(|c| {
                        let v = (c.rural_pop + c.urban_pop) * pop_rate;
                        (c.name.clone(), v, parse_hex_color32(&c.color), fmt_pop(v))
                    })
                    .collect(),
                _ => {
                    let mut area_by_b: HashMap<u8, u32> = HashMap::new();
                    for (i, &bid) in oc.world.pack.cells.biome.iter().enumerate() {
                        if bid == 0 {
                            continue;
                        }
                        let a = oc.world.pack.cells.area_px.get(i).copied().unwrap_or(0) as u32;
                        *area_by_b.entry(bid).or_insert(0) += a;
                    }
                    oc.world
                        .biomes
                        .iter()
                        .filter(|b| b.id > 0)
                        .map(|b| {
                            let v = area_by_b.get(&b.id).copied().unwrap_or(0) as f32 * dist2;
                            (
                                b.name.clone(),
                                v,
                                parse_hex_color32(&b.color),
                                format!("{v:.0} km²"),
                            )
                        })
                        .collect()
                }
            };

            entries.sort_by(|a, b| b.1.total_cmp(&a.1));
            let max_v = entries.first().map(|e| e.1).unwrap_or(1.0).max(1.0);

            egui::ScrollArea::vertical()
                .max_height(340.0)
                .show(ui, |ui| {
                    for (name, val, color, text) in entries.into_iter().take(15) {
                        let frac = (val / max_v).clamp(0.0, 1.0);
                        ui.horizontal(|ui| {
                            let short: String = name.chars().take(18).collect();
                            ui.label(format!("{short:<18}"));
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(240.0, 16.0), egui::Sense::hover());
                            ui.painter()
                                .rect_filled(rect, 2.0, egui::Color32::from_gray(35));
                            let bar = egui::Rect::from_min_size(
                                rect.min,
                                egui::vec2(rect.width() * frac, rect.height()),
                            );
                            ui.painter().rect_filled(bar, 2.0, color);
                            ui.label(text);
                        });
                    }
                });
        });
    oc.state.show_charts = open;
}

fn show_minimap_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_minimap;
    egui::Window::new("Minimap")
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let map_w = oc.world.grid.width.max(1.0);
            let map_h = oc.world.grid.height.max(1.0);
            let side = 220.0_f32;
            let (w_px, h_px) = if map_w >= map_h {
                (side, side * (map_h / map_w))
            } else {
                (side * (map_w / map_h), side)
            };

            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(w_px, h_px), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(55, 88, 138));

            // Draw subsampled pack land cells (fast, crisp overview)
            let n = oc.world.pack.points.len();
            let step = (n / 2500).max(1);
            let sx = w_px / map_w;
            let sy = h_px / map_h;

            let state_colors: HashMap<u16, egui::Color32> = oc
                .world
                .states
                .iter()
                .map(|s| (s.id, parse_hex_color32(&s.color)))
                .collect();

            for i in (0..n).step_by(step) {
                let h = oc.world.pack.cells.height.get(i).copied().unwrap_or(0);
                if h < 20 {
                    continue;
                }
                let p = oc.world.pack.points[i];
                let sid = oc.world.pack.cells.state.get(i).copied().unwrap_or(0);
                let col = if sid > 0 {
                    state_colors
                        .get(&sid)
                        .copied()
                        .unwrap_or(egui::Color32::from_rgb(180, 195, 165))
                } else {
                    egui::Color32::from_rgb(200, 205, 190)
                };
                let cx = rect.min.x + p[0] * sx;
                let cy = rect.min.y + p[1] * sy;
                painter.rect_filled(
                    egui::Rect::from_center_size(egui::pos2(cx, cy), egui::vec2(2.6, 2.6)),
                    0.0,
                    col,
                );
            }

            // Draw live camera viewport box
            let ex = oc.camera.extent_x() * 0.5;
            let ey = oc.camera.extent_y * 0.5;
            let vx0 = rect.min.x + (oc.camera.center[0] - ex) * sx;
            let vy0 = rect.min.y + (oc.camera.center[1] - ey) * sy;
            let vx1 = rect.min.x + (oc.camera.center[0] + ex) * sx;
            let vy1 = rect.min.y + (oc.camera.center[1] + ey) * sy;
            let view_rect = egui::Rect::from_two_pos(egui::pos2(vx0, vy0), egui::pos2(vx1, vy1))
                .intersect(rect);
            painter.rect_stroke(
                view_rect,
                0.0,
                egui::Stroke::new(1.5_f32, egui::Color32::YELLOW),
            );

            // Click or drag to pan main camera
            if resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let wx = ((pos.x - rect.min.x) / sx).clamp(0.0, map_w);
                    let wy = ((pos.y - rect.min.y) / sy).clamp(0.0, map_h);
                    oc.camera.center = [wx, wy];
                }
            }
        });
    oc.state.show_minimap = open;
}

/// FMG Elevation Profile — samples heights along the active Ruler polyline
/// (or a default horizontal transect) and draws a cross-section chart.
fn show_elevation_profile_window(
    ctx: &egui::Context,
    oc: &mut OverviewsContext<'_>,
    tool_state: &mut ToolState,
) {
    let mut open = oc.state.show_elevation_profile;
    egui::Window::new("Elevation Profile")
        .open(&mut open)
        .resizable(true)
        .default_size([520.0, 300.0])
        .show(ctx, |ui| {
            let map_w = oc.world.grid.width.max(1.0);
            let map_h = oc.world.grid.height.max(1.0);

            ui.horizontal(|ui| {
                if ui.button("Draw Profile Line (Ruler)").clicked() {
                    tool_state.brush_mode = BrushMode::Ruler;
                    tool_state.draft_points.clear();
                }
                if ui.button("Sample Equator").clicked() {
                    tool_state.brush_mode = BrushMode::Ruler;
                    tool_state.draft_points = vec![[0.0, map_h * 0.5], [map_w, map_h * 0.5]];
                }
                if ui.button("Sample Meridian").clicked() {
                    tool_state.brush_mode = BrushMode::Ruler;
                    tool_state.draft_points = vec![[map_w * 0.5, 0.0], [map_w * 0.5, map_h]];
                }
            });

            let pts: Vec<[f32; 2]> = if tool_state.draft_points.len() >= 2 {
                tool_state.draft_points.clone()
            } else {
                vec![[0.0, map_h * 0.5], [map_w, map_h * 0.5]]
            };

            // Compute cumulative segment lengths
            let mut seg_lens = Vec::with_capacity(pts.len());
            let mut total_px = 0.0_f32;
            seg_lens.push(0.0);
            for win in pts.windows(2) {
                let dx = win[1][0] - win[0][0];
                let dy = win[1][1] - win[0][1];
                total_px += (dx * dx + dy * dy).sqrt();
                seg_lens.push(total_px);
            }

            let samples = 120usize;
            let mut sampled_h = Vec::with_capacity(samples);
            let mut sampled_m = Vec::with_capacity(samples);
            let mut sampled_biome = Vec::with_capacity(samples);

            let cells_x = oc.world.grid.cells_x.max(1) as usize;
            let cells_y = oc.world.grid.cells_y.max(1) as usize;

            for s in 0..samples {
                let d = if samples > 1 {
                    total_px * s as f32 / (samples - 1) as f32
                } else {
                    0.0
                };
                // Interpolate position along polyline
                let mut pos = pts[0];
                for i in 0..pts.len().saturating_sub(1) {
                    if d >= seg_lens[i] && d <= seg_lens[i + 1] {
                        let span = (seg_lens[i + 1] - seg_lens[i]).max(1e-5);
                        let t = ((d - seg_lens[i]) / span).clamp(0.0, 1.0);
                        pos = [
                            pts[i][0] + (pts[i + 1][0] - pts[i][0]) * t,
                            pts[i][1] + (pts[i + 1][1] - pts[i][1]) * t,
                        ];
                        break;
                    }
                }
                let gx = ((pos[0] / map_w) * cells_x as f32)
                    .floor()
                    .clamp(0.0, (cells_x - 1) as f32) as usize;
                let gy = ((pos[1] / map_h) * cells_y as f32)
                    .floor()
                    .clamp(0.0, (cells_y - 1) as f32) as usize;
                let gid = gy * cells_x + gx;
                let h = oc.world.grid.cells.height.get(gid).copied().unwrap_or(0);
                let elev = oc.world.settings.height_m(h);
                // Find nearest pack biome if available via grid_id
                let bname = oc
                    .world
                    .pack
                    .cells
                    .grid_id
                    .iter()
                    .position(|&g| g as usize == gid)
                    .and_then(|pi| oc.world.pack.cells.biome.get(pi).copied())
                    .and_then(|bid| oc.world.biomes.iter().find(|b| b.id == bid))
                    .map(|b| b.name.as_str())
                    .unwrap_or(if h < 20 { "Ocean" } else { "Land" });
                sampled_h.push(h);
                sampled_m.push(elev);
                sampled_biome.push(bname.to_string());
            }

            let dist_scale = if oc.world.settings.distance_scale > 0.0 {
                oc.world.settings.distance_scale
            } else {
                3.0
            };
            let total_km = total_px * dist_scale;
            let min_m = sampled_m.iter().copied().fold(f32::INFINITY, f32::min);
            let max_m = sampled_m.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let unit = if oc.world.settings.height_unit.is_empty() {
                "m"
            } else {
                &oc.world.settings.height_unit
            };
            ui.small(format!(
                "Distance: {:.0} km · Min: {:.0} {unit} · Max: {:.0} {unit}",
                total_km, min_m, max_m
            ));

            let avail = ui.available_size();
            let chart_h = avail.y.max(160.0);
            let (resp, painter) = ui.allocate_painter(
                egui::vec2(avail.x.max(240.0), chart_h),
                egui::Sense::hover(),
            );
            let rect = resp.rect;
            painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(24, 30, 38));

            let y_for_h =
                |h: f32| -> f32 { rect.max.y - (h.clamp(0.0, 100.0) / 100.0) * rect.height() };
            let sea_y = y_for_h(20.0);

            // Ocean fill below sea level
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(rect.min.x, sea_y), rect.max),
                0.0,
                egui::Color32::from_rgba_unmultiplied(45, 95, 160, 90),
            );

            // Draw vertical columns for profile silhouette
            let col_w = (rect.width() / samples as f32).max(1.0);
            for (i, &h) in sampled_h.iter().enumerate() {
                let x = rect.min.x + i as f32 * col_w;
                let y = y_for_h(h as f32);
                let col = if h < 20 {
                    egui::Color32::from_rgb(58, 108, 168)
                } else if h < 50 {
                    egui::Color32::from_rgb(86, 152, 86)
                } else if h < 75 {
                    egui::Color32::from_rgb(168, 138, 88)
                } else {
                    egui::Color32::from_rgb(220, 224, 230)
                };
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x, y),
                        egui::pos2(x + col_w + 0.5, rect.max.y),
                    ),
                    0.0,
                    col,
                );
            }

            // Sea-level reference line
            painter.line_segment(
                [egui::pos2(rect.min.x, sea_y), egui::pos2(rect.max.x, sea_y)],
                egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(130, 190, 255)),
            );

            // Hover inspection crosshair
            if let Some(hover) = resp.hover_pos() {
                let t = ((hover.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
                let idx = ((t * (samples - 1) as f32).round() as usize).min(samples - 1);
                painter.line_segment(
                    [
                        egui::pos2(hover.x, rect.min.y),
                        egui::pos2(hover.x, rect.max.y),
                    ],
                    egui::Stroke::new(1.0_f32, egui::Color32::YELLOW),
                );
                let km = t * total_km;
                let h = sampled_h[idx];
                let m = sampled_m[idx];
                let b = &sampled_biome[idx];
                resp.on_hover_text(format!("{km:.0} km · h={h} ({m:.0} {unit}) · {b}"));
            }
        });
    oc.state.show_elevation_profile = open;
}

/// FMG Temperature Graph — plots min / mean / max temperature (°C) across
/// latitude bands from North to South.
fn show_temperature_graph_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_temperature_graph;
    egui::Window::new("Temperature Graph")
        .open(&mut open)
        .resizable(true)
        .default_size([480.0, 290.0])
        .show(ctx, |ui| {
            let temps = &oc.world.grid.cells.temperature;
            let pts = &oc.world.grid.points;
            let n = temps.len().min(pts.len());
            if n == 0 {
                ui.label("No grid temperature data.");
                return;
            }

            let map_h = oc.world.grid.height.max(1.0);
            let bins = 40usize;
            let mut sum = vec![0.0_f32; bins];
            let mut cnt = vec![0u32; bins];
            let mut lo = vec![f32::INFINITY; bins];
            let mut hi = vec![f32::NEG_INFINITY; bins];
            let mut g_min = f32::INFINITY;
            let mut g_max = f32::NEG_INFINITY;
            let mut g_sum = 0.0_f64;

            for i in 0..n {
                let t = temps[i] as f32;
                let bin = ((pts[i][1] / map_h) * bins as f32)
                    .floor()
                    .clamp(0.0, (bins - 1) as f32) as usize;
                sum[bin] += t;
                cnt[bin] += 1;
                lo[bin] = lo[bin].min(t);
                hi[bin] = hi[bin].max(t);
                g_min = g_min.min(t);
                g_max = g_max.max(t);
                g_sum += t as f64;
            }
            let g_avg = g_sum / n as f64;

            ui.small(format!(
                "Latitudes: {:.0}°N → {:.0}°S · Min: {:.0}°C · Mean: {:.1}°C · Max: {:.0}°C",
                oc.world.coordinates.lat_n, oc.world.coordinates.lat_s, g_min, g_avg, g_max
            ));

            let avail = ui.available_size();
            let (resp, painter) = ui.allocate_painter(
                egui::vec2(avail.x.max(240.0), avail.y.max(170.0)),
                egui::Sense::hover(),
            );
            let rect = resp.rect;
            painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(22, 26, 34));

            let t_min = (g_min - 5.0).min(-30.0);
            let t_max = (g_max + 5.0).max(35.0);
            let y_for_t = |t: f32| -> f32 {
                let f = ((t - t_min) / (t_max - t_min).max(1.0)).clamp(0.0, 1.0);
                rect.max.y - f * rect.height()
            };

            // 0°C freezing line
            let zero_y = y_for_t(0.0);
            painter.line_segment(
                [
                    egui::pos2(rect.min.x, zero_y),
                    egui::pos2(rect.max.x, zero_y),
                ],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(120, 180, 240)),
            );

            // Min-Max vertical band + Mean curve
            let mut mean_pts = Vec::with_capacity(bins);
            for b in 0..bins {
                if cnt[b] == 0 {
                    continue;
                }
                let x = rect.min.x + (b as f32 + 0.5) / bins as f32 * rect.width();
                let y_lo = y_for_t(lo[b]);
                let y_hi = y_for_t(hi[b]);
                let mean = sum[b] / cnt[b] as f32;
                let y_mean = y_for_t(mean);
                painter.line_segment(
                    [egui::pos2(x, y_hi), egui::pos2(x, y_lo)],
                    egui::Stroke::new(
                        (rect.width() / bins as f32).max(2.0),
                        egui::Color32::from_rgba_unmultiplied(235, 130, 60, 70),
                    ),
                );
                mean_pts.push(egui::pos2(x, y_mean));
            }
            if mean_pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    mean_pts,
                    egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(255, 175, 70)),
                ));
            }

            if let Some(hover) = resp.hover_pos() {
                let f = ((hover.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
                let b = ((f * (bins - 1) as f32).round() as usize).min(bins - 1);
                if cnt[b] > 0 {
                    let lat = oc.world.coordinates.lat_n
                        - f * (oc.world.coordinates.lat_n - oc.world.coordinates.lat_s);
                    let mean = sum[b] / cnt[b] as f32;
                    resp.on_hover_text(format!(
                        "Lat {lat:.1}° · Mean {mean:.1}°C (Min {:.0}°C / Max {:.0}°C)",
                        lo[b], hi[b]
                    ));
                }
            }
        });
    oc.state.show_temperature_graph = open;
}

/// FMG World Configurator — edit latitude span, equator/pole temperatures,
/// precipitation multiplier, and the 6 prevailing wind bands, then recompute
/// climate and biomes live.
fn show_world_config_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_world_config;
    if oc.state.world_climate_draft.is_none() {
        oc.state.world_climate_draft = Some(crate::worldgen::climate_options_from_world(oc.world));
    }
    egui::Window::new("World Configurator")
        .open(&mut open)
        .resizable(true)
        .default_size([380.0, 400.0])
        .show(ctx, |ui| {
            let Some(draft) = oc.state.world_climate_draft.as_mut() else {
                return;
            };
            ui.heading("Map Latitude");
            ui.add(egui::Slider::new(&mut draft.lat_n, -80.0..=90.0).text("North Lat (°)"));
            ui.add(egui::Slider::new(&mut draft.lat_s, -90.0..=80.0).text("South Lat (°)"));
            if draft.lat_s >= draft.lat_n {
                draft.lat_s = (draft.lat_n - 5.0).max(-90.0);
            }
            draft.lat_t = (draft.lat_n - draft.lat_s).max(1.0);

            ui.separator();
            ui.heading("Temperature & Precipitation");
            ui.add(
                egui::Slider::new(&mut draft.temperature_equator, -10.0..=50.0)
                    .text("Equator (°C)"),
            );
            ui.add(
                egui::Slider::new(&mut draft.temperature_north_pole, -60.0..=20.0)
                    .text("North Pole (°C)"),
            );
            ui.add(
                egui::Slider::new(&mut draft.temperature_south_pole, -60.0..=20.0)
                    .text("South Pole (°C)"),
            );
            ui.add(
                egui::Slider::new(&mut draft.precipitation, 10.0..=300.0).text("Precipitation (%)"),
            );

            ui.separator();
            ui.heading("Prevailing Winds (6 latitude bands, °)");
            let band_labels = [
                "90°–60°N (Polar E)",
                "60°–30°N (Westerlies)",
                "30°–0°N (NE Trades)",
                "0°–30°S (SE Trades)",
                "30°–60°S (Westerlies)",
                "60°–90°S (Polar E)",
            ];
            for (i, label) in band_labels.iter().enumerate() {
                ui.add(egui::Slider::new(&mut draft.winds[i], 0.0..=360.0).text(*label));
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply Climate & Biomes").clicked() {
                    let cfg = draft.clone();
                    crate::worldgen::apply_world_climate(oc.world, &cfg);
                    *oc.dirty = true;
                }
                if ui.button("Reset Defaults").clicked() {
                    *draft = vor_sim::climate::ClimateOptions::default();
                }
            });
        });
    oc.state.show_world_config = open;
}

/// FMG Submap / Transform — zoom, pan, or rotate the heightmap and rebuild
/// via `reGraph` (Keep Countries or Regenerate All).
fn show_transform_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_transform;
    if oc.state.transform_scale <= 0.0 {
        oc.state.transform_scale = 1.0;
    }
    egui::Window::new("Submap / Transform")
        .open(&mut open)
        .resizable(false)
        .default_size([340.0, 240.0])
        .show(ctx, |ui| {
            ui.label("Resample heightmap (zoom into submap, shift, or rotate) and rebuild:");
            ui.add_space(6.0);
            ui.add(
                egui::Slider::new(&mut oc.state.transform_scale, 0.5..=4.0).text("Scale / Zoom"),
            );
            ui.add(egui::Slider::new(&mut oc.state.transform_dx, -50.0..=50.0).text("Shift X (%)"));
            ui.add(egui::Slider::new(&mut oc.state.transform_dy, -50.0..=50.0).text("Shift Y (%)"));
            ui.add(
                egui::Slider::new(&mut oc.state.transform_angle, -180.0..=180.0).text("Rotate (°)"),
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut oc.state.hm_regenerate_all, false, "Keep Countries");
                ui.selectable_value(&mut oc.state.hm_regenerate_all, true, "Regenerate All");
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply Transform").clicked() {
                    crate::worldgen::transform_heightmap(
                        oc.world,
                        oc.state.transform_scale,
                        oc.state.transform_dx,
                        oc.state.transform_dy,
                        oc.state.transform_angle,
                        oc.state.hm_regenerate_all,
                    );
                    *oc.dirty = true;
                }
                if ui.button("Reset").clicked() {
                    oc.state.transform_scale = 1.0;
                    oc.state.transform_dx = 0.0;
                    oc.state.transform_dy = 0.0;
                    oc.state.transform_angle = 0.0;
                }
            });
        });
    oc.state.show_transform = open;
}
