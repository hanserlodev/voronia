use crate::ui::emblems::{show_emblem_preview_strip, EmblemTextureCache, EmblemsEditorState};
use vor_core::entities::culture::CultureType;
use vor_core::entities::state::GovernmentForm;
use vor_core::World;
use vor_edit::{EditBuffer, SelectedEntity};
use vor_render::emblems::EmblemKind;

pub fn show(
    ui: &mut egui::Ui,
    picked_cell: Option<usize>,
    world: &mut World,
    edit_buffer: &mut EditBuffer,
    dirty: &mut bool,
    emblem_cache: &mut EmblemTextureCache,
    emblem_editor: &mut EmblemsEditorState,
) {
    let pop_rate = world.settings.population_rate;

    let muted = egui::Color32::from_rgb(0x92, 0xa0, 0xa5);
    if let Some(cid) = picked_cell {
        ui.strong(egui::RichText::new(format!("Cell #{cid}")).size(15.0));
        let h = world.pack.cells.height.get(cid).copied().unwrap_or(0);
        let height_m = world.settings.height_m(h);
        let bi = world.pack.cells.biome.get(cid).copied().unwrap_or(0);
        let biome_name = world
            .biomes
            .get(bi as usize)
            .map(|b| b.name.as_str())
            .unwrap_or("?");
        let sid = world.pack.cells.state.get(cid).copied().unwrap_or(0);
        let sname = if sid > 0 {
            world
                .states
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.name.as_str())
                .unwrap_or("?")
        } else {
            "Wildlands"
        };
        let ci = world.pack.cells.culture.get(cid).copied().unwrap_or(0);
        let cname = if ci > 0 {
            world
                .cultures
                .get(ci as usize)
                .map(|c| c.name.as_str())
                .unwrap_or("?")
        } else {
            "Wildlands"
        };
        let pid = world.pack.cells.province.get(cid).copied().unwrap_or(0);
        let pname = if pid > 0 {
            world
                .provinces
                .iter()
                .find(|p| p.id == pid)
                .map(|p| p.name.as_str())
                .unwrap_or("?")
        } else {
            "\u{2014}"
        };
        let bid = world.pack.cells.burg.get(cid).copied().unwrap_or(0);
        let bname = if bid > 0 {
            world
                .burgs
                .iter()
                .find(|b| b.id == bid)
                .map(|b| b.name.as_str())
                .unwrap_or("?")
        } else {
            "\u{2014}"
        };
        let rid = world.pack.cells.river.get(cid).copied().unwrap_or(0);
        let rname = if rid > 0 {
            world
                .rivers
                .iter()
                .find(|r| r.id == rid)
                .map(|r| r.name.as_str())
                .unwrap_or("?")
        } else {
            "\u{2014}"
        };
        let pop = world.pack.cells.population.get(cid).copied().unwrap_or(0.0);

        egui::Grid::new("inspect-cell-grid")
            .num_columns(2)
            .spacing([12.0, 3.0])
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Height").color(muted));
                ui.label(format!(
                    "{height_m:.0} {} (h={h})",
                    world.settings.height_unit
                ));
                ui.end_row();
                ui.label(egui::RichText::new("Biome").color(muted));
                ui.label(biome_name);
                ui.end_row();
                ui.label(egui::RichText::new("State").color(muted));
                ui.label(sname);
                ui.end_row();
                ui.label(egui::RichText::new("Culture").color(muted));
                ui.label(cname);
                ui.end_row();
                ui.label(egui::RichText::new("Province").color(muted));
                ui.label(pname);
                ui.end_row();
                ui.label(egui::RichText::new("Burg").color(muted));
                ui.label(bname);
                ui.end_row();
                ui.label(egui::RichText::new("River").color(muted));
                ui.label(rname);
                ui.end_row();
                ui.label(egui::RichText::new("Population").color(muted));
                ui.label(format!("{:.0}", pop * pop_rate));
                ui.end_row();
            });

        ui.separator();
        if edit_buffer.selected_entity_id.is_none() {
            edit_buffer.selected_entity_id = entity_from_cell(world, cid);
            edit_buffer.load_entity(world);
        }
        // Quick switcher for all entities present on this cell
        ui.horizontal_wrapped(|ui| {
            if sid > 0
                && ui
                    .selectable_label(
                        matches!(edit_buffer.selected_entity_id, Some(SelectedEntity::State(x)) if x == sid),
                        "State",
                    )
                    .clicked()
            {
                edit_buffer.selected_entity_id = Some(SelectedEntity::State(sid));
                edit_buffer.load_entity(world);
            }
            if bid > 0
                && ui
                    .selectable_label(
                        matches!(edit_buffer.selected_entity_id, Some(SelectedEntity::Burg(x)) if x == bid),
                        "Burg",
                    )
                    .clicked()
            {
                edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(bid));
                edit_buffer.load_entity(world);
            }
            if pid > 0
                && ui
                    .selectable_label(
                        matches!(edit_buffer.selected_entity_id, Some(SelectedEntity::Province(x)) if x == pid),
                        "Province",
                    )
                    .clicked()
            {
                edit_buffer.selected_entity_id = Some(SelectedEntity::Province(pid));
                edit_buffer.load_entity(world);
            }
            if ci > 0
                && ui
                    .selectable_label(
                        matches!(edit_buffer.selected_entity_id, Some(SelectedEntity::Culture(x)) if x == ci),
                        "Culture",
                    )
                    .clicked()
            {
                edit_buffer.selected_entity_id = Some(SelectedEntity::Culture(ci));
                edit_buffer.load_entity(world);
            }
            if rid > 0
                && ui
                    .selectable_label(
                        matches!(edit_buffer.selected_entity_id, Some(SelectedEntity::River(x)) if x == rid),
                        "River",
                    )
                    .clicked()
            {
                edit_buffer.selected_entity_id = Some(SelectedEntity::River(rid));
                edit_buffer.load_entity(world);
            }
        });
        show_entity_editor(ui, world, edit_buffer, dirty, emblem_cache, emblem_editor);
    } else {
        ui.label("Right-click on map to inspect");
        if edit_buffer.selected_entity_id.is_some() {
            ui.separator();
            show_entity_editor(ui, world, edit_buffer, dirty, emblem_cache, emblem_editor);
        }
    }
}

fn show_entity_editor(
    ui: &mut egui::Ui,
    world: &mut World,
    edit_buffer: &mut EditBuffer,
    dirty: &mut bool,
    emblem_cache: &mut EmblemTextureCache,
    emblem_editor: &mut EmblemsEditorState,
) {
    let pop_rate = world.settings.population_rate;
    let dist2 = world.settings.distance_scale * world.settings.distance_scale;

    let Some(ent) = edit_buffer.selected_entity_id else {
        ui.label("(no editable entity)");
        return;
    };

    match ent {
        SelectedEntity::State(id) => {
            let Some(state) = world.states.iter().find(|s| s.id == id).cloned() else {
                ui.label("(state not found)");
                return;
            };
            ui.heading(if state.full_name.is_empty() {
                format!("State #{id}: {}", state.name)
            } else {
                state.full_name.clone()
            });
            show_emblem_preview_strip(
                ui,
                EmblemKind::State,
                id,
                &state.coat_of_arms.payload,
                emblem_cache,
                emblem_editor,
            );
            let culture_name = world
                .cultures
                .iter()
                .find(|c| c.id == state.culture)
                .map(|c| c.name.as_str())
                .unwrap_or("—");
            ui.label(format!(
                "Form: {:?} · Culture: {culture_name} ({:?})",
                state.form, state.kind
            ));

            let area_km2 = state.area_px as f32 * dist2;
            let rural = state.rural_pop * pop_rate;
            let urban = state.urban_pop * pop_rate;
            let total_pop = rural + urban;
            ui.label(format!(
                "Area: {area_km2:.0} km² · Cells: {} · Burgs: {}",
                state.cell_count, state.burg_count
            ));
            ui.label(format!(
                "Population: {total_pop:.0} (Rural {rural:.0}, Urban {urban:.0})"
            ));
            ui.label(format!(
                "Expansionism: {:.2} · Sales tax: {:.0}%",
                state.expansionism,
                state.sales_tax * 100.0
            ));

            // Capital link
            if let Some(cap) = world
                .burgs
                .iter()
                .find(|b| b.state == id && b.is_capital && !b.removed)
            {
                let cap_id = cap.id;
                let cap_name = cap.name.clone();
                ui.horizontal(|ui| {
                    ui.label("Capital:");
                    if ui.link(&cap_name).clicked() {
                        edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(cap_id));
                        edit_buffer.load_entity(world);
                    }
                });
            }

            // Neighbors
            if !state.neighbors.is_empty() {
                ui.collapsing(format!("Neighbors ({})", state.neighbors.len()), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for &nid in &state.neighbors {
                            if let Some(ns) =
                                world.states.iter().find(|s| s.id == nid && !s.removed)
                            {
                                if ui.small_button(&ns.name).clicked() {
                                    edit_buffer.selected_entity_id =
                                        Some(SelectedEntity::State(nid));
                                    edit_buffer.load_entity(world);
                                    return;
                                }
                            }
                        }
                    });
                });
            }

            // Provinces
            let provs: Vec<(u16, String)> = world
                .provinces
                .iter()
                .filter(|p| p.state == id && !p.removed && p.id > 0)
                .map(|p| (p.id, p.name.clone()))
                .collect();
            if !provs.is_empty() {
                ui.collapsing(format!("Provinces ({})", provs.len()), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (pid, pname) in provs {
                            if ui.small_button(&pname).clicked() {
                                edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Province(pid));
                                edit_buffer.load_entity(world);
                                return;
                            }
                        }
                    });
                });
            }

            // Burgs
            let state_burgs: Vec<(u16, String, bool)> = world
                .burgs
                .iter()
                .filter(|b| b.state == id && !b.removed && b.id > 0)
                .map(|b| (b.id, b.name.clone(), b.is_capital))
                .collect();
            if !state_burgs.is_empty() {
                ui.collapsing(format!("Burgs ({})", state_burgs.len()), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (bid, bname, is_cap) in state_burgs.into_iter().take(40) {
                            let label = if is_cap {
                                format!("★ {bname}")
                            } else {
                                bname
                            };
                            if ui.small_button(&label).clicked() {
                                edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(bid));
                                edit_buffer.load_entity(world);
                                return;
                            }
                        }
                    });
                });
            }

            ui.separator();
            rename_field(ui, "Name:", &mut edit_buffer.rename_buffer);
            if edit_buffer.rename_buffer.is_empty() {
                edit_buffer.load_entity(world);
            }
            if ui.button("Apply name").clicked() {
                _ = vor_edit::rename_state(world, id, &edit_buffer.rename_buffer);
                *dirty = true;
            }
            let mut form = state.form;
            ui.horizontal(|ui| {
                ui.label("Form:");
                egui::ComboBox::from_id_salt("state_form_combo")
                    .selected_text(format!("{form:?}"))
                    .show_ui(ui, |ui| {
                        for f in [
                            GovernmentForm::Monarchy,
                            GovernmentForm::Republic,
                            GovernmentForm::Theocracy,
                            GovernmentForm::Union,
                            GovernmentForm::Anarchy,
                        ] {
                            if ui
                                .selectable_value(&mut form, f, format!("{f:?}"))
                                .changed()
                            {
                                _ = vor_edit::set_state_form(world, id, form);
                                *dirty = true;
                            }
                        }
                    });
            });
            color_field(ui, "Color:", &mut edit_buffer.color_buffer);
            if ui.button("Apply color").clicked() {
                _ = vor_edit::set_state_color(world, id, &edit_buffer.color_buffer);
                *dirty = true;
                edit_buffer.load_entity(world);
            }
        }
        SelectedEntity::Burg(id) => {
            let Some(burg) = world.burgs.iter().find(|b| b.id == id).cloned() else {
                ui.label("(burg not found)");
                return;
            };
            ui.heading(format!(
                "{}{}",
                if burg.is_capital { "★ " } else { "" },
                burg.name
            ));
            show_emblem_preview_strip(
                ui,
                EmblemKind::Burg,
                id,
                &burg.coat_of_arms.payload,
                emblem_cache,
                emblem_editor,
            );
            ui.label(format!(
                "Group: {} · Pop: {:.0} · Type: {:?}",
                burg.group,
                burg.population * pop_rate,
                burg.kind
            ));
            ui.label(format!(
                "Treasury: {:.1} · Product: {:.1}{}",
                burg.treasury,
                burg.product,
                if burg.port_feature.is_some() {
                    " · Port"
                } else {
                    ""
                }
            ));
            ui.horizontal(|ui| {
                if burg.state > 0 {
                    if let Some(s) = world.states.iter().find(|s| s.id == burg.state) {
                        if ui.link(format!("State: {}", s.name)).clicked() {
                            edit_buffer.selected_entity_id = Some(SelectedEntity::State(s.id));
                            edit_buffer.load_entity(world);
                            return;
                        }
                    }
                }
                if burg.culture > 0 {
                    if let Some(c) = world.cultures.iter().find(|c| c.id == burg.culture) {
                        if ui.link(format!("Culture: {}", c.name)).clicked() {
                            edit_buffer.selected_entity_id = Some(SelectedEntity::Culture(c.id));
                            edit_buffer.load_entity(world);
                        }
                    }
                }
            });
            if !burg.production.is_empty() {
                ui.collapsing(format!("Production ({})", burg.production.len()), |ui| {
                    for p in &burg.production {
                        let gname = world
                            .goods
                            .iter()
                            .find(|g| g.id == p.good_id)
                            .map(|g| g.name.as_str())
                            .unwrap_or("?");
                        ui.label(format!("• {gname}: {:.2}", p.units));
                    }
                });
            }
            ui.separator();
            rename_field(ui, "Name:", &mut edit_buffer.rename_buffer);
            let mut pop = burg.population;
            ui.horizontal(|ui| {
                ui.label("Population (pts):");
                if ui
                    .add(
                        egui::DragValue::new(&mut pop)
                            .range(0.0..=5000.0)
                            .speed(0.1),
                    )
                    .changed()
                {
                    _ = vor_edit::set_burg_population(world, id, pop);
                    *dirty = true;
                }
            });
            let mut grp = burg.group.clone();
            ui.horizontal(|ui| {
                ui.label("Group:");
                egui::ComboBox::from_id_salt("burg_group_combo")
                    .selected_text(&grp)
                    .show_ui(ui, |ui| {
                        for g in [
                            "capital",
                            "city",
                            "town",
                            "fort",
                            "monastery",
                            "caravanserai",
                            "trading_post",
                            "village",
                            "hamlet",
                        ] {
                            if ui.selectable_value(&mut grp, g.to_string(), g).changed() {
                                _ = vor_edit::set_burg_group(world, id, &grp);
                                *dirty = true;
                            }
                        }
                    });
            });
            let mut kind = burg.kind;
            ui.horizontal(|ui| {
                ui.label("Type:");
                egui::ComboBox::from_id_salt("burg_kind_combo")
                    .selected_text(format!("{kind:?}"))
                    .show_ui(ui, |ui| {
                        for k in [
                            CultureType::Generic,
                            CultureType::Naval,
                            CultureType::Lake,
                            CultureType::Highland,
                            CultureType::River,
                            CultureType::Nomadic,
                            CultureType::Hunting,
                        ] {
                            if ui
                                .selectable_value(&mut kind, k, format!("{k:?}"))
                                .changed()
                            {
                                _ = vor_edit::set_burg_kind(world, id, kind);
                                *dirty = true;
                            }
                        }
                    });
            });
            let mut citadel = burg.has_citadel;
            let mut plaza = burg.has_plaza;
            let mut walls = burg.has_walls;
            let mut shanty = burg.has_shanty;
            let mut temple = burg.has_temple;
            ui.horizontal_wrapped(|ui| {
                let mut changed = false;
                changed |= ui.checkbox(&mut citadel, "Citadel").changed();
                changed |= ui.checkbox(&mut plaza, "Plaza").changed();
                changed |= ui.checkbox(&mut walls, "Walls").changed();
                changed |= ui.checkbox(&mut shanty, "Shanty").changed();
                changed |= ui.checkbox(&mut temple, "Temple").changed();
                if changed {
                    _ = vor_edit::set_burg_features(
                        world, id, citadel, plaza, walls, shanty, temple,
                    );
                    *dirty = true;
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Apply name").clicked() {
                    _ = vor_edit::rename_burg(world, id, &edit_buffer.rename_buffer);
                    *dirty = true;
                }
                if ui.button("Toggle capital").clicked() {
                    _ = vor_edit::toggle_burg_capital(world, id, !burg.is_capital);
                    *dirty = true;
                }
                if ui.button("Delete").clicked() {
                    _ = vor_edit::delete_burg(world, id);
                    edit_buffer.clear_selection();
                    *dirty = true;
                }
            });
        }
        SelectedEntity::Province(id) => {
            if let Some(p) = world.provinces.iter().find(|p| p.id == id).cloned() {
                ui.heading(&p.name);
                if let Some(s) = world.states.iter().find(|s| s.id == p.state) {
                    if ui.link(format!("State: {}", s.name)).clicked() {
                        edit_buffer.selected_entity_id = Some(SelectedEntity::State(s.id));
                        edit_buffer.load_entity(world);
                        return;
                    }
                }
                ui.label(format!("Province #{id}"));
            }
            rename_field(ui, "Name:", &mut edit_buffer.rename_buffer);
            if ui.button("Apply name").clicked() {
                _ = vor_edit::rename_province(world, id, &edit_buffer.rename_buffer);
                *dirty = true;
            }
            color_field(ui, "Color:", &mut edit_buffer.color_buffer);
            if ui.button("Apply color").clicked() {
                _ = vor_edit::set_province_color(world, id, &edit_buffer.color_buffer);
                *dirty = true;
                edit_buffer.load_entity(world);
            }
        }
        SelectedEntity::Culture(id) => {
            if let Some(c) = world.cultures.iter().find(|c| c.id == id) {
                ui.heading(&c.name);
                ui.label(format!(
                    "Culture #{id} · Type: {:?} · Expansionism: {:.2}",
                    c.kind, c.expansionism
                ));
            }
            rename_field(ui, "Name:", &mut edit_buffer.rename_buffer);
            if ui.button("Apply name").clicked() {
                _ = vor_edit::rename_culture(world, id, &edit_buffer.rename_buffer);
                *dirty = true;
            }
            color_field(ui, "Color:", &mut edit_buffer.color_buffer);
            if ui.button("Apply color").clicked() {
                _ = vor_edit::set_culture_color(world, id, &edit_buffer.color_buffer);
                *dirty = true;
                edit_buffer.load_entity(world);
            }
        }
        SelectedEntity::River(id) => {
            if let Some(r) = world.rivers.iter().find(|r| r.id == id) {
                ui.heading(format!("{} ({})", r.name, r.type_name));
                ui.label(format!(
                    "Discharge: {:.0} m³/s · Length: {:.0} km · Width: {:.2} km",
                    r.discharge_m3s, r.length_km, r.width_km
                ));
            } else {
                ui.label(format!("River #{id}"));
            }
            rename_field(ui, "Name:", &mut edit_buffer.rename_buffer);
            if ui.button("Apply name").clicked() {
                _ = vor_edit::rename_river(world, id, &edit_buffer.rename_buffer);
                *dirty = true;
            }
            ui.horizontal(|ui| {
                ui.label("Width factor:");
                ui.add(
                    egui::DragValue::new(&mut edit_buffer.width_factor_buffer)
                        .range(0.1..=5.0)
                        .speed(0.05),
                );
                if ui.button("Apply").clicked() {
                    _ = vor_edit::set_river_width_factor(
                        world,
                        id,
                        edit_buffer.width_factor_buffer,
                    );
                    *dirty = true;
                }
                if ui.button("Delete").clicked() {
                    _ = vor_edit::remove_river(world, id);
                    edit_buffer.clear_selection();
                    *dirty = true;
                }
            });
        }
    }
}

/// Determines the most relevant entity for a cell.
fn entity_from_cell(world: &World, cell: usize) -> Option<SelectedEntity> {
    let bid = world.pack.cells.burg.get(cell).copied().unwrap_or(0);
    if bid > 0 && world.burgs.iter().any(|b| b.id == bid && !b.removed) {
        return Some(SelectedEntity::Burg(bid));
    }
    let sid = world.pack.cells.state.get(cell).copied().unwrap_or(0);
    if sid > 0 && world.states.iter().any(|s| s.id == sid && !s.removed) {
        return Some(SelectedEntity::State(sid));
    }
    let pid = world.pack.cells.province.get(cell).copied().unwrap_or(0);
    if pid > 0 && world.provinces.iter().any(|p| p.id == pid && !p.removed) {
        return Some(SelectedEntity::Province(pid));
    }
    None
}

fn rename_field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.text_edit_singleline(value);
    });
}

fn color_field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.text_edit_singleline(value);
    });
}
