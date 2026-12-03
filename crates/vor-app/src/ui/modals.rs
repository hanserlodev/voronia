//! Export / Save / Load / New-Map modals (egui windows).

use std::path::Path;

use crate::png_export::ExportOverlays;
use vor_core::World;
use vor_render::layers::DynamicLayerIds;
use vor_render::{Camera, LayerFlags, Renderer};

/// Export modal — PNG / SVG / JSON (JSON deferred).
#[allow(clippy::too_many_arguments)]
pub fn export_modal(
    ctx: &egui::Context,
    show: &mut bool,
    renderer: &Renderer,
    camera: &Camera,
    layer_flags: &LayerFlags,
    dyn_ids: &DynamicLayerIds,
    overlays: &ExportOverlays<'_>,
    vorn_save_path: &Path,
    world: &World,
) {
    let mut fmt = 0; // 0=PNG, 1=SVG, 2=JSON
    egui::Window::new("Export")
        .open(show)
        .default_size([280.0, 200.0])
        .show(ctx, |ui| {
            ui.label("Format:");
            ui.horizontal(|ui| {
                ui.radio_value(&mut fmt, 0, "PNG");
                ui.radio_value(&mut fmt, 1, "SVG");
                ui.radio_value(&mut fmt, 2, "JSON");
            });
            ui.separator();
            if ui.button("Export").clicked() {
                match fmt {
                    0 => {
                        let path = vorn_save_path.with_extension("png");
                        match crate::png_export::export_png(
                            renderer,
                            camera,
                            layer_flags,
                            dyn_ids,
                            overlays,
                            camera.extent_y as u32 * 2,
                            camera.extent_y as u32,
                            &path,
                        ) {
                            Ok(()) => tracing::info!("PNG exported: {}", path.display()),
                            Err(e) => tracing::warn!("PNG failed: {e}"),
                        }
                    }
                    1 => {
                        let path = vorn_save_path.with_extension("svg");
                        match crate::svg_export::export_svg(world, &path) {
                            Ok(()) => tracing::info!("SVG exported: {}", path.display()),
                            Err(e) => tracing::warn!("SVG failed: {e}"),
                        }
                    }
                    2 => {
                        tracing::info!("JSON export not implemented yet");
                    }
                    _ => {}
                }
            }
        });
}

/// Save modal — manual `.vorn` save + autosave toggle.
pub fn save_modal(
    ctx: &egui::Context,
    show: &mut bool,
    world: &World,
    vorn_save_path: &Path,
    autosave_enabled: &mut bool,
) {
    egui::Window::new("Save")
        .open(show)
        .default_size([280.0, 160.0])
        .show(ctx, |ui| {
            ui.checkbox(autosave_enabled, "Autosave every 60s");
            if ui.button("Save now").clicked() {
                match vor_format::save::save_world(vorn_save_path, world) {
                    Ok(()) => tracing::info!("Saved: {}", vorn_save_path.display()),
                    Err(e) => tracing::warn!("Save failed: {e}"),
                }
            }
        });
}

/// Load modal — placeholder until OS file dialog is wired.
pub fn load_modal(ctx: &egui::Context, show: &mut bool) {
    egui::Window::new("Load")
        .open(show)
        .default_size([280.0, 120.0])
        .show(ctx, |ui| {
            ui.label("Formats: .map, .vorn");
            ui.label("File loading via OS dialog coming soon.");
        });
}

/// Editable fields of the "New Map" dialog.
#[derive(Debug, Clone)]
pub struct NewMapForm {
    pub seed: String,
    pub width: u32,
    pub height: u32,
    pub cells: u32,
    /// Index into `HeightmapTemplate::ALL`; `None` = random template.
    pub template: Option<usize>,
}

impl Default for NewMapForm {
    fn default() -> Self {
        Self {
            seed: String::new(),
            width: 1000,
            height: 1000,
            cells: 10000,
            template: Some(3), // Continents
        }
    }
}

/// Native map generation dialog. Returns a request when "Generate" is clicked.
pub fn new_map_modal(
    ctx: &egui::Context,
    show: &mut bool,
    form: &mut NewMapForm,
) -> Option<crate::worldgen::NewMapRequest> {
    let mut request = None;
    let mut close = false;
    egui::Window::new("New Map")
        .open(show)
        .default_size([320.0, 240.0])
        .show(ctx, |ui| {
            egui::Grid::new("new-map-grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Seed:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut form.seed).desired_width(150.0));
                        if ui.small_button("random").clicked() {
                            form.seed.clear();
                        }
                    });
                    ui.end_row();

                    ui.label("Width:");
                    ui.add(egui::DragValue::new(&mut form.width).range(200..=4000));
                    ui.end_row();

                    ui.label("Height:");
                    ui.add(egui::DragValue::new(&mut form.height).range(200..=4000));
                    ui.end_row();

                    ui.label("Cells:");
                    ui.add(egui::DragValue::new(&mut form.cells).range(1000..=100_000));
                    ui.end_row();

                    ui.label("Template:");
                    let templates = vor_sim::heightmap::HeightmapTemplate::ALL;
                    let current = form
                        .template
                        .and_then(|i| templates.get(i))
                        .map(|t| t.name())
                        .unwrap_or("Random");
                    egui::ComboBox::from_id_salt("heightmap-template")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(form.template.is_none(), "Random")
                                .clicked()
                            {
                                form.template = None;
                            }
                            for (index, template) in templates.iter().enumerate() {
                                if ui
                                    .selectable_label(form.template == Some(index), template.name())
                                    .clicked()
                                {
                                    form.template = Some(index);
                                }
                            }
                        });
                    ui.end_row();
                });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Generate").clicked() {
                    request = Some(crate::worldgen::NewMapRequest {
                        seed: form.seed.clone(),
                        width: form.width,
                        height: form.height,
                        cells: form.cells,
                        template: form
                            .template
                            .and_then(|i| vor_sim::heightmap::HeightmapTemplate::ALL.get(i))
                            .map(|t| t.name().to_string()),
                    });
                    close = true;
                }
                ui.label("Generation is native and seeded: the same seed gives the same world.");
            });
        });
    if close {
        *show = false;
    }
    request
}
