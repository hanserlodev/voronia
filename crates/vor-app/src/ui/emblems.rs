//! Emblems map overlay, lazy egui texture cache, info preview strip, and floating editor window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use vor_core::World;
use vor_render::camera::Camera;
use vor_render::emblems::{
    build_emblem_svg, collect_emblem_placements, rasterize_emblem_rgba, EmblemKind,
};
use vor_render::layers::{DirtyFlags, LayerFlags};
use vor_sim::emblems::{armoria_url, generate_coa, ALL_SHIELDS};
use vor_sim::rng::Alea;

/// Resolves the `assets/charges` directory containing the 338 FMG charge SVGs.
pub fn charges_dir() -> PathBuf {
    let cwd_path = PathBuf::from("assets").join("charges");
    if cwd_path.is_dir() {
        return cwd_path;
    }
    [env!("CARGO_MANIFEST_DIR"), "..", "..", "assets", "charges"]
        .iter()
        .collect()
}

/// Opens a URL in the user's default browser using OS-native commands.
pub fn open_in_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let res = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let res = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let res = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();

    if let Err(e) = res {
        tracing::warn!("failed to open browser URL {url}: {e}");
    }
}

/// Lazy `egui::TextureHandle` cache for rasterized emblems.
///
/// Keyed by `(EmblemKind, id, size_px)` + a monotonic revision counter so emblems
/// are rasterized on demand and cached across frames (keeping FPS ≥ 120).
pub struct EmblemTextureCache {
    textures: HashMap<(EmblemKind, u16, u32), (u64, egui::TextureHandle)>,
    revision: u64,
    charges_dir: PathBuf,
}

impl Default for EmblemTextureCache {
    fn default() -> Self {
        Self::new()
    }
}

impl EmblemTextureCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
            revision: 1,
            charges_dir: charges_dir(),
        }
    }

    /// Invalidates all cached emblem textures (e.g. on world reload or bulk regenerate).
    pub fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.textures.clear();
    }

    /// Invalidates cached textures for a single entity across all sizes.
    pub fn invalidate_entity(&mut self, kind: EmblemKind, id: u16) {
        self.revision = self.revision.wrapping_add(1);
        self.textures
            .retain(|&(k, eid, _), _| !(k == kind && eid == id));
    }

    /// Returns a cached `TextureId`, lazily rasterizing via `resvg` on cache miss.
    pub fn get_or_rasterize(
        &mut self,
        ctx: &egui::Context,
        kind: EmblemKind,
        id: u16,
        coa: &Value,
        size_px: u32,
    ) -> Option<egui::TextureId> {
        if !coa.is_object() {
            return None;
        }
        let key = (kind, id, size_px);
        if let Some((rev, handle)) = self.textures.get(&key) {
            if *rev == self.revision {
                return Some(handle.id());
            }
        }
        let rgba = match rasterize_emblem_rgba(coa, &self.charges_dir, size_px) {
            Ok(bytes) => bytes,
            Err(e) => {
                tracing::warn!("emblem rasterize failed ({kind:?} #{id}): {e}");
                return None;
            }
        };
        let image =
            egui::ColorImage::from_rgba_unmultiplied([size_px as usize, size_px as usize], &rgba);
        let name = format!("emblem-{kind:?}-{id}-{size_px}");
        let handle = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
        let tex_id = handle.id();
        self.textures.insert(key, (self.revision, handle));
        Some(tex_id)
    }
}

/// UI state for the floating Emblems Editor window.
#[derive(Debug, Clone)]
pub struct EmblemsEditorState {
    pub open: bool,
    pub target_kind: EmblemKind,
    pub target_id: u16,
    pub salt: u32,
    pub status_msg: Option<String>,
}

impl Default for EmblemsEditorState {
    fn default() -> Self {
        Self {
            open: false,
            target_kind: EmblemKind::State,
            target_id: 1,
            salt: 1,
            status_msg: None,
        }
    }
}

impl EmblemsEditorState {
    pub fn open_for(&mut self, kind: EmblemKind, id: u16) {
        self.open = true;
        self.target_kind = kind;
        self.target_id = id;
        self.status_msg = None;
    }
}

/// Draws state and burg emblems over the map viewport via egui when `layer_flags.emblems` is on.
///
/// Zoom LOD:
/// - States: always visible.
/// - Capitals: visible when `zoom_scale >= 1.4`.
/// - Other burgs: visible when `zoom_scale >= 2.5`.
pub fn draw_emblems_overlay(
    ctx: &egui::Context,
    world: &World,
    camera: &Camera,
    map_rect_logical: [f32; 4],
    layer_flags: &LayerFlags,
    cache: &mut EmblemTextureCache,
) {
    if !layer_flags.emblems {
        return;
    }
    let [vx, vy, vw, vh] = map_rect_logical;
    if vw <= 1.0 || vh <= 1.0 {
        return;
    }
    let clip_rect = egui::Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(vw, vh));
    let zoom_scale = world.grid.height.max(1.0) / camera.extent_y.max(1.0);
    let px_per_world = vh / camera.extent_y.max(1.0);

    let placements = collect_emblem_placements(world);
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("emblems_map_overlay"),
        ))
        .with_clip_rect(clip_rect);

    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));

    for pl in placements {
        let coa: &Value = match pl.kind {
            EmblemKind::State => {
                let Some(s) = world.states.iter().find(|s| s.id == pl.id && !s.removed) else {
                    continue;
                };
                &s.coat_of_arms.payload
            }
            EmblemKind::Burg => {
                let Some(b) = world.burgs.iter().find(|b| b.id == pl.id && !b.removed) else {
                    continue;
                };
                if b.is_capital {
                    if zoom_scale < 1.4 {
                        continue;
                    }
                } else if zoom_scale < 2.5 {
                    continue;
                }
                &b.coat_of_arms.payload
            }
        };

        let screen = camera.world_to_screen(pl.pos, [vw, vh]);
        let cx = vx + screen[0];
        let cy = vy + screen[1];
        let size_px = (pl.size_world * px_per_world).clamp(16.0, 96.0);
        let rect = egui::Rect::from_center_size(egui::pos2(cx, cy), egui::vec2(size_px, size_px));

        if !clip_rect.intersects(rect) {
            continue;
        }

        if let Some(tex_id) = cache.get_or_rasterize(ctx, pl.kind, pl.id, coa, 64) {
            painter.image(tex_id, rect, uv, egui::Color32::WHITE);
        }
    }
}

/// Renders a compact `64×64` emblem preview + "Edit Emblem" / "Armoria" buttons
/// inside the State and Burg inspect panels.
pub fn show_emblem_preview_strip(
    ui: &mut egui::Ui,
    kind: EmblemKind,
    id: u16,
    coa: &Value,
    cache: &mut EmblemTextureCache,
    editor: &mut EmblemsEditorState,
) {
    ui.horizontal(|ui| {
        if let Some(tex_id) = cache.get_or_rasterize(ui.ctx(), kind, id, coa, 64) {
            ui.image(egui::load::SizedTexture::new(
                tex_id,
                egui::vec2(64.0, 64.0),
            ));
        } else {
            ui.allocate_ui(egui::vec2(64.0, 64.0), |ui| {
                ui.centered_and_justified(|ui| {
                    ui.small("No COA");
                });
            });
        }
        ui.vertical(|ui| {
            if ui.button("Edit Emblem").clicked() {
                editor.open_for(kind, id);
            }
            if ui.button("Armoria").clicked() && coa.is_object() {
                let url = armoria_url(coa);
                open_in_browser(&url);
            }
        });
    });
}

/// Floating Emblems Editor window (select State/Burg, 160×160 preview, Shield dropdown,
/// Regenerate, Randomize, Export SVG…, Export PNG…, Edit in Armoria).
pub fn show_emblems_editor_window(
    ctx: &egui::Context,
    world: &mut World,
    editor: &mut EmblemsEditorState,
    cache: &mut EmblemTextureCache,
    dirty: &mut bool,
    dirty_flags: &mut DirtyFlags,
) {
    if !editor.open {
        return;
    }

    let mut open = editor.open;
    egui::Window::new("Emblems Editor")
        .open(&mut open)
        .default_width(300.0)
        .resizable(true)
        .show(ctx, |ui| {
            // Entity kind switcher
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(editor.target_kind == EmblemKind::State, "State")
                    .clicked()
                {
                    editor.target_kind = EmblemKind::State;
                    if !world
                        .states
                        .iter()
                        .any(|s| s.id == editor.target_id && s.id > 0 && !s.removed)
                    {
                        editor.target_id = world
                            .states
                            .iter()
                            .find(|s| s.id > 0 && !s.removed)
                            .map(|s| s.id)
                            .unwrap_or(1);
                    }
                }
                if ui
                    .selectable_label(editor.target_kind == EmblemKind::Burg, "Burg")
                    .clicked()
                {
                    editor.target_kind = EmblemKind::Burg;
                    if !world
                        .burgs
                        .iter()
                        .any(|b| b.id == editor.target_id && b.id > 0 && !b.removed)
                    {
                        editor.target_id = world
                            .burgs
                            .iter()
                            .find(|b| b.id > 0 && !b.removed)
                            .map(|b| b.id)
                            .unwrap_or(1);
                    }
                }
            });

            // Entity selector combo
            let selected_label = match editor.target_kind {
                EmblemKind::State => world
                    .states
                    .iter()
                    .find(|s| s.id == editor.target_id && !s.removed)
                    .map(|s| format!("#{} {}", s.id, s.name))
                    .unwrap_or_else(|| "(select state)".to_string()),
                EmblemKind::Burg => world
                    .burgs
                    .iter()
                    .find(|b| b.id == editor.target_id && !b.removed)
                    .map(|b| format!("#{} {}", b.id, b.name))
                    .unwrap_or_else(|| "(select burg)".to_string()),
            };

            egui::ComboBox::from_id_salt("emblems_editor_entity")
                .selected_text(selected_label)
                .width(240.0)
                .show_ui(ui, |ui| match editor.target_kind {
                    EmblemKind::State => {
                        for s in world.states.iter().filter(|s| s.id > 0 && !s.removed) {
                            ui.selectable_value(
                                &mut editor.target_id,
                                s.id,
                                format!("#{} {}", s.id, s.name),
                            );
                        }
                    }
                    EmblemKind::Burg => {
                        for b in world.burgs.iter().filter(|b| b.id > 0 && !b.removed) {
                            ui.selectable_value(
                                &mut editor.target_id,
                                b.id,
                                format!("#{} {}", b.id, b.name),
                            );
                        }
                    }
                });

            ui.separator();

            // Read current COA + metadata
            let (entity_name, current_coa, culture_type, parent_coa) = match editor.target_kind {
                EmblemKind::State => {
                    let Some(s) = world
                        .states
                        .iter()
                        .find(|s| s.id == editor.target_id && !s.removed)
                    else {
                        ui.label("No state selected.");
                        return;
                    };
                    (s.name.clone(), s.coat_of_arms.payload.clone(), s.kind, None)
                }
                EmblemKind::Burg => {
                    let Some(b) = world
                        .burgs
                        .iter()
                        .find(|b| b.id == editor.target_id && !b.removed)
                    else {
                        ui.label("No burg selected.");
                        return;
                    };
                    let parent = world
                        .states
                        .iter()
                        .find(|s| s.id == b.state && s.id > 0 && !s.removed)
                        .map(|s| s.coat_of_arms.payload.clone());
                    (
                        b.name.clone(),
                        b.coat_of_arms.payload.clone(),
                        b.kind,
                        parent,
                    )
                }
            };

            // 160x160 preview
            ui.vertical_centered(|ui| {
                if let Some(tex_id) = cache.get_or_rasterize(
                    ui.ctx(),
                    editor.target_kind,
                    editor.target_id,
                    &current_coa,
                    160,
                ) {
                    ui.image(egui::load::SizedTexture::new(
                        tex_id,
                        egui::vec2(160.0, 160.0),
                    ));
                } else {
                    ui.label("(no coat of arms)");
                }
            });

            ui.separator();

            // Shield dropdown
            let current_shield = current_coa
                .get("shield")
                .and_then(Value::as_str)
                .unwrap_or("heater")
                .to_string();
            let mut next_shield = current_shield.clone();
            ui.horizontal(|ui| {
                ui.label("Shield:");
                egui::ComboBox::from_id_salt("emblems_editor_shield")
                    .selected_text(&current_shield)
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for &sh in ALL_SHIELDS {
                            ui.selectable_value(&mut next_shield, sh.to_string(), sh);
                        }
                    });
            });
            if next_shield != current_shield {
                let mut updated = if current_coa.is_object() {
                    current_coa.clone()
                } else {
                    let mut rng = Alea::new(&format!(
                        "{}-emb-{:?}-{}",
                        world.header.seed, editor.target_kind, editor.target_id
                    ));
                    generate_coa(&mut rng, parent_coa.as_ref(), 0.25, culture_type, None)
                };
                if let Some(obj) = updated.as_object_mut() {
                    obj.insert("shield".into(), Value::String(next_shield));
                }
                set_entity_coa(world, editor.target_kind, editor.target_id, updated);
                cache.invalidate_entity(editor.target_kind, editor.target_id);
                dirty_flags.insert(DirtyFlags::EMBLEMS);
                *dirty = true;
            }

            // Regenerate / Randomize buttons
            ui.horizontal(|ui| {
                if ui.button("Regenerate").clicked() {
                    editor.salt = editor.salt.wrapping_add(1);
                    let mut rng = Alea::new(&format!(
                        "{}-regen-{:?}-{}-{}",
                        world.header.seed, editor.target_kind, editor.target_id, editor.salt
                    ));
                    let kinship = if editor.target_kind == EmblemKind::Burg {
                        0.25
                    } else {
                        0.0
                    };
                    let coa = generate_coa(
                        &mut rng,
                        parent_coa.as_ref(),
                        kinship,
                        culture_type,
                        Some(&current_shield),
                    );
                    set_entity_coa(world, editor.target_kind, editor.target_id, coa);
                    cache.invalidate_entity(editor.target_kind, editor.target_id);
                    dirty_flags.insert(DirtyFlags::EMBLEMS);
                    *dirty = true;
                    editor.status_msg = Some("Regenerated emblem.".to_string());
                }
                if ui.button("Randomize").clicked() {
                    let nanos = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    editor.salt = editor.salt.wrapping_add(1);
                    let mut rng = Alea::new(&format!("rand-{nanos}-{}", editor.salt));
                    let coa = generate_coa(&mut rng, None, 0.0, culture_type, None);
                    set_entity_coa(world, editor.target_kind, editor.target_id, coa);
                    cache.invalidate_entity(editor.target_kind, editor.target_id);
                    dirty_flags.insert(DirtyFlags::EMBLEMS);
                    *dirty = true;
                    editor.status_msg = Some("Randomized emblem.".to_string());
                }
            });

            // Export SVG / PNG + Armoria
            let safe_name: String = entity_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            ui.horizontal(|ui| {
                if ui.button("Export SVG…").clicked() && current_coa.is_object() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SVG", &["svg"])
                        .set_file_name(format!("{safe_name}_coa.svg"))
                        .save_file()
                    {
                        let svg = build_emblem_svg(&current_coa, &charges_dir());
                        match std::fs::write(&path, svg) {
                            Ok(()) => {
                                editor.status_msg = Some(format!("Saved {}", path.display()));
                            }
                            Err(e) => {
                                editor.status_msg = Some(format!("Export SVG error: {e}"));
                            }
                        }
                    }
                }
                if ui.button("Export PNG…").clicked() && current_coa.is_object() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PNG", &["png"])
                        .set_file_name(format!("{safe_name}_coa.png"))
                        .save_file()
                    {
                        match rasterize_emblem_rgba(&current_coa, &charges_dir(), 512) {
                            Ok(rgba) => {
                                match image::save_buffer(
                                    &path,
                                    &rgba,
                                    512,
                                    512,
                                    image::ColorType::Rgba8,
                                ) {
                                    Ok(()) => {
                                        editor.status_msg =
                                            Some(format!("Saved {}", path.display()));
                                    }
                                    Err(e) => {
                                        editor.status_msg = Some(format!("Export PNG error: {e}"));
                                    }
                                }
                            }
                            Err(e) => {
                                editor.status_msg = Some(format!("Rasterize error: {e}"));
                            }
                        }
                    }
                }
            });

            if ui.button("Edit in Armoria").clicked() && current_coa.is_object() {
                let url = armoria_url(&current_coa);
                open_in_browser(&url);
            }

            if let Some(msg) = &editor.status_msg {
                ui.separator();
                ui.small(msg);
            }
        });
    editor.open = open;
}

fn set_entity_coa(world: &mut World, kind: EmblemKind, id: u16, coa: Value) {
    match kind {
        EmblemKind::State => {
            if let Some(s) = world.states.iter_mut().find(|s| s.id == id) {
                s.coat_of_arms.payload = coa;
            }
        }
        EmblemKind::Burg => {
            if let Some(b) = world.burgs.iter_mut().find(|b| b.id == id) {
                b.coat_of_arms.payload = coa;
            }
        }
    }
}
