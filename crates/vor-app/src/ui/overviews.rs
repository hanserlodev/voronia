use std::collections::HashMap;

use vor_core::entities::state::GovernmentForm;
use vor_core::World;
use vor_edit::{EditBuffer, SelectedEntity};
use vor_render::Camera;

use crate::ui::TabId;

#[derive(Debug, Clone, Default)]
pub struct SortState {
    pub col: usize,
    pub asc: bool,
}

impl SortState {
    fn toggle(&mut self, col: usize) {
        if self.col == col {
            self.asc = !self.asc;
        } else {
            self.col = col;
            self.asc = col == 0; // alphabetical asc by default, numbers desc
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, col: usize, label: &str) {
        let text = if self.col == col {
            if self.asc {
                format!("{label} ▲")
            } else {
                format!("{label} ▼")
            }
        } else {
            label.to_string()
        };
        if ui.selectable_label(self.col == col, text).clicked() {
            self.toggle(col);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OverviewsState {
    pub show_states: bool,
    pub show_provinces: bool,
    pub show_cultures: bool,
    pub show_religions: bool,
    pub show_burgs: bool,
    pub show_diplomacy: bool,

    pub states_filter: String,
    pub provinces_filter: String,
    pub provinces_state_filter: u16,
    pub cultures_filter: String,
    pub religions_filter: String,
    pub burgs_filter: String,
    pub burgs_state_filter: u16,

    pub states_sort: SortState,
    pub provinces_sort: SortState,
    pub cultures_sort: SortState,
    pub religions_sort: SortState,
    pub burgs_sort: SortState,
}

pub struct OverviewsContext<'a> {
    pub world: &'a mut World,
    pub state: &'a mut OverviewsState,
    pub camera: &'a mut Camera,
    pub edit_buffer: &'a mut EditBuffer,
    pub active_tab: &'a mut TabId,
    pub dirty: &'a mut bool,
}

pub fn show_all(ctx: &egui::Context, mut oc: OverviewsContext<'_>) {
    if oc.state.show_states {
        show_states_window(ctx, &mut oc);
    }
    if oc.state.show_provinces {
        show_provinces_window(ctx, &mut oc);
    }
    if oc.state.show_cultures {
        show_cultures_window(ctx, &mut oc);
    }
    if oc.state.show_religions {
        show_religions_window(ctx, &mut oc);
    }
    if oc.state.show_burgs {
        show_burgs_window(ctx, &mut oc);
    }
    if oc.state.show_diplomacy {
        show_diplomacy_window(ctx, &mut oc);
    }
}

fn focus_point(camera: &mut Camera, pos: [f32; 2]) {
    if pos[0].is_finite() && pos[1].is_finite() && (pos[0] != 0.0 || pos[1] != 0.0) {
        camera.center = pos;
        camera.extent_y = camera.extent_y.clamp(40.0, 260.0);
    }
}

fn parse_hex_color32(hex: &str) -> egui::Color32 {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(128);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(128);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(128);
        return egui::Color32::from_rgb(r, g, b);
    }
    egui::Color32::GRAY
}

fn color_swatch(ui: &mut egui::Ui, hex: &str) {
    let color = parse_hex_color32(hex);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, color);
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0_f32, egui::Color32::DARK_GRAY),
    );
}

fn fmt_pop(pop: f32) -> String {
    if pop >= 1_000_000.0 {
        format!("{:.2}M", pop / 1_000_000.0)
    } else if pop >= 1_000.0 {
        format!("{:.1}K", pop / 1_000.0)
    } else {
        format!("{pop:.0}")
    }
}

fn show_states_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_states;
    egui::Window::new("States Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([780.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.states_filter);
                if ui.small_button("Clear").clicked() {
                    oc.state.states_filter.clear();
                }
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let dist2 = oc.world.settings.distance_scale * oc.world.settings.distance_scale;
            let filter = oc.state.states_filter.to_lowercase();

            // Precompute treasury + capital per state
            let mut treasury_by_state: HashMap<u16, f32> = HashMap::new();
            let mut capital_by_state: HashMap<u16, (u16, String, [f32; 2])> = HashMap::new();
            for b in oc.world.burgs.iter().filter(|b| b.id > 0 && !b.removed) {
                *treasury_by_state.entry(b.state).or_insert(0.0) += b.treasury;
                if b.is_capital {
                    capital_by_state.insert(b.state, (b.id, b.name.clone(), b.position));
                }
            }

            let culture_names: HashMap<u16, String> = oc
                .world
                .cultures
                .iter()
                .map(|c| (c.id, c.name.clone()))
                .collect();

            struct Row {
                id: u16,
                color: String,
                name: String,
                form: GovernmentForm,
                capital_id: Option<u16>,
                capital_name: String,
                capital_pos: [f32; 2],
                culture: String,
                burgs: u32,
                cells: u32,
                area: f32,
                pop: f32,
                treasury: f32,
                exp: f32,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .states
                .iter()
                .filter(|s| s.id > 0 && !s.removed)
                .filter(|s| filter.is_empty() || s.name.to_lowercase().contains(&filter))
                .map(|s| {
                    let cap = capital_by_state.get(&s.id);
                    let pos = if s.pole_of_inaccessibility != [0.0, 0.0] {
                        s.pole_of_inaccessibility
                    } else {
                        oc.world
                            .pack
                            .points
                            .get(s.center_cell as usize)
                            .copied()
                            .unwrap_or([0.0, 0.0])
                    };
                    Row {
                        id: s.id,
                        color: s.color.clone(),
                        name: s.name.clone(),
                        form: s.form,
                        capital_id: cap.map(|c| c.0),
                        capital_name: cap.map(|c| c.1.clone()).unwrap_or_else(|| "—".into()),
                        capital_pos: cap.map(|c| c.2).unwrap_or(pos),
                        culture: culture_names
                            .get(&s.culture)
                            .cloned()
                            .unwrap_or_else(|| "—".into()),
                        burgs: s.burg_count,
                        cells: s.cell_count,
                        area: s.area_px as f32 * dist2,
                        pop: (s.rural_pop + s.urban_pop) * pop_rate,
                        treasury: treasury_by_state.get(&s.id).copied().unwrap_or(0.0),
                        exp: s.expansionism,
                        pos,
                    }
                })
                .collect();

            let asc = oc.state.states_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.states_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => format!("{:?}", a.form).cmp(&format!("{:?}", b.form)),
                    2 => a.capital_name.cmp(&b.capital_name),
                    3 => a.culture.cmp(&b.culture),
                    4 => a.burgs.cmp(&b.burgs),
                    5 => a.cells.cmp(&b.cells),
                    6 => a.area.total_cmp(&b.area),
                    7 => a.pop.total_cmp(&b.pop),
                    8 => a.treasury.total_cmp(&b.treasury),
                    9 => a.exp.total_cmp(&b.exp),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total_states = rows.len();
            let total_burgs: u32 = rows.iter().map(|r| r.burgs).sum();
            let total_area: f32 = rows.iter().map(|r| r.area).sum();
            let total_pop: f32 = rows.iter().map(|r| r.pop).sum();

            let mut to_remove: Option<u16> = None;
            let mut to_form: Option<(u16, GovernmentForm)> = None;

            egui::ScrollArea::both().max_height(330.0).show(ui, |ui| {
                egui::Grid::new("states_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        oc.state.states_sort.header(ui, 0, "State");
                        oc.state.states_sort.header(ui, 1, "Form");
                        oc.state.states_sort.header(ui, 2, "Capital");
                        oc.state.states_sort.header(ui, 3, "Culture");
                        oc.state.states_sort.header(ui, 4, "Burgs");
                        oc.state.states_sort.header(ui, 5, "Cells");
                        oc.state.states_sort.header(ui, 6, "Area km²");
                        oc.state.states_sort.header(ui, 7, "Population");
                        oc.state.states_sort.header(ui, 8, "Treasury");
                        oc.state.states_sort.header(ui, 9, "Exp");
                        ui.label("Actions");
                        ui.end_row();

                        for r in &rows {
                            color_swatch(ui, &r.color);
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::State(r.id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            let mut form = r.form;
                            egui::ComboBox::from_id_salt(("ov_st_form", r.id))
                                .width(85.0)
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
                                            to_form = Some((r.id, form));
                                        }
                                    }
                                });
                            if let Some(cid) = r.capital_id {
                                if ui.link(&r.capital_name).clicked() {
                                    focus_point(oc.camera, r.capital_pos);
                                    oc.edit_buffer.selected_entity_id =
                                        Some(SelectedEntity::Burg(cid));
                                    oc.edit_buffer.load_entity(oc.world);
                                    *oc.active_tab = TabId::Info;
                                }
                            } else {
                                ui.label("—");
                            }
                            ui.label(&r.culture);
                            ui.label(r.burgs.to_string());
                            ui.label(r.cells.to_string());
                            ui.label(format!("{:.0}", r.area));
                            ui.label(fmt_pop(r.pop));
                            ui.label(format!("{:.0}", r.treasury));
                            ui.label(format!("{:.1}", r.exp));
                            ui.horizontal(|ui| {
                                if ui.small_button("⌖").on_hover_text("Focus").clicked() {
                                    focus_point(oc.camera, r.pos);
                                }
                                if ui.small_button("✕").on_hover_text("Remove state").clicked() {
                                    to_remove = Some(r.id);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

            if let Some((id, form)) = to_form {
                _ = vor_edit::set_state_form(oc.world, id, form);
                *oc.dirty = true;
            }
            if let Some(id) = to_remove {
                _ = vor_edit::remove_state(oc.world, id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("States: {total_states}"));
                ui.separator();
                ui.label(format!("Burgs: {total_burgs}"));
                ui.separator();
                ui.label(format!("Land Area: {total_area:.0} km²"));
                ui.separator();
                ui.label(format!("Population: {}", fmt_pop(total_pop)));
            });
        });
    oc.state.show_states = open;
}

fn show_provinces_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_provinces;
    egui::Window::new("Provinces Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([720.0, 400.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.provinces_filter);
                ui.label("State:");
                let sel_name = if oc.state.provinces_state_filter == 0 {
                    "All states".to_string()
                } else {
                    oc.world
                        .states
                        .iter()
                        .find(|s| s.id == oc.state.provinces_state_filter)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "All states".into())
                };
                egui::ComboBox::from_id_salt("prov_state_filter")
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut oc.state.provinces_state_filter, 0, "All states");
                        for s in oc.world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                            ui.selectable_value(
                                &mut oc.state.provinces_state_filter,
                                s.id,
                                &s.name,
                            );
                        }
                    });
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let dist2 = oc.world.settings.distance_scale * oc.world.settings.distance_scale;
            let filter = oc.state.provinces_filter.to_lowercase();
            let st_filter = oc.state.provinces_state_filter;

            let state_names: HashMap<u16, String> = oc
                .world
                .states
                .iter()
                .map(|s| (s.id, s.name.clone()))
                .collect();
            let burg_names: HashMap<u16, String> = oc
                .world
                .burgs
                .iter()
                .map(|b| (b.id, b.name.clone()))
                .collect();

            struct Row {
                id: u16,
                color: String,
                name: String,
                state_name: String,
                capital_name: String,
                burgs: usize,
                area: f32,
                pop: f32,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .provinces
                .iter()
                .filter(|p| p.id > 0 && !p.removed)
                .filter(|p| st_filter == 0 || p.state == st_filter)
                .filter(|p| filter.is_empty() || p.name.to_lowercase().contains(&filter))
                .map(|p| {
                    let pos = if p.pole_of_inaccessibility != [0.0, 0.0] {
                        p.pole_of_inaccessibility
                    } else {
                        oc.world
                            .pack
                            .points
                            .get(p.center_cell as usize)
                            .copied()
                            .unwrap_or([0.0, 0.0])
                    };
                    Row {
                        id: p.id,
                        color: p.color.clone(),
                        name: p.name.clone(),
                        state_name: state_names
                            .get(&p.state)
                            .cloned()
                            .unwrap_or_else(|| "—".into()),
                        capital_name: p
                            .capital
                            .and_then(|c| burg_names.get(&c).cloned())
                            .unwrap_or_else(|| "—".into()),
                        burgs: p.burgs.len(),
                        area: p.area_px as f32 * dist2,
                        pop: (p.rural_pop + p.urban_pop) * pop_rate,
                        pos,
                    }
                })
                .collect();

            let asc = oc.state.provinces_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.provinces_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.state_name.cmp(&b.state_name),
                    2 => a.capital_name.cmp(&b.capital_name),
                    3 => a.burgs.cmp(&b.burgs),
                    4 => a.area.total_cmp(&b.area),
                    5 => a.pop.total_cmp(&b.pop),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_area: f32 = rows.iter().map(|r| r.area).sum();
            let total_pop: f32 = rows.iter().map(|r| r.pop).sum();
            let mut to_remove: Option<u16> = None;

            egui::ScrollArea::both().max_height(310.0).show(ui, |ui| {
                egui::Grid::new("provinces_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        oc.state.provinces_sort.header(ui, 0, "Province");
                        oc.state.provinces_sort.header(ui, 1, "State");
                        oc.state.provinces_sort.header(ui, 2, "Capital");
                        oc.state.provinces_sort.header(ui, 3, "Burgs");
                        oc.state.provinces_sort.header(ui, 4, "Area km²");
                        oc.state.provinces_sort.header(ui, 5, "Population");
                        ui.label("Actions");
                        ui.end_row();

                        for r in &rows {
                            color_swatch(ui, &r.color);
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Province(r.id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            ui.label(&r.state_name);
                            ui.label(&r.capital_name);
                            ui.label(r.burgs.to_string());
                            ui.label(format!("{:.0}", r.area));
                            ui.label(fmt_pop(r.pop));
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

            if let Some(id) = to_remove {
                _ = vor_edit::remove_province(oc.world, id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Provinces: {total}"));
                ui.separator();
                ui.label(format!("Area: {total_area:.0} km²"));
                ui.separator();
                ui.label(format!("Population: {}", fmt_pop(total_pop)));
            });
        });
    oc.state.show_provinces = open;
}

fn show_cultures_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_cultures;
    egui::Window::new("Cultures Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([700.0, 380.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.cultures_filter);
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let dist2 = oc.world.settings.distance_scale * oc.world.settings.distance_scale;
            let filter = oc.state.cultures_filter.to_lowercase();

            struct Row {
                id: u16,
                color: String,
                name: String,
                kind: String,
                namebase: String,
                cells: u32,
                exp: f32,
                area: f32,
                pop: f32,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .cultures
                .iter()
                .filter(|c| c.id > 0 && !c.removed)
                .filter(|c| filter.is_empty() || c.name.to_lowercase().contains(&filter))
                .map(|c| {
                    let nb = oc
                        .world
                        .namebases
                        .get(c.namebase_id as usize)
                        .map(|n| n.name.clone())
                        .unwrap_or_else(|| format!("#{}", c.namebase_id));
                    let pos = oc
                        .world
                        .pack
                        .points
                        .get(c.center_cell as usize)
                        .copied()
                        .unwrap_or([0.0, 0.0]);
                    Row {
                        id: c.id,
                        color: c.color.clone(),
                        name: c.name.clone(),
                        kind: format!("{:?}", c.kind),
                        namebase: nb,
                        cells: c.cells,
                        exp: c.expansionism,
                        area: c.area_px as f32 * dist2,
                        pop: (c.rural_pop + c.urban_pop) * pop_rate,
                        pos,
                    }
                })
                .collect();

            let asc = oc.state.cultures_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.cultures_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.kind.cmp(&b.kind),
                    2 => a.namebase.cmp(&b.namebase),
                    3 => a.cells.cmp(&b.cells),
                    4 => a.exp.total_cmp(&b.exp),
                    5 => a.area.total_cmp(&b.area),
                    6 => a.pop.total_cmp(&b.pop),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_pop: f32 = rows.iter().map(|r| r.pop).sum();
            let mut to_remove: Option<u16> = None;

            egui::ScrollArea::both().max_height(290.0).show(ui, |ui| {
                egui::Grid::new("cultures_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        oc.state.cultures_sort.header(ui, 0, "Culture");
                        oc.state.cultures_sort.header(ui, 1, "Type");
                        oc.state.cultures_sort.header(ui, 2, "Namebase");
                        oc.state.cultures_sort.header(ui, 3, "Cells");
                        oc.state.cultures_sort.header(ui, 4, "Exp");
                        oc.state.cultures_sort.header(ui, 5, "Area km²");
                        oc.state.cultures_sort.header(ui, 6, "Population");
                        ui.label("Actions");
                        ui.end_row();

                        for r in &rows {
                            color_swatch(ui, &r.color);
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Culture(r.id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            ui.label(&r.kind);
                            ui.label(&r.namebase);
                            ui.label(r.cells.to_string());
                            ui.label(format!("{:.1}", r.exp));
                            ui.label(format!("{:.0}", r.area));
                            ui.label(fmt_pop(r.pop));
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

            if let Some(id) = to_remove {
                _ = vor_edit::remove_culture(oc.world, id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Cultures: {total}"));
                ui.separator();
                ui.label(format!("Population: {}", fmt_pop(total_pop)));
            });
        });
    oc.state.show_cultures = open;
}

fn show_religions_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_religions;
    egui::Window::new("Religions Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([700.0, 380.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.religions_filter);
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let dist2 = oc.world.settings.distance_scale * oc.world.settings.distance_scale;
            let filter = oc.state.religions_filter.to_lowercase();

            // Compute believers and cells from pack.cells.religion
            let mut believers_by_rel: HashMap<u16, f32> = HashMap::new();
            let mut cells_by_rel: HashMap<u16, u32> = HashMap::new();
            let mut area_by_rel: HashMap<u16, u32> = HashMap::new();
            let n = oc.world.pack.cells.religion.len();
            for i in 0..n {
                let rid = oc.world.pack.cells.religion[i];
                if rid == 0 {
                    continue;
                }
                *cells_by_rel.entry(rid).or_insert(0) += 1;
                let pop = oc
                    .world
                    .pack
                    .cells
                    .population
                    .get(i)
                    .copied()
                    .unwrap_or(0.0);
                *believers_by_rel.entry(rid).or_insert(0.0) += pop * pop_rate;
                let area = oc.world.pack.cells.area_px.get(i).copied().unwrap_or(0) as u32;
                *area_by_rel.entry(rid).or_insert(0) += area;
            }

            struct Row {
                id: u16,
                color: String,
                name: String,
                kind: String,
                expansion: String,
                cells: u32,
                area: f32,
                believers: f32,
                exp: f32,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .religions
                .iter()
                .filter(|r| r.id > 0 && !r.removed)
                .filter(|r| filter.is_empty() || r.name.to_lowercase().contains(&filter))
                .map(|r| {
                    let pos = oc
                        .world
                        .pack
                        .points
                        .get(r.center_cell as usize)
                        .copied()
                        .unwrap_or([0.0, 0.0]);
                    let cells = cells_by_rel.get(&r.id).copied().unwrap_or(r.cells);
                    let area_px = area_by_rel.get(&r.id).copied().unwrap_or(r.area_px);
                    Row {
                        id: r.id,
                        color: r.color.clone(),
                        name: r.name.clone(),
                        kind: format!("{:?}", r.kind),
                        expansion: format!("{:?}", r.expansion),
                        cells,
                        area: area_px as f32 * dist2,
                        believers: believers_by_rel.get(&r.id).copied().unwrap_or(0.0),
                        exp: r.expansionism,
                        pos,
                    }
                })
                .collect();

            let asc = oc.state.religions_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.religions_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.kind.cmp(&b.kind),
                    2 => a.expansion.cmp(&b.expansion),
                    3 => a.cells.cmp(&b.cells),
                    4 => a.area.total_cmp(&b.area),
                    5 => a.believers.total_cmp(&b.believers),
                    6 => a.exp.total_cmp(&b.exp),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_believers: f32 = rows.iter().map(|r| r.believers).sum();
            let mut to_remove: Option<u16> = None;

            egui::ScrollArea::both().max_height(290.0).show(ui, |ui| {
                egui::Grid::new("religions_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        oc.state.religions_sort.header(ui, 0, "Religion");
                        oc.state.religions_sort.header(ui, 1, "Type");
                        oc.state.religions_sort.header(ui, 2, "Expansion");
                        oc.state.religions_sort.header(ui, 3, "Cells");
                        oc.state.religions_sort.header(ui, 4, "Area km²");
                        oc.state.religions_sort.header(ui, 5, "Believers");
                        oc.state.religions_sort.header(ui, 6, "Exp");
                        ui.label("Actions");
                        ui.end_row();

                        for r in &rows {
                            color_swatch(ui, &r.color);
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                            }
                            ui.label(&r.kind);
                            ui.label(&r.expansion);
                            ui.label(r.cells.to_string());
                            ui.label(format!("{:.0}", r.area));
                            ui.label(fmt_pop(r.believers));
                            ui.label(format!("{:.1}", r.exp));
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

            if let Some(id) = to_remove {
                _ = vor_edit::remove_religion(oc.world, id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Religions: {total}"));
                ui.separator();
                ui.label(format!("Believers: {}", fmt_pop(total_believers)));
            });
        });
    oc.state.show_religions = open;
}

fn show_burgs_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_burgs;
    egui::Window::new("Burgs Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([820.0, 440.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.burgs_filter);
                ui.label("State:");
                let sel_name = if oc.state.burgs_state_filter == 0 {
                    "All states".to_string()
                } else {
                    oc.world
                        .states
                        .iter()
                        .find(|s| s.id == oc.state.burgs_state_filter)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "All states".into())
                };
                egui::ComboBox::from_id_salt("burgs_state_filter")
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut oc.state.burgs_state_filter, 0, "All states");
                        for s in oc.world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                            ui.selectable_value(&mut oc.state.burgs_state_filter, s.id, &s.name);
                        }
                    });
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let filter = oc.state.burgs_filter.to_lowercase();
            let st_filter = oc.state.burgs_state_filter;

            let state_names: HashMap<u16, String> = oc
                .world
                .states
                .iter()
                .map(|s| (s.id, s.name.clone()))
                .collect();
            let prov_names: HashMap<u16, String> = oc
                .world
                .provinces
                .iter()
                .map(|p| (p.id, p.name.clone()))
                .collect();
            let culture_names: HashMap<u16, String> = oc
                .world
                .cultures
                .iter()
                .map(|c| (c.id, c.name.clone()))
                .collect();

            struct Row {
                id: u16,
                name: String,
                is_capital: bool,
                state_name: String,
                prov_name: String,
                culture_name: String,
                group: String,
                pop: f32,
                product: f32,
                treasury: f32,
                features: String,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .burgs
                .iter()
                .filter(|b| b.id > 0 && !b.removed)
                .filter(|b| st_filter == 0 || b.state == st_filter)
                .filter(|b| filter.is_empty() || b.name.to_lowercase().contains(&filter))
                .map(|b| {
                    let pid = oc
                        .world
                        .pack
                        .cells
                        .province
                        .get(b.cell as usize)
                        .copied()
                        .unwrap_or(0);
                    let mut feats = String::new();
                    if b.port_feature.is_some() {
                        feats.push('⚓');
                    }
                    if b.has_citadel {
                        feats.push('C');
                    }
                    if b.has_plaza {
                        feats.push('P');
                    }
                    if b.has_walls {
                        feats.push('W');
                    }
                    if b.has_shanty {
                        feats.push('S');
                    }
                    if b.has_temple {
                        feats.push('T');
                    }
                    Row {
                        id: b.id,
                        name: b.name.clone(),
                        is_capital: b.is_capital,
                        state_name: state_names
                            .get(&b.state)
                            .cloned()
                            .unwrap_or_else(|| "—".into()),
                        prov_name: prov_names.get(&pid).cloned().unwrap_or_else(|| "—".into()),
                        culture_name: culture_names
                            .get(&b.culture)
                            .cloned()
                            .unwrap_or_else(|| "—".into()),
                        group: b.group.clone(),
                        pop: b.population * pop_rate,
                        product: b.product,
                        treasury: b.treasury,
                        features: feats,
                        pos: b.position,
                    }
                })
                .collect();

            let asc = oc.state.burgs_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.burgs_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.state_name.cmp(&b.state_name),
                    2 => a.prov_name.cmp(&b.prov_name),
                    3 => a.culture_name.cmp(&b.culture_name),
                    4 => a.group.cmp(&b.group),
                    5 => a.pop.total_cmp(&b.pop),
                    6 => a.product.total_cmp(&b.product),
                    7 => a.treasury.total_cmp(&b.treasury),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_pop: f32 = rows.iter().map(|r| r.pop).sum();
            let mut to_remove: Option<u16> = None;

            egui::ScrollArea::both().max_height(340.0).show(ui, |ui| {
                egui::Grid::new("burgs_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        oc.state.burgs_sort.header(ui, 0, "Burg");
                        oc.state.burgs_sort.header(ui, 1, "State");
                        oc.state.burgs_sort.header(ui, 2, "Province");
                        oc.state.burgs_sort.header(ui, 3, "Culture");
                        oc.state.burgs_sort.header(ui, 4, "Group");
                        oc.state.burgs_sort.header(ui, 5, "Pop");
                        oc.state.burgs_sort.header(ui, 6, "Product");
                        oc.state.burgs_sort.header(ui, 7, "Treasury");
                        ui.label("Feats");
                        ui.label("Actions");
                        ui.end_row();

                        for r in rows.iter().take(250) {
                            let label = if r.is_capital {
                                format!("★ {}", r.name)
                            } else {
                                r.name.clone()
                            };
                            if ui.link(&label).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Burg(r.id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            ui.label(&r.state_name);
                            ui.label(&r.prov_name);
                            ui.label(&r.culture_name);
                            ui.label(&r.group);
                            ui.label(fmt_pop(r.pop));
                            ui.label(format!("{:.1}", r.product));
                            ui.label(format!("{:.1}", r.treasury));
                            ui.label(&r.features);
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

            if let Some(id) = to_remove {
                _ = vor_edit::delete_burg(oc.world, id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Burgs: {total} (showing max 250)"));
                ui.separator();
                ui.label(format!("Urban Pop: {}", fmt_pop(total_pop)));
            });
        });
    oc.state.show_burgs = open;
}

fn diplomacy_color(rel: &str) -> egui::Color32 {
    match rel {
        "Ally" => egui::Color32::from_rgb(76, 175, 80),
        "Friendly" => egui::Color32::from_rgb(139, 195, 74),
        "Vassal" | "Suzerain" => egui::Color32::from_rgb(66, 165, 245),
        "Suspicious" => egui::Color32::from_rgb(255, 193, 7),
        "Rival" => egui::Color32::from_rgb(255, 152, 0),
        "Enemy" => egui::Color32::from_rgb(239, 83, 80),
        _ => egui::Color32::from_rgb(150, 150, 150),
    }
}

fn show_diplomacy_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_diplomacy;
    egui::Window::new("Diplomacy Matrix (Read-only)")
        .open(&mut open)
        .resizable(true)
        .default_size([700.0, 400.0])
        .show(ctx, |ui| {
            let active_states: Vec<&vor_core::State> = oc
                .world
                .states
                .iter()
                .filter(|s| s.id > 0 && !s.removed)
                .collect();
            if active_states.is_empty() {
                ui.label("No active states.");
                return;
            }
            let has_dip = active_states
                .iter()
                .any(|s| s.diplomacy.as_array().is_some_and(|a| !a.is_empty()));
            if !has_dip {
                ui.label("No diplomacy data in this world (import an Azgaar .map with diplomacy).");
                return;
            }

            egui::ScrollArea::both().max_height(340.0).show(ui, |ui| {
                egui::Grid::new("diplomacy_matrix_grid")
                    .striped(true)
                    .spacing([6.0, 3.0])
                    .show(ui, |ui| {
                        ui.label("");
                        for s in &active_states {
                            let short: String = s.name.chars().take(6).collect();
                            ui.label(short).on_hover_text(&s.name);
                        }
                        ui.end_row();

                        for row_s in &active_states {
                            ui.label(&row_s.name);
                            let arr = row_s.diplomacy.as_array();
                            for col_s in &active_states {
                                if row_s.id == col_s.id {
                                    ui.label("—");
                                } else {
                                    let rel = arr
                                        .and_then(|a| a.get(col_s.id as usize))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("x");
                                    if rel == "x" || rel == "Unknown" {
                                        ui.label("·");
                                    } else {
                                        let short: String = rel.chars().take(3).collect();
                                        ui.colored_label(diplomacy_color(rel), short)
                                            .on_hover_text(format!(
                                                "{} ↔ {}: {rel}",
                                                row_s.name, col_s.name
                                            ));
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        });
    oc.state.show_diplomacy = open;
}
