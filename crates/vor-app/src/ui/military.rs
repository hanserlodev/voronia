//! Military overlay renderer + Diplomacy Editor, Military Overview,
//! Regiments Overview & Editor, and Battle Simulator windows.

use std::collections::BTreeMap;

use vor_core::military::{
    campaigns_from_value, default_military_options, diplomacy_row_from_value, regiments_from_value,
    regiments_to_value, DiplomacyRelation, Regiment,
};
use vor_core::World;
use vor_render::{collect_regiment_draw_items, Camera};
use vor_sim::diplomacy::{regenerate_diplomacy, reset_state_diplomacy, set_relation};
use vor_sim::military::{
    apply_battle_result, compute_side_power, regenerate_military, resolve_battle, BattleResult,
    BattleType,
};

use crate::ui::overviews::OverviewsContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiplomacyTab {
    #[default]
    Relations,
    Matrix,
    Chronicle,
    Campaigns,
}

#[derive(Debug, Clone)]
pub struct MilitaryUiState {
    pub diplomacy_selected_state: u16,
    pub diplomacy_tab: DiplomacyTab,
    pub diplomacy_regen_salt: u32,
    pub military_regen_salt: u32,

    pub regiments_state_filter: u16,
    pub selected_regiment: Option<(u16, u32)>,

    pub battle_attackers: Vec<(u16, u32)>,
    pub battle_defenders: Vec<(u16, u32)>,
    pub battle_type: BattleType,
    pub battle_seed: String,
    pub battle_counter: u32,
    pub battle_result: Option<BattleResult>,
    pub battle_applied: bool,
}

impl Default for MilitaryUiState {
    fn default() -> Self {
        Self {
            diplomacy_selected_state: 1,
            diplomacy_tab: DiplomacyTab::Relations,
            diplomacy_regen_salt: 0,
            military_regen_salt: 0,
            regiments_state_filter: 0,
            selected_regiment: None,
            battle_attackers: Vec::new(),
            battle_defenders: Vec::new(),
            battle_type: BattleType::Field,
            battle_seed: "battle-1".to_string(),
            battle_counter: 1,
            battle_result: None,
            battle_applied: false,
        }
    }
}

/// Renders all visible regiment & fleet badges onto the unobstructed map viewport.
///
/// Projected through [`Camera`], clipped to `map_rect_logical`, with zoom LOD so
/// high-density worlds stay fast (≥120 FPS).
pub fn draw_military_overlay(
    ctx: &egui::Context,
    world: &World,
    camera: &Camera,
    map_rect_logical: [f32; 4],
) {
    let [vx, vy, vw, vh] = map_rect_logical;
    if vw <= 1.0 || vh <= 1.0 {
        return;
    }

    let items = collect_regiment_draw_items(world);
    if items.is_empty() {
        return;
    }

    let map_rect = egui::Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(vw, vh));
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("military_overlay"),
        ))
        .with_clip_rect(map_rect);

    let px_per_world = vh / camera.extent_y.max(1.0);
    // Zoom LOD: scale badge half-height smoothly with zoom, clamped for readability.
    let base_size = (2.6 * px_per_world).clamp(4.5, 11.0);
    let compact_lod = px_per_world < 0.75;
    let show_text = px_per_world >= 0.55;

    let border_stroke = egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgba_unmultiplied(20, 24, 28, 220),
    );
    let dash_stroke = egui::Stroke::new(
        1.2_f32,
        egui::Color32::from_rgba_unmultiplied(235, 240, 245, 185),
    );

    for item in &items {
        let screen = camera.world_to_screen([item.x, item.y], [vw, vh]);
        let sx = vx + screen[0];
        let sy = vy + screen[1];

        let w = if item.is_naval {
            base_size * 4.0
        } else {
            base_size * 6.0
        };
        let h = base_size * 2.0;

        // Viewport culling with margin for icon square.
        if sx + w * 0.5 + h < vx || sx - w * 0.5 - h > vx + vw || sy + h < vy || sy - h > vy + vh {
            continue;
        }

        // Draw dashed movement line from base (bx, by) to current (x, y) when moved.
        let moved_dist_sq = (item.x - item.bx).powi(2) + (item.y - item.by).powi(2);
        if moved_dist_sq > 1.0 {
            let base_screen = camera.world_to_screen([item.bx, item.by], [vw, vh]);
            let bx = vx + base_screen[0];
            let by = vy + base_screen[1];
            draw_dashed_line(
                &painter,
                egui::pos2(bx, by),
                egui::pos2(sx, sy),
                5.0,
                3.5,
                dash_stroke,
            );
            painter.circle_filled(
                egui::pos2(bx, by),
                2.5,
                egui::Color32::from_rgba_unmultiplied(235, 240, 245, 200),
            );
        }

        let fill = egui::Color32::from_rgba_unmultiplied(
            item.color_rgba[0],
            item.color_rgba[1],
            item.color_rgba[2],
            235,
        );
        let dark = egui::Color32::from_rgba_unmultiplied(
            item.darker_rgba[0],
            item.darker_rgba[1],
            item.darker_rgba[2],
            245,
        );

        let main_rect = egui::Rect::from_center_size(egui::pos2(sx, sy), egui::vec2(w, h));
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(main_rect.min.x - h, main_rect.min.y),
            egui::vec2(h, h),
        );

        if compact_lod {
            painter.rect_filled(main_rect, 1.5, fill);
            painter.rect_stroke(main_rect, 1.5, border_stroke);
            painter.rect_filled(icon_rect, 1.5, dark);
            painter.rect_stroke(icon_rect, 1.5, border_stroke);
        } else {
            painter.rect_filled(main_rect, 2.0, fill);
            painter.rect_stroke(main_rect, 2.0, border_stroke);
            painter.rect_filled(icon_rect, 2.0, dark);
            painter.rect_stroke(icon_rect, 2.0, border_stroke);
        }

        let text_color = contrast_text_color(item.color_rgba);
        if show_text {
            let font_size = (h * 0.68).clamp(8.0, 13.0);
            painter.text(
                main_rect.center(),
                egui::Align2::CENTER_CENTER,
                &item.total_label,
                egui::FontId::proportional(font_size),
                text_color,
            );
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                &item.icon,
                egui::FontId::proportional((h * 0.72).clamp(8.0, 14.0)),
                egui::Color32::WHITE,
            );
        }
    }
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    dash_len: f32,
    gap_len: f32,
    stroke: egui::Stroke,
) {
    let delta = to - from;
    let dist = delta.length();
    if dist < 1.0 {
        return;
    }
    let dir = delta / dist;
    let step = (dash_len + gap_len).max(2.0);
    let mut t = 0.0_f32;
    while t < dist {
        let end = (t + dash_len).min(dist);
        painter.line_segment([from + dir * t, from + dir * end], stroke);
        t += step;
    }
}

fn contrast_text_color(rgba: [u8; 4]) -> egui::Color32 {
    let luma = 0.299 * rgba[0] as f32 + 0.587 * rgba[1] as f32 + 0.114 * rgba[2] as f32;
    if luma > 145.0 {
        egui::Color32::from_rgb(18, 22, 26)
    } else {
        egui::Color32::from_rgb(245, 248, 250)
    }
}

/// Shows Military Overview, Regiments Editor, and Battle Simulator windows.
pub fn show_military_windows(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    if oc.state.show_military {
        show_military_overview_window(ctx, oc);
    }
    if oc.state.show_regiments {
        show_regiments_window(ctx, oc);
    }
    if oc.state.show_battle {
        show_battle_simulator_window(ctx, oc);
    }
}

// ---------------------------------------------------------------------------
// 1. Diplomacy Editor (Relations, Matrix, Chronicle, Campaigns)
// ---------------------------------------------------------------------------

pub fn show_diplomacy_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_diplomacy;
    egui::Window::new("Diplomacy Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([760.0, 480.0])
        .show(ctx, |ui| {
            let active_ids: Vec<(u16, String)> = oc
                .world
                .states
                .iter()
                .filter(|s| s.id > 0 && !s.removed)
                .map(|s| (s.id, s.name.clone()))
                .collect();

            if active_ids.is_empty() {
                ui.label("No active states in this world.");
                return;
            }

            if !active_ids
                .iter()
                .any(|(id, _)| *id == oc.state.military_ui.diplomacy_selected_state)
            {
                oc.state.military_ui.diplomacy_selected_state = active_ids[0].0;
            }
            let selected_id = oc.state.military_ui.diplomacy_selected_state;

            // Top action bar: State selector + tabs + Regenerate / Reset.
            ui.horizontal_wrapped(|ui| {
                let sel_name = active_ids
                    .iter()
                    .find(|(id, _)| *id == selected_id)
                    .map(|(_, n)| n.as_str())
                    .unwrap_or("State");
                ui.label("State:");
                egui::ComboBox::from_id_salt("diplomacy_state_selector")
                    .selected_text(sel_name)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in &active_ids {
                            ui.selectable_value(
                                &mut oc.state.military_ui.diplomacy_selected_state,
                                *id,
                                name,
                            );
                        }
                    });

                ui.separator();
                ui.selectable_value(
                    &mut oc.state.military_ui.diplomacy_tab,
                    DiplomacyTab::Relations,
                    "Relations",
                );
                ui.selectable_value(
                    &mut oc.state.military_ui.diplomacy_tab,
                    DiplomacyTab::Matrix,
                    "Matrix",
                );
                ui.selectable_value(
                    &mut oc.state.military_ui.diplomacy_tab,
                    DiplomacyTab::Chronicle,
                    "Chronicle",
                );
                ui.selectable_value(
                    &mut oc.state.military_ui.diplomacy_tab,
                    DiplomacyTab::Campaigns,
                    "Campaigns",
                );

                ui.separator();
                if ui.button("Regenerate").clicked() {
                    oc.state.military_ui.diplomacy_regen_salt =
                        oc.state.military_ui.diplomacy_regen_salt.wrapping_add(1);
                    let seed = format!(
                        "{}-dip-{}",
                        oc.world.header.seed, oc.state.military_ui.diplomacy_regen_salt
                    );
                    regenerate_diplomacy(oc.world, &seed);
                    *oc.dirty = true;
                }
                if ui.button("Reset to Neutral").clicked() {
                    reset_state_diplomacy(oc.world, selected_id);
                    *oc.dirty = true;
                }
            });

            ui.separator();

            match oc.state.military_ui.diplomacy_tab {
                DiplomacyTab::Relations => {
                    show_diplomacy_relations_tab(ui, oc, selected_id, &active_ids);
                }
                DiplomacyTab::Matrix => {
                    show_diplomacy_matrix_tab(ui, oc, &active_ids);
                }
                DiplomacyTab::Chronicle => {
                    show_diplomacy_chronicle_tab(ui, oc.world);
                }
                DiplomacyTab::Campaigns => {
                    show_diplomacy_campaigns_tab(ui, oc.world, selected_id);
                }
            }
        });
    oc.state.show_diplomacy = open;
}

fn show_diplomacy_relations_tab(
    ui: &mut egui::Ui,
    oc: &mut OverviewsContext<'_>,
    selected_id: u16,
    active_ids: &[(u16, String)],
) {
    let row = oc
        .world
        .states
        .get(selected_id as usize)
        .map(|s| diplomacy_row_from_value(&s.diplomacy))
        .unwrap_or_default();

    let mut pending_change: Option<(u16, DiplomacyRelation)> = None;

    egui::ScrollArea::vertical()
        .max_height(380.0)
        .show(ui, |ui| {
            egui::Grid::new("diplomacy_relations_editor")
                .striped(true)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Counterpart State");
                    ui.strong("Relation");
                    ui.strong("Reciprocal");
                    ui.end_row();

                    for &(other_id, ref other_name) in active_ids {
                        if other_id == selected_id {
                            continue;
                        }
                        let current = row
                            .get(other_id as usize)
                            .copied()
                            .unwrap_or(DiplomacyRelation::Neutral);
                        let display = if current == DiplomacyRelation::SelfX {
                            DiplomacyRelation::Neutral
                        } else {
                            current
                        };

                        ui.label(other_name);
                        let mut chosen = display;
                        egui::ComboBox::from_id_salt(("dip_rel", selected_id, other_id))
                            .selected_text(
                                egui::RichText::new(display.as_fmg_str())
                                    .color(relation_color(display)),
                            )
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for rel in DiplomacyRelation::ALL_EDITABLE {
                                    let text = egui::RichText::new(rel.as_fmg_str())
                                        .color(relation_color(rel));
                                    if ui.selectable_value(&mut chosen, rel, text).clicked()
                                        && chosen != display
                                    {
                                        pending_change = Some((other_id, chosen));
                                    }
                                }
                            });

                        let recip = display.reciprocal();
                        ui.colored_label(relation_color(recip), recip.as_fmg_str());
                        ui.end_row();
                    }
                });
        });

    if let Some((other_id, new_rel)) = pending_change {
        set_relation(oc.world, selected_id, other_id, new_rel);
        *oc.dirty = true;
    }
}

fn show_diplomacy_matrix_tab(
    ui: &mut egui::Ui,
    oc: &mut OverviewsContext<'_>,
    active_ids: &[(u16, String)],
) {
    let mut select_state: Option<u16> = None;

    egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
        egui::Grid::new("diplomacy_matrix_grid")
            .striped(true)
            .spacing([6.0, 3.0])
            .show(ui, |ui| {
                ui.label("");
                for (_, name) in active_ids {
                    let short: String = name.chars().take(6).collect();
                    ui.label(short).on_hover_text(name);
                }
                ui.end_row();

                for &(row_id, ref row_name) in active_ids {
                    if ui
                        .selectable_label(
                            oc.state.military_ui.diplomacy_selected_state == row_id,
                            row_name,
                        )
                        .clicked()
                    {
                        select_state = Some(row_id);
                    }
                    let row = oc
                        .world
                        .states
                        .get(row_id as usize)
                        .map(|s| diplomacy_row_from_value(&s.diplomacy))
                        .unwrap_or_default();
                    for &(col_id, ref col_name) in active_ids {
                        if row_id == col_id {
                            ui.label("—");
                        } else {
                            let rel = row
                                .get(col_id as usize)
                                .copied()
                                .unwrap_or(DiplomacyRelation::Unknown);
                            if matches!(rel, DiplomacyRelation::SelfX | DiplomacyRelation::Unknown)
                            {
                                ui.label("·").on_hover_text(format!(
                                    "{row_name} ↔ {col_name}: {}",
                                    rel.as_fmg_str()
                                ));
                            } else {
                                let short: String = rel.as_fmg_str().chars().take(3).collect();
                                ui.colored_label(relation_color(rel), short).on_hover_text(
                                    format!("{row_name} ↔ {col_name}: {}", rel.as_fmg_str()),
                                );
                            }
                        }
                    }
                    ui.end_row();
                }
            });
    });

    if let Some(id) = select_state {
        oc.state.military_ui.diplomacy_selected_state = id;
    }
}

fn show_diplomacy_chronicle_tab(ui: &mut egui::Ui, world: &World) {
    let entries = world.states.first().and_then(|s| s.diplomacy.as_array());
    let Some(arr) = entries else {
        ui.label("No diplomatic chronicle entries yet.");
        return;
    };
    if arr.is_empty() {
        ui.label("No diplomatic chronicle entries yet.");
        return;
    }
    egui::ScrollArea::vertical()
        .max_height(380.0)
        .show(ui, |ui| {
            for (idx, item) in arr.iter().rev().enumerate() {
                if let Some(lines) = item.as_array() {
                    let title = lines
                        .first()
                        .and_then(|v| v.as_str())
                        .unwrap_or("Diplomatic Event");
                    ui.strong(format!("{}. {title}", arr.len() - idx));
                    for line in lines.iter().skip(1) {
                        if let Some(text) = line.as_str() {
                            ui.label(format!("  • {text}"));
                        }
                    }
                    ui.add_space(4.0);
                }
            }
        });
}

fn show_diplomacy_campaigns_tab(ui: &mut egui::Ui, world: &World, selected_id: u16) {
    let campaigns = world
        .states
        .get(selected_id as usize)
        .map(|s| campaigns_from_value(&s.campaigns))
        .unwrap_or_default();

    if campaigns.is_empty() {
        ui.label("No recorded campaigns for this state.");
        return;
    }

    egui::ScrollArea::vertical()
        .max_height(380.0)
        .show(ui, |ui| {
            egui::Grid::new("diplomacy_campaigns_grid")
                .striped(true)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Campaign");
                    ui.strong("Years");
                    ui.strong("Attacker");
                    ui.strong("Defender");
                    ui.end_row();

                    for c in &campaigns {
                        ui.label(&c.name);
                        let years = if c.end == 0 {
                            format!("{} – ongoing", c.start)
                        } else {
                            format!("{} – {}", c.start, c.end)
                        };
                        ui.label(years);
                        ui.label(state_name_or_id(world, c.attacker));
                        ui.label(state_name_or_id(world, c.defender));
                        ui.end_row();
                    }
                });
        });
}

fn relation_color(rel: DiplomacyRelation) -> egui::Color32 {
    match rel {
        DiplomacyRelation::Ally => egui::Color32::from_rgb(80, 200, 110),
        DiplomacyRelation::Friendly => egui::Color32::from_rgb(130, 210, 170),
        DiplomacyRelation::Neutral => egui::Color32::from_rgb(185, 195, 200),
        DiplomacyRelation::Suspicion => egui::Color32::from_rgb(230, 185, 80),
        DiplomacyRelation::Rival => egui::Color32::from_rgb(235, 130, 60),
        DiplomacyRelation::Enemy => egui::Color32::from_rgb(235, 75, 75),
        DiplomacyRelation::Vassal => egui::Color32::from_rgb(140, 170, 240),
        DiplomacyRelation::Suzerain => egui::Color32::from_rgb(180, 130, 240),
        DiplomacyRelation::Unknown | DiplomacyRelation::SelfX => egui::Color32::GRAY,
    }
}

// ---------------------------------------------------------------------------
// 2. Military Overview Window
// ---------------------------------------------------------------------------

fn show_military_overview_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_military;
    egui::Window::new("Military Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([760.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Regenerate Military").clicked() {
                    oc.state.military_ui.military_regen_salt =
                        oc.state.military_ui.military_regen_salt.wrapping_add(1);
                    let seed = format!(
                        "{}-mil-{}",
                        oc.world.header.seed, oc.state.military_ui.military_regen_salt
                    );
                    regenerate_military(oc.world, &seed);
                    *oc.dirty = true;
                }
                if ui.button("Open Regiments").clicked() {
                    oc.state.show_regiments = true;
                }
                if ui.button("Open Battle Simulator").clicked() {
                    oc.state.show_battle = true;
                }
            });

            ui.separator();

            let pop_rate = oc.world.settings.population_rate.max(1.0);
            let mut open_regiments_for: Option<u16> = None;

            egui::ScrollArea::both().max_height(350.0).show(ui, |ui| {
                egui::Grid::new("military_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("State");
                        ui.strong("Infantry");
                        ui.strong("Archers");
                        ui.strong("Cavalry");
                        ui.strong("Artillery");
                        ui.strong("Fleet");
                        ui.strong("Total");
                        ui.strong("Troops / 1k pop");
                        ui.strong("Regiments");
                        ui.end_row();

                        for st in oc.world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                            let regs = regiments_from_value(&st.military);
                            let mut inf = 0u32;
                            let mut arc = 0u32;
                            let mut cav = 0u32;
                            let mut art = 0u32;
                            let mut flt = 0u32;
                            let mut tot = 0u32;

                            for r in &regs {
                                inf += r.u.get("infantry").copied().unwrap_or(0);
                                arc += r.u.get("archers").copied().unwrap_or(0);
                                cav += r.u.get("cavalry").copied().unwrap_or(0);
                                art += r.u.get("artillery").copied().unwrap_or(0);
                                flt += r.u.get("fleet").copied().unwrap_or(0);
                                tot += if r.a > 0 { r.a } else { r.t };
                            }

                            let total_pop = (st.rural_pop + st.urban_pop) * pop_rate;
                            let per_1k = if total_pop > 0.0 {
                                (tot as f32 / total_pop) * 1000.0
                            } else {
                                0.0
                            };

                            if ui.link(&st.name).clicked() {
                                open_regiments_for = Some(st.id);
                            }
                            ui.label(inf.to_string());
                            ui.label(arc.to_string());
                            ui.label(cav.to_string());
                            ui.label(art.to_string());
                            ui.label(flt.to_string());
                            ui.strong(tot.to_string());
                            ui.label(format!("{per_1k:.1}"));
                            ui.label(regs.len().to_string());
                            ui.end_row();
                        }
                    });
            });

            if let Some(sid) = open_regiments_for {
                oc.state.military_ui.regiments_state_filter = sid;
                oc.state.show_regiments = true;
            }
        });
    oc.state.show_military = open;
}

// ---------------------------------------------------------------------------
// 3. Regiments Overview & Editor Window
// ---------------------------------------------------------------------------

fn show_regiments_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_regiments;
    egui::Window::new("Regiments Overview & Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([780.0, 520.0])
        .show(ctx, |ui| {
            let active_states: Vec<(u16, String)> = oc
                .world
                .states
                .iter()
                .filter(|s| s.id > 0 && !s.removed)
                .map(|s| (s.id, s.name.clone()))
                .collect();

            ui.horizontal(|ui| {
                let filter_label = if oc.state.military_ui.regiments_state_filter == 0 {
                    "All states".to_string()
                } else {
                    state_name_or_id(oc.world, oc.state.military_ui.regiments_state_filter)
                };
                ui.label("State:");
                egui::ComboBox::from_id_salt("regiments_state_filter")
                    .selected_text(filter_label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut oc.state.military_ui.regiments_state_filter,
                            0,
                            "All states",
                        );
                        for (id, name) in &active_states {
                            ui.selectable_value(
                                &mut oc.state.military_ui.regiments_state_filter,
                                *id,
                                name,
                            );
                        }
                    });

                if ui.button("+ Add Regiment").clicked() {
                    let target_sid = if oc.state.military_ui.regiments_state_filter > 0 {
                        oc.state.military_ui.regiments_state_filter
                    } else {
                        active_states.first().map(|(id, _)| *id).unwrap_or(0)
                    };
                    if target_sid > 0 {
                        if let Some(new_id) = add_new_regiment(oc.world, target_sid) {
                            oc.state.military_ui.selected_regiment = Some((target_sid, new_id));
                            *oc.dirty = true;
                        }
                    }
                }
            });

            ui.separator();

            // Collect list of regiments matching filter.
            let filter_sid = oc.state.military_ui.regiments_state_filter;
            let mut rows: Vec<(u16, String, Regiment)> = Vec::new();
            for st in oc.world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                if filter_sid > 0 && st.id != filter_sid {
                    continue;
                }
                for reg in regiments_from_value(&st.military) {
                    rows.push((st.id, st.name.clone(), reg));
                }
            }

            let mut locate_target: Option<[f32; 2]> = None;

            egui::ScrollArea::vertical()
                .id_salt("regiments_list_scroll")
                .max_height(220.0)
                .show(ui, |ui| {
                    egui::Grid::new("regiments_list_grid")
                        .striped(true)
                        .spacing([10.0, 3.0])
                        .show(ui, |ui| {
                            ui.strong("State");
                            ui.strong("Icon");
                            ui.strong("Regiment");
                            ui.strong("Type");
                            ui.strong("Troops");
                            ui.strong("Actions");
                            ui.end_row();

                            for (sid, sname, reg) in &rows {
                                let is_sel =
                                    oc.state.military_ui.selected_regiment == Some((*sid, reg.i));
                                ui.label(sname);
                                ui.label(&reg.icon);
                                if ui.selectable_label(is_sel, &reg.name).clicked() {
                                    oc.state.military_ui.selected_regiment = Some((*sid, reg.i));
                                }
                                ui.label(if reg.is_naval() { "Fleet" } else { "Land" });
                                ui.label(reg.a.to_string());
                                ui.horizontal(|ui| {
                                    if ui.small_button("Locate").clicked() {
                                        locate_target = Some([reg.x, reg.y]);
                                    }
                                    if ui.small_button("Edit").clicked() {
                                        oc.state.military_ui.selected_regiment =
                                            Some((*sid, reg.i));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                });

            if let Some(pos) = locate_target {
                oc.camera.center = pos;
                oc.camera.extent_y = oc.camera.extent_y.min(260.0);
            }

            // Selected regiment editor panel.
            if let Some((sel_sid, sel_rid)) = oc.state.military_ui.selected_regiment {
                ui.separator();
                show_selected_regiment_editor(ui, oc, sel_sid, sel_rid);
            }
        });
    oc.state.show_regiments = open;
}

fn show_selected_regiment_editor(
    ui: &mut egui::Ui,
    oc: &mut OverviewsContext<'_>,
    state_id: u16,
    reg_id: u32,
) {
    let Some(st) = oc.world.states.get(state_id as usize) else {
        oc.state.military_ui.selected_regiment = None;
        return;
    };
    let mut regs = regiments_from_value(&st.military);
    let Some(idx) = regs.iter().position(|r| r.i == reg_id) else {
        oc.state.military_ui.selected_regiment = None;
        return;
    };

    let mut reg = regs[idx].clone();
    let mut changed = false;
    let mut do_split = false;
    let mut do_delete = false;

    ui.strong(format!(
        "Edit Regiment #{reg_id} ({})",
        state_name_or_id(oc.world, state_id)
    ));

    ui.horizontal(|ui| {
        ui.label("Name:");
        if ui
            .add(egui::TextEdit::singleline(&mut reg.name).desired_width(220.0))
            .changed()
        {
            changed = true;
        }
        ui.label("Icon:");
        if ui
            .add(egui::TextEdit::singleline(&mut reg.icon).desired_width(40.0))
            .changed()
        {
            changed = true;
        }
        for preset in ["⚔️", "🏹", "🐴", "💣", "🌊", "👑", "🛡️"] {
            if ui.small_button(preset).clicked() {
                reg.icon = preset.to_string();
                changed = true;
            }
        }
    });

    ui.horizontal_wrapped(|ui| {
        for opt in default_military_options() {
            let count = reg.u.entry(opt.name.clone()).or_insert(0);
            ui.label(format!("{} {}:", opt.icon, opt.name));
            if ui
                .add(egui::DragValue::new(count).speed(10.0).range(0..=500_000))
                .changed()
            {
                changed = true;
            }
        }
    });

    ui.horizontal(|ui| {
        ui.label("X:");
        if ui
            .add(egui::DragValue::new(&mut reg.x).speed(0.5))
            .changed()
        {
            changed = true;
        }
        ui.label("Y:");
        if ui
            .add(egui::DragValue::new(&mut reg.y).speed(0.5))
            .changed()
        {
            changed = true;
        }
        ui.label("Base X:");
        if ui
            .add(egui::DragValue::new(&mut reg.bx).speed(0.5))
            .changed()
        {
            changed = true;
        }
        ui.label("Base Y:");
        if ui
            .add(egui::DragValue::new(&mut reg.by).speed(0.5))
            .changed()
        {
            changed = true;
        }
        if ui.small_button("Return to Base").clicked() {
            reg.x = reg.bx;
            reg.y = reg.by;
            changed = true;
        }
    });

    ui.horizontal(|ui| {
        if ui.button("Split Regiment").clicked() {
            do_split = true;
        }
        if ui
            .button(
                egui::RichText::new("Delete Regiment").color(egui::Color32::from_rgb(235, 90, 90)),
            )
            .clicked()
        {
            do_delete = true;
        }
    });

    if do_delete {
        regs.remove(idx);
        if let Some(st_mut) = oc.world.states.get_mut(state_id as usize) {
            st_mut.military = regiments_to_value(&regs);
        }
        oc.state.military_ui.selected_regiment = None;
        *oc.dirty = true;
        return;
    }

    if do_split {
        let next_id = regs
            .iter()
            .map(|r| r.i)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let mut second = reg.clone();
        second.i = next_id;
        second.name = format!("{} (Detachment)", reg.name);
        second.x += 10.0;
        second.y += 10.0;
        second.bx = second.x;
        second.by = second.y;
        for (unit, count) in &mut reg.u {
            let half = *count / 2;
            *count -= half;
            second.u.insert(unit.clone(), half);
        }
        reg.recompute_total();
        second.recompute_total();
        regs[idx] = reg;
        regs.push(second);
        if let Some(st_mut) = oc.world.states.get_mut(state_id as usize) {
            st_mut.military = regiments_to_value(&regs);
        }
        *oc.dirty = true;
        return;
    }

    if changed {
        reg.u.retain(|_, &mut v| v > 0);
        reg.recompute_total();
        regs[idx] = reg;
        if let Some(st_mut) = oc.world.states.get_mut(state_id as usize) {
            st_mut.military = regiments_to_value(&regs);
        }
        *oc.dirty = true;
    }
}

fn add_new_regiment(world: &mut World, state_id: u16) -> Option<u32> {
    let st = world.states.get(state_id as usize)?;
    let mut regs = regiments_from_value(&st.military);
    let next_id = regs.iter().map(|r| r.i).max().map(|m| m + 1).unwrap_or(0);
    let (cell, pos) = world
        .burgs
        .iter()
        .find(|b| !b.removed && b.state == state_id && b.is_capital)
        .map(|b| (b.cell, b.position))
        .unwrap_or_else(|| {
            let p = world
                .pack
                .points
                .get(st.center_cell as usize)
                .copied()
                .unwrap_or(st.pole_of_inaccessibility);
            (st.center_cell, p)
        });

    let mut u = BTreeMap::new();
    u.insert("infantry".to_string(), 500);
    u.insert("archers".to_string(), 200);
    let mut reg = Regiment {
        i: next_id,
        t: 700,
        name: format!("New Regiment #{}", next_id + 1),
        a: 700,
        s: 0,
        cell,
        x: pos[0],
        y: pos[1],
        bx: pos[0],
        by: pos[1],
        u,
        n: 0,
        unit_type: "melee".to_string(),
        icon: "⚔️".to_string(),
        state: state_id,
        angle: 0.0,
    };
    reg.recompute_total();
    regs.push(reg);
    if let Some(st_mut) = world.states.get_mut(state_id as usize) {
        st_mut.military = regiments_to_value(&regs);
    }
    Some(next_id)
}

// ---------------------------------------------------------------------------
// 4. Battle Simulator (Battle Screen)
// ---------------------------------------------------------------------------

fn show_battle_simulator_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_battle;
    egui::Window::new("Battle Simulator")
        .open(&mut open)
        .resizable(true)
        .default_size([740.0, 520.0])
        .show(ctx, |ui| {
            // Gather all available regiments across active states.
            let all_regs: Vec<(u16, String, Regiment)> = oc
                .world
                .states
                .iter()
                .filter(|s| s.id > 0 && !s.removed)
                .flat_map(|s| {
                    let sname = s.name.clone();
                    let sid = s.id;
                    regiments_from_value(&s.military)
                        .into_iter()
                        .map(move |r| (sid, sname.clone(), r))
                })
                .collect();

            if all_regs.is_empty() {
                ui.label("No regiments available. Generate or add regiments first.");
                return;
            }

            // Prune stale selections.
            oc.state
                .military_ui
                .battle_attackers
                .retain(|k| all_regs.iter().any(|(s, _, r)| (*s, r.i) == *k));
            oc.state
                .military_ui
                .battle_defenders
                .retain(|k| all_regs.iter().any(|(s, _, r)| (*s, r.i) == *k));

            // Top controls: Battle Type & Seed.
            ui.horizontal_wrapped(|ui| {
                ui.label("Battle Type:");
                egui::ComboBox::from_id_salt("battle_type_combo")
                    .selected_text(oc.state.military_ui.battle_type.label())
                    .show_ui(ui, |ui| {
                        for bt in BattleType::ALL {
                            ui.selectable_value(
                                &mut oc.state.military_ui.battle_type,
                                bt,
                                bt.label(),
                            );
                        }
                    });
                ui.separator();
                ui.label("Seed:");
                ui.add(
                    egui::TextEdit::singleline(&mut oc.state.military_ui.battle_seed)
                        .desired_width(120.0),
                );
                if ui.small_button("Next Seed").clicked() {
                    oc.state.military_ui.battle_counter =
                        oc.state.military_ui.battle_counter.saturating_add(1);
                    oc.state.military_ui.battle_seed =
                        format!("battle-{}", oc.state.military_ui.battle_counter);
                }
            });

            ui.separator();

            // Two-column regiment pickers: Attackers vs Defenders.
            ui.columns(2, |cols| {
                cols[0].strong("Attackers");
                regiment_picker_column(
                    &mut cols[0],
                    "att",
                    &all_regs,
                    &mut oc.state.military_ui.battle_attackers,
                    &oc.state.military_ui.battle_defenders,
                );

                cols[1].strong("Defenders");
                regiment_picker_column(
                    &mut cols[1],
                    "def",
                    &all_regs,
                    &mut oc.state.military_ui.battle_defenders,
                    &oc.state.military_ui.battle_attackers,
                );
            });

            let att_regs: Vec<Regiment> = oc
                .state
                .military_ui
                .battle_attackers
                .iter()
                .filter_map(|&(sid, rid)| {
                    all_regs
                        .iter()
                        .find(|(s, _, r)| *s == sid && r.i == rid)
                        .map(|(_, _, r)| r.clone())
                })
                .collect();
            let def_regs: Vec<Regiment> = oc
                .state
                .military_ui
                .battle_defenders
                .iter()
                .filter_map(|&(sid, rid)| {
                    all_regs
                        .iter()
                        .find(|(s, _, r)| *s == sid && r.i == rid)
                        .map(|(_, _, r)| r.clone())
                })
                .collect();

            // Live power comparison bar.
            let att_power = compute_side_power(&att_regs, oc.state.military_ui.battle_type, true);
            let def_power = compute_side_power(&def_regs, oc.state.military_ui.battle_type, false);
            let total_power = (att_power + def_power).max(0.001);
            let att_frac = (att_power / total_power).clamp(0.0, 1.0);

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Attackers Power: {att_power:.1}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Defenders Power: {def_power:.1}"));
                });
            });
            let (bar_rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
            let painter = ui.painter();
            let split_x = bar_rect.min.x + bar_rect.width() * att_frac;
            painter.rect_filled(
                egui::Rect::from_min_max(bar_rect.min, egui::pos2(split_x, bar_rect.max.y)),
                2.0,
                egui::Color32::from_rgb(205, 82, 74),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(split_x, bar_rect.min.y), bar_rect.max),
                2.0,
                egui::Color32::from_rgb(65, 130, 180),
            );

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can_sim = !att_regs.is_empty() && !def_regs.is_empty();
                if ui
                    .add_enabled(can_sim, egui::Button::new("Simulate Battle"))
                    .clicked()
                {
                    let res = resolve_battle(
                        &att_regs,
                        &def_regs,
                        oc.state.military_ui.battle_type,
                        &oc.state.military_ui.battle_seed,
                    );
                    oc.state.military_ui.battle_result = Some(res);
                    oc.state.military_ui.battle_applied = false;
                }

                let can_apply = oc.state.military_ui.battle_result.is_some()
                    && !oc.state.military_ui.battle_applied;
                if ui
                    .add_enabled(can_apply, egui::Button::new("Apply Casualties to World"))
                    .clicked()
                {
                    if let Some(res) = oc.state.military_ui.battle_result.clone() {
                        apply_battle_result(oc.world, &res);
                        oc.state.military_ui.battle_applied = true;
                        *oc.dirty = true;
                    }
                }
                if oc.state.military_ui.battle_applied {
                    ui.colored_label(
                        egui::Color32::from_rgb(90, 200, 120),
                        "Casualties applied to world.",
                    );
                }
            });

            // Results breakdown.
            if let Some(res) = &oc.state.military_ui.battle_result {
                ui.separator();
                ui.strong(format!(
                    "Outcome: {} ({} rounds)",
                    res.outcome_summary, res.rounds
                ));
                ui.label(format!(
                    "Attackers casualties: {:.1}% (morale {:.0})  |  Defenders casualties: {:.1}% (morale {:.0})",
                    res.attacker_casualties_pct,
                    res.attacker_morale,
                    res.defender_casualties_pct,
                    res.defender_morale
                ));

                egui::ScrollArea::vertical()
                    .id_salt("battle_result_scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        egui::Grid::new("battle_outcome_grid")
                            .striped(true)
                            .spacing([10.0, 3.0])
                            .show(ui, |ui| {
                                ui.strong("Side");
                                ui.strong("Regiment");
                                ui.strong("Initial");
                                ui.strong("Casualties");
                                ui.strong("Survivors");
                                ui.end_row();

                                for o in &res.attackers {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(220, 110, 100),
                                        "Attacker",
                                    );
                                    ui.label(&o.regiment_name);
                                    ui.label(o.initial_total.to_string());
                                    ui.colored_label(
                                        egui::Color32::from_rgb(235, 85, 85),
                                        format!("-{}", o.casualties_total),
                                    );
                                    ui.colored_label(
                                        egui::Color32::from_rgb(95, 205, 120),
                                        o.survivors_total.to_string(),
                                    );
                                    ui.end_row();
                                }
                                for o in &res.defenders {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(100, 170, 225),
                                        "Defender",
                                    );
                                    ui.label(&o.regiment_name);
                                    ui.label(o.initial_total.to_string());
                                    ui.colored_label(
                                        egui::Color32::from_rgb(235, 85, 85),
                                        format!("-{}", o.casualties_total),
                                    );
                                    ui.colored_label(
                                        egui::Color32::from_rgb(95, 205, 120),
                                        o.survivors_total.to_string(),
                                    );
                                    ui.end_row();
                                }
                            });

                        if !res.phase_log.is_empty() {
                            ui.collapsing("Phase Log", |ui| {
                                for line in &res.phase_log {
                                    ui.small(line);
                                }
                            });
                        }
                    });
            }
        });
    oc.state.show_battle = open;
}

fn regiment_picker_column(
    ui: &mut egui::Ui,
    salt: &str,
    all_regs: &[(u16, String, Regiment)],
    selected: &mut Vec<(u16, u32)>,
    other_side: &[(u16, u32)],
) {
    egui::ScrollArea::vertical()
        .id_salt(("battle_picker", salt))
        .max_height(145.0)
        .show(ui, |ui| {
            for (sid, sname, reg) in all_regs {
                let key = (*sid, reg.i);
                let in_other = other_side.contains(&key);
                let mut is_in = selected.contains(&key);
                let label = format!("{} {} — {} ({})", reg.icon, reg.name, sname, reg.a);
                ui.add_enabled_ui(!in_other, |ui| {
                    if ui.checkbox(&mut is_in, label).changed() {
                        if is_in {
                            selected.push(key);
                        } else {
                            selected.retain(|k| *k != key);
                        }
                    }
                });
            }
        });
}

fn state_name_or_id(world: &World, state_id: u16) -> String {
    if state_id == 0 {
        return "Wildlands".to_string();
    }
    world
        .states
        .get(state_id as usize)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| format!("State #{state_id}"))
}
