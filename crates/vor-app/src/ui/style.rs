use crate::TEXTURES;
use vor_render::heightmap::HeightmapScheme;
use vor_render::temperature::TempUnit;

pub struct StyleState<'a> {
    pub texture_name: &'a mut String,
    pub texture_shift: &'a mut [f32; 2],
    pub temp_unit: &'a mut TempUnit,
    pub heightmap_scheme: &'a mut HeightmapScheme,
    pub heightmap_terracing: &'a mut f32,
    pub heightmap_skip: &'a mut u8,
    pub heightmap_relax: &'a mut usize,
    pub heightmap_curved: &'a mut bool,
    pub grid_pattern: &'a mut String,
    pub grid_scale: &'a mut f32,
    pub grid_dx: &'a mut f32,
    pub grid_dy: &'a mut f32,
    pub relief_density: &'a mut f32,
    pub relief_size: &'a mut f32,
    pub relief_set: &'a mut String,
    pub biomes_opacity: &'a mut f32,
    pub dirty: &'a mut bool,
}

pub fn show(ui: &mut egui::Ui, s: StyleState<'_>) {
    // Snapshot for dirty detection
    let prev_scheme = *s.heightmap_scheme;
    let prev_terracing = *s.heightmap_terracing;
    let prev_skip = *s.heightmap_skip;
    let prev_relax = *s.heightmap_relax;
    let prev_curved = *s.heightmap_curved;
    let prev_grid_pattern = s.grid_pattern.clone();
    let prev_grid_scale = *s.grid_scale;
    let prev_grid_dx = *s.grid_dx;
    let prev_grid_dy = *s.grid_dy;
    let prev_relief_density = *s.relief_density;
    let prev_relief_size = *s.relief_size;
    let prev_relief_set = s.relief_set.clone();
    let prev_biomes_opacity = *s.biomes_opacity;
    let prev_temp_unit = *s.temp_unit;
    let prev_texture = s.texture_name.clone();
    let prev_shift = *s.texture_shift;

    ui.heading("Style");
    ui.separator();

    // --- Texture ---
    egui::CollapsingHeader::new("Texture")
        .default_open(true)
        .show(ui, |ui| {
            ui.label("Texture:");
            let mut sel_idx = TEXTURES
                .iter()
                .position(|&t| t == s.texture_name.as_str())
                .unwrap_or(0);
            egui::ComboBox::from_id_salt("texture-select")
                .selected_text(s.texture_name.as_str())
                .show_ui(ui, |ui| {
                    for (i, t) in TEXTURES.iter().enumerate() {
                        let label = if *t == "none" {
                            "No texture".to_string()
                        } else {
                            t.to_string()
                        };
                        ui.selectable_value(&mut sel_idx, i, label);
                    }
                });
            let new_name = TEXTURES[sel_idx].to_string();
            if *s.texture_name != new_name {
                *s.texture_name = new_name;
            }
            ui.horizontal(|ui| {
                ui.label("Shift X:");
                ui.add(egui::Slider::new(&mut s.texture_shift[0], -100.0..=100.0));
            });
            ui.horizontal(|ui| {
                ui.label("Shift Y:");
                ui.add(egui::Slider::new(&mut s.texture_shift[1], -100.0..=100.0));
            });
        });

    // --- Heightmap ---
    egui::CollapsingHeader::new("Heightmap (terrs)")
        .default_open(false)
        .show(ui, |ui| {
            egui::ComboBox::from_id_salt("hmap-scheme")
                .selected_text(s.heightmap_scheme.name())
                .show_ui(ui, |ui| {
                    for scheme in HeightmapScheme::ALL {
                        ui.selectable_value(s.heightmap_scheme, scheme, scheme.name());
                    }
                });
            ui.checkbox(s.heightmap_curved, "Curve (basis)");
            ui.add(egui::Slider::new(s.heightmap_skip, 1..=10).text("Skip"));
            ui.add(egui::Slider::new(s.heightmap_relax, 0..=5).text("Relax"));
            ui.add(egui::Slider::new(s.heightmap_terracing, 0.0..=2.0).text("Terracing"));
        });

    // --- Grid ---
    egui::CollapsingHeader::new("Grid")
        .default_open(false)
        .show(ui, |ui| {
            let grid_types = [
                "pointyHex",
                "flatHex",
                "square",
                "square45deg",
                "squareTruncated",
                "squareTetrakis",
                "triangleHorizontal",
                "triangleVertical",
                "trihexagonal",
                "rhombille",
            ];
            egui::ComboBox::from_id_salt("grid-type")
                .selected_text(s.grid_pattern.as_str())
                .show_ui(ui, |ui| {
                    for t in grid_types {
                        ui.selectable_value(s.grid_pattern, t.to_string(), t);
                    }
                });
            ui.add(egui::Slider::new(s.grid_scale, 0.2..=3.0).text("Scale"));
            ui.add(egui::Slider::new(s.grid_dx, -50.0..=50.0).text("dx"));
            ui.add(egui::Slider::new(s.grid_dy, -50.0..=50.0).text("dy"));
        });

    // --- Relief ---
    egui::CollapsingHeader::new("Relief")
        .default_open(false)
        .show(ui, |ui| {
            ui.add(egui::Slider::new(s.relief_density, 0.1..=1.0).text("Density"));
            ui.add(egui::Slider::new(s.relief_size, 0.5..=3.0).text("Size"));
            egui::ComboBox::from_id_salt("relief-set")
                .selected_text(s.relief_set.as_str())
                .show_ui(ui, |ui| {
                    for set in ["simple", "colored", "gray"] {
                        ui.selectable_value(s.relief_set, set.to_string(), set);
                    }
                });
        });

    // --- Biomes ---
    egui::CollapsingHeader::new("Biomes")
        .default_open(false)
        .show(ui, |ui| {
            ui.add(egui::Slider::new(s.biomes_opacity, 0.1..=1.0).text("Opacity"));
        });

    // --- Temperature ---
    egui::CollapsingHeader::new("Temperature")
        .default_open(false)
        .show(ui, |ui| {
            egui::ComboBox::from_id_salt("temp-unit-select")
                .selected_text(s.temp_unit.label())
                .show_ui(ui, |ui| {
                    for unit in TempUnit::ALL {
                        ui.selectable_value(s.temp_unit, unit, unit.label());
                    }
                });
        });

    if *s.heightmap_scheme != prev_scheme
        || *s.heightmap_terracing != prev_terracing
        || *s.heightmap_skip != prev_skip
        || *s.heightmap_relax != prev_relax
        || *s.heightmap_curved != prev_curved
        || *s.grid_pattern != prev_grid_pattern
        || *s.grid_scale != prev_grid_scale
        || *s.grid_dx != prev_grid_dx
        || *s.grid_dy != prev_grid_dy
        || *s.relief_density != prev_relief_density
        || *s.relief_size != prev_relief_size
        || *s.relief_set != prev_relief_set
        || *s.biomes_opacity != prev_biomes_opacity
        || *s.temp_unit != prev_temp_unit
        || *s.texture_name != prev_texture
        || *s.texture_shift != prev_shift
    {
        *s.dirty = true;
    }
}
