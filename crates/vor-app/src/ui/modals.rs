//! Export / Save / Load / New-Map modals (egui windows).

use std::path::{Path, PathBuf};

use crate::png_export::ExportOverlays;
use vor_core::World;
use vor_render::layers::DynamicLayerIds;
use vor_render::{Camera, LayerFlags, Renderer};

/// Export modal — PNG / SVG with native OS save-file dialog + quick export.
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
    egui::Window::new("Export")
        .open(show)
        .default_size([320.0, 210.0])
        .show(ctx, |ui| {
            let default_stem = vorn_save_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("voronia_map");

            ui.label("Export current map view or vector document:");
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                if ui.button("Export PNG…").clicked() {
                    let chosen = rfd::FileDialog::new()
                        .set_title("Export PNG")
                        .add_filter("PNG Image", &["png"])
                        .set_file_name(format!("{default_stem}.png"))
                        .save_file();
                    if let Some(path) = chosen {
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
                }
                if ui.button("Quick PNG").clicked() {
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
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Export SVG…").clicked() {
                    let chosen = rfd::FileDialog::new()
                        .set_title("Export SVG")
                        .add_filter("SVG Vector", &["svg"])
                        .set_file_name(format!("{default_stem}.svg"))
                        .save_file();
                    if let Some(path) = chosen {
                        match crate::svg_export::export_svg(world, &path) {
                            Ok(()) => tracing::info!("SVG exported: {}", path.display()),
                            Err(e) => tracing::warn!("SVG failed: {e}"),
                        }
                    }
                }
                if ui.button("Quick SVG").clicked() {
                    let path = vorn_save_path.with_extension("svg");
                    match crate::svg_export::export_svg(world, &path) {
                        Ok(()) => tracing::info!("SVG exported: {}", path.display()),
                        Err(e) => tracing::warn!("SVG failed: {e}"),
                    }
                }
            });

            ui.separator();
            ui.label("FMG JSON (1:1 Compatible):");
            ui.add_space(4.0);
            let json_kinds = [
                ("Full JSON…", vor_format::ExportJsonKind::Full),
                ("Minimal JSON…", vor_format::ExportJsonKind::Minimal),
                ("Pack Cells…", vor_format::ExportJsonKind::PackCells),
                ("Grid Cells…", vor_format::ExportJsonKind::GridCells),
            ];
            egui::Grid::new("export_fmg_json_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    for (idx, (label, kind)) in json_kinds.iter().enumerate() {
                        if ui.button(*label).clicked() {
                            let chosen = rfd::FileDialog::new()
                                .set_title(format!("Export FMG {} JSON", kind.suffix()))
                                .add_filter("FMG JSON", &["json"])
                                .set_file_name(format!("{default_stem} {}.json", kind.suffix()))
                                .save_file();
                            if let Some(path) = chosen {
                                match vor_format::export_json(world, *kind, &path) {
                                    Ok(()) => tracing::info!(
                                        "FMG {} JSON exported: {}",
                                        kind.suffix(),
                                        path.display()
                                    ),
                                    Err(e) => tracing::warn!("JSON export failed: {e}"),
                                }
                            }
                        }
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });

            ui.separator();
            ui.small(format!(
                "Default folder: {}",
                vorn_save_path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| ".".to_string())
            ));
        });
}

/// Save modal — manual `.vorn` save, Save As via native OS dialog, and autosave toggle.
/// Returns `Some(new_path)` if the user saved to a new file path.
pub fn save_modal(
    ctx: &egui::Context,
    show: &mut bool,
    world: &World,
    vorn_save_path: &Path,
    autosave_enabled: &mut bool,
) -> Option<PathBuf> {
    let mut saved_as = None;
    egui::Window::new("Save")
        .open(show)
        .default_size([320.0, 170.0])
        .show(ctx, |ui| {
            ui.small(format!("Target: {}", vorn_save_path.display()));
            ui.add_space(4.0);
            ui.checkbox(autosave_enabled, "Autosave every 60s");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save now").clicked() {
                    match vor_format::save::save_world(vorn_save_path, world) {
                        Ok(()) => tracing::info!("Saved: {}", vorn_save_path.display()),
                        Err(e) => tracing::warn!("Save failed: {e}"),
                    }
                }
                if ui.button("Save As…").clicked() {
                    let default_name = vorn_save_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("world.vorn");
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Save Voronia World")
                        .add_filter("Voronia World", &["vorn"])
                        .set_file_name(default_name)
                        .save_file()
                    {
                        match vor_format::save::save_world(&path, world) {
                            Ok(()) => {
                                tracing::info!("Saved: {}", path.display());
                                saved_as = Some(path);
                            }
                            Err(e) => tracing::warn!("Save As failed: {e}"),
                        }
                    }
                }
            });
        });
    saved_as
}

/// Load modal — opens native OS file picker OR loads a typed/pasted file path
/// for `.map` (Azgaar FMG) and `.vorn` (Voronia), showing clear status feedback.
pub fn load_modal(
    ctx: &egui::Context,
    show: &mut bool,
    path_input: &mut String,
    status: &mut Option<(String, bool)>,
) -> Option<PathBuf> {
    let mut picked = None;
    let mut close = false;
    egui::Window::new("Open Map")
        .open(show)
        .resizable(true)
        .default_size([400.0, 175.0])
        .show(ctx, |ui| {
            ui.label("Supported formats: Azgaar .map, Voronia .vorn");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Browse File…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Open Map")
                        .add_filter("Maps (.map, .vorn)", &["map", "vorn"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        *path_input = path.display().to_string();
                        picked = Some(path);
                        close = true;
                    } else {
                        *status = Some((
                            "No file selected (or OS file dialog unavailable — paste path below)."
                                .to_string(),
                            true,
                        ));
                    }
                }
            });
            ui.add_space(6.0);
            ui.label("Or enter file path directly:");
            ui.horizontal(|ui| {
                let enter = ui
                    .add(
                        egui::TextEdit::singleline(path_input)
                            .desired_width(290.0)
                            .hint_text("/path/to/world.map or .vorn"),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Load").clicked() || enter {
                    let trimmed = path_input.trim().trim_matches('"').trim_matches('\'');
                    if trimmed.is_empty() {
                        *status = Some(("Please enter a file path.".to_string(), true));
                    } else {
                        let p = PathBuf::from(trimmed);
                        if p.exists() {
                            picked = Some(p);
                            close = true;
                        } else {
                            *status = Some((format!("File not found: {}", p.display()), true));
                        }
                    }
                }
            });
        });
    if close {
        *show = false;
    }
    picked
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

/// Action chosen by the user on the startup sheet.
#[derive(Debug, Clone)]
pub enum WelcomeAction {
    OpenFile(PathBuf),
    OpenNewMapDialog,
    GenerateTemplate(Option<String>),
    ExploreCurrent,
}

/// Quiet two-column start sheet shown when Voronia launches without a file argument.
pub fn welcome_modal(ctx: &egui::Context, show: &mut bool) -> Option<WelcomeAction> {
    if !*show {
        return None;
    }
    let mut action = None;
    let mut close = false;
    let ink = egui::Color32::from_rgb(0xe4, 0xea, 0xeb);
    let muted = egui::Color32::from_rgb(0x92, 0xa0, 0xa5);

    egui::Window::new("Start")
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .fixed_size(egui::vec2(480.0, 236.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Voronia")
                        .size(20.0)
                        .strong()
                        .color(ink),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .size(11.0)
                            .color(muted),
                    );
                });
            });
            ui.label(
                egui::RichText::new("Native cartographic world generator and atlas editor")
                    .size(12.0)
                    .color(muted),
            );
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                cols[0].label(egui::RichText::new("Workspace").strong().color(ink));
                cols[0].add_space(4.0);
                let w = cols[0].available_width();
                if cols[0]
                    .add_sized([w, 28.0], egui::Button::new("Open map (.map, .vorn)…"))
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Open Map")
                        .add_filter("Maps (.map, .vorn)", &["map", "vorn"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        action = Some(WelcomeAction::OpenFile(path));
                        close = true;
                    }
                }
                cols[0].add_space(4.0);
                if cols[0]
                    .add_sized([w, 28.0], egui::Button::new("New custom world…"))
                    .clicked()
                {
                    action = Some(WelcomeAction::OpenNewMapDialog);
                    close = true;
                }
                cols[0].add_space(10.0);
                if cols[0]
                    .add_sized([w, 26.0], egui::Button::new("Continue with current map"))
                    .clicked()
                {
                    action = Some(WelcomeAction::ExploreCurrent);
                    close = true;
                }

                cols[1].label(
                    egui::RichText::new("Quick start by template")
                        .strong()
                        .color(ink),
                );
                cols[1].add_space(4.0);
                let templates: &[(&str, Option<&str>)] = &[
                    ("Continents", Some("Continents")),
                    ("Archipelago", Some("Archipelago")),
                    ("Pangea", Some("Pangea")),
                    ("Mediterranean", Some("Mediterranean")),
                    ("Atoll", Some("Atoll")),
                    ("Random", None),
                ];
                egui::Grid::new("welcome-templates-grid")
                    .num_columns(2)
                    .spacing([6.0, 5.0])
                    .show(&mut cols[1], |ui| {
                        for (i, (label, tmpl)) in templates.iter().enumerate() {
                            if ui
                                .add_sized([104.0, 26.0], egui::Button::new(*label))
                                .clicked()
                            {
                                action =
                                    Some(WelcomeAction::GenerateTemplate(tmpl.map(str::to_string)));
                                close = true;
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });

    if close {
        *show = false;
    }
    action
}
